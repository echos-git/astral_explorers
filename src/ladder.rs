//! Shared T04 integration fixture. Slots 2*i and 2*i+1 are the pair
//! at row i. Use SI dimensions directly to keep this oracle independent
//! of catalog scales, cylinder approximations and f32 placement.
use super::*;

fn ladder() -> Stack {
    let members: Vec<_> = (0..20)
        .map(|id| {
            let row = id / 2;
            let z = row as f64 + if row >= 5 { 0.02 } else { 0. };
            let mut own = Tensor::default();
            own.diag = Vec3::new(1., 1., 1.) * (1. / 6.);
            Member {
                id,
                center: Vec3::new(0., (id % 2) as f64 - 0.5, z),
                dry: 2.,
                own,
                pod: false,
            }
        })
        .collect();
    let mut joints = Vec::with_capacity(28);
    let mut connect = |child: usize, parent: usize, id| {
        let a = members[child].center;
        let b = members[parent].center;
        joints.push(Joint {
            id,
            child,
            parent,
            part: Part::Tank,
            release: (id == 10 || id == 11).then_some(0),
            socket: (a + b) * 0.5,
            normal: (a - b).normalized(),
            inv_force: 0.,
            inv_moment: 0.,
            flexibility: Compliance::springs(200_000., 2_000.),
            shell: Compliance::default(),
            limits: Limits {
                lever: 0.5,
                jam: f64::INFINITY,
                fracture: f64::INFINITY,
            },
            wall_scale: 0.,
        });
    };
    for i in (2..20).rev() {
        connect(i, i - 2, i);
    }
    connect(1, 0, 1);
    for i in 1..10 {
        connect(2 * i + 1, 2 * i, 19 + i);
    }
    Stack::bake(members, joints)
}

#[test]
fn t04_redundant_cut_and_two_loaded_couplers() {
    let stack = ladder();
    let mut history = vec![Set::default(); 29];
    let mass = stack.dry.mass;
    let center = stack.dry.first * mass.recip();
    let mut inertia = stack.dry.tensor;
    inertia.accumulate(Tensor::shift(center), -mass);
    assert_eq!(stack.joints.len() + 1 - stack.members.len(), 9);
    assert!((mass - 40.).abs() < 1e-9);
    assert!((center - Vec3::Z * 4.51).len() < 1e-9);
    let expected = Vec3::new(348.6706666667, 338.6706666667, 16.6666666667);
    assert!((inertia.diag - expected).len() < 1e-8);
    for id in [1, 6, 20] {
        let redundant = Release::partition(&stack, &history, |j| j.id == id);
        assert_eq!(redundant.lost, 0);
        assert!(redundant.components().is_empty());
    }
    // Shift the upper half by 0.5 mm. Reconstruct spring work from
    // the displacement at the actual anchors, then open both links.
    let offset = |i| if i >= 10 { 0.0005 } else { 0. };
    for j in &stack.joints {
        let distance = offset(j.child) - offset(j.parent);
        let load = Loads {
            force: Vec3::X * (200_000. * distance),
            ..Loads::default()
        };
        history[j.id].elastic = 0.5 * j.flexibility.displacement(load).work(load);
    }
    let cuts = Release::partition(&stack, &history, |j| j.release == Some(0));
    assert_eq!(cuts.components(), &[0xffc00]);
    assert_eq!(cuts.lost, 0xffc00);
    assert!((cuts.energy - 0.05).abs() < 1e-12);
    for slots in [cuts.lost, !cuts.lost] {
        let count = stack
            .joints
            .iter()
            .filter(|j| slots & (1 << j.child) != 0 && slots & (1 << j.parent) != 0)
            .count();
        assert_eq!(count, 13);
    }
}
