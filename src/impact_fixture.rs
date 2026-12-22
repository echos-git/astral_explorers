//! T05. Analytic impact oracles without gravity, engines or damping.
use super::*;
use crate::encounter::Piece;

const ELASTIC: Material = Material {
    grip: 0.,
    restitution: 1.,
    cushion: 0.,
    max_return: f64::INFINITY,
};

fn mover(inv_mass: f64, speed: f64) -> Motion {
    Motion {
        vel: Vec3::X * speed,
        spin: Vec3::ZERO,
        inv_mass,
        inv_i: Tensor::default(),
    }
}
fn fixed(piece: Piece, center: Vec3) -> Path {
    Path {
        piece,
        center,
        velocity: Vec3::ZERO,
        spin: Vec3::ZERO,
    }
}

#[test]
fn t05_two_impacts_in_one_step_keep_the_remaining_time() {
    let walls = [-0.01, 1.01].map(|x| {
        fixed(
            Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.01, 1., 1.)),
            Vec3::X * x,
        )
    });
    for step in [0.2, CONTROL_DT] {
        let mut body = fixed(Piece::sphere(Vec3::ZERO, 0.05), Vec3::X * 0.26);
        let mut motion = [mover(1., 10.), mover(0., 0.)];
        let mut accounts = Vec::new();
        let mut t = 0.;
        let mut events = 0;
        while t < 0.2 {
            let end = (t + step).min(0.2);
            while t < end {
                body.velocity = motion[0].vel;
                let mut first = None;
                for w in walls {
                    match encounter::sweep(body, w, end - t) {
                        Cast::Clear => (),
                        Cast::Unresolved(_) => panic!("unresolved plane"),
                        Cast::Hit(h) if body.velocity.dot(h.normal) > 0. => {
                            assert!(first.is_none());
                            first = Some((h, w));
                        }
                        Cast::Hit(_) => (),
                    }
                }
                let dt = first.map_or(end - t, |v| v.0.time);
                body.center = body.center + body.velocity * dt;
                if let Some((hit, wall)) = first {
                    t += dt;
                    let (time, impulse) = [(0.069, 20.), (0.159, -20.)][events];
                    let mut rows = [Constraint::new([0, 1], [0, 0], hit)];
                    rows[0].prepare(wall.center - body.center, &motion, ELASTIC);
                    solve(&mut rows, &mut motion, 16);
                    Account::settle(&mut rows, &motion, &mut accounts);
                    assert!((t - time).abs() < 1e-6);
                    assert!((rows[0].impulse().x - impulse).abs() < 1e-8);
                    assert!(rows[0].loss < 1e-9);
                    events += 1;
                } else {
                    t = end;
                }
            }
        }
        assert_eq!(events, 2);
        assert!((body.center.x - 0.46).abs() < 1e-4 && (motion[0].vel.x - 10.).abs() < 1e-9);
    }
}

fn centered(a: usize, b: usize) -> Constraint {
    Constraint::new(
        [a, b],
        [0; 2],
        Touch {
            time: 0.,
            normal: Vec3::X,
            arm_a: Vec3::X * 0.5,
            arm_b: Vec3::X * (-0.5),
            penetration: 0.,
        },
    )
}

#[test]
fn t05_two_carts_share_one_half_joule_across_the_whole_patch() {
    let mut motion = [mover(0.5, 1.), mover(0.5, 0.)];
    let mut rows = [centered(0, 1), centered(0, 1)];
    for (c, y) in rows.iter_mut().zip([-0.25, 0.25]) {
        c.hit.arm_a.y = y;
        c.hit.arm_b.y = y;
        c.prepare(Vec3::X, &motion, HARDWARE);
        c.push = 0.5;
    }
    for c in &rows {
        c.apply(&mut motion, c.impulse());
    }
    solve(&mut rows, &mut motion, 16);
    Account::settle(&mut rows, &motion, &mut Vec::new());
    assert_eq!(motion[0].vel, Vec3::X * 0.5);
    assert_eq!(motion[1].vel, motion[0].vel);
    assert_eq!(rows[0].push + rows[1].push, 1.);
    assert_eq!(rows[0].loss + rows[1].loss, 0.5);

    // A second, unrelated three-cart collision returns 0.5 J through
    // the initially separating contact. The other row absorbs 7.5 J.
    // Charging the positive terms in isolation would count 8 J overall.
    let mut motion = [
        mover(0.5, 1.),
        mover(0.5, 0.),
        mover(1., 5.),
        mover(1., 0.),
        mover(1., 1.),
    ];
    let mut rows = [centered(2, 3), centered(0, 1), centered(3, 4)];
    for c in &mut rows {
        c.prepare(
            Vec3::X,
            &motion,
            Material {
                restitution: 0.,
                ..HARDWARE
            },
        );
    }
    solve(&mut rows, &mut motion, 48);
    Account::settle(&mut rows, &motion, &mut Vec::new());
    assert!((rows[0].loss - 7.).abs() < 1e-8);
    assert_eq!(rows[1].loss, 0.5);
    assert_eq!(rows[2].loss, 0.);
}
