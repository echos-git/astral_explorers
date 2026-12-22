//! Free-body section loads on the current single-mount assemblies. The
//! forces across a cut are determined by equilibrium alone while each cut
//! has exactly one attachment. A redundant weld will require a stiffness solve.
use super::{Craft, Instance, MAX_PARTS, Part, RAIL_DEPTH, Report};
use crate::{
    airframe::Loads,
    flight::{Stage, Vec3},
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Stress {
    /// Largest combined section load, relative to first yield.
    pub utilization: f64,
    /// Worst irreversible damage on a retained attachment, 1 at failure.
    pub damage: f64,
    /// Outboard part at the most loaded attachment. Failure takes priority.
    pub part: Option<Part>,
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

#[derive(Debug)]
struct Member {
    center: Vec3,
    axis: Vec3,
    fixed: f64,
    fuel: f64,
    transverse: f64,
    anisotropy: f64,
}

impl Member {
    fn bake(v: Instance, draining: bool) -> Self {
        let spec = v.part.spec();
        let radius = f64::from(spec.width) * 0.5;
        let transverse = radius * radius / 4. + f64::from(spec.height).powi(2) / 12.;
        let fuel = if draining { spec.fuel } else { 0. };
        let pose = v;
        Self {
            center: vector(pose.center()),
            axis: vector(pose.direction([0., 1., 0.])).normalized(),
            fixed: spec.dry + spec.fuel - fuel,
            fuel,
            transverse,
            anisotropy: radius * radius / 2. - transverse,
        }
    }

    // Full cylindrical inertia tensor per kg about the member's own center.
    fn inertia(&self, v: Vec3) -> Vec3 {
        v * self.transverse + self.axis * (self.anisotropy * self.axis.dot(v))
    }
}

const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

#[derive(Debug, Default)]
struct Moments {
    mass: f64,
    first: Vec3,
    columns: [Vec3; 3],
}

impl Moments {
    fn add(&mut self, member: &Member, mass: f64) {
        let r = member.center;
        self.mass += mass;
        self.first = self.first + r * mass;
        for (column, unit) in self.columns.iter_mut().zip(AXES) {
            *column = *column + (member.inertia(unit) + r.cross(unit.cross(r))) * mass;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Joint {
    // Pad ordinal is the persistent ID. Child and parent address the active
    // stage's compact load buffer, in the exact order of its physical parts.
    id: usize,
    child: usize,
    parent: usize,
    part: Part,
    socket: Vec3,
    normal: Vec3,
    inv_force: f64,
    inv_moment: f64,
}

impl Joint {
    // Thin circular section approximation. Axial strength scales with
    // circumference, bending strength with the second power of radius.
    // These are gameplay strengths, not material test data.
    fn ratio_squared(&self, load: Loads) -> f64 {
        let f = load.force * self.inv_force;
        let m = load.torque * self.inv_moment;
        let shear = self.normal.cross(f);
        let bending = self.normal.cross(m);
        f.dot(f) + 2. * shear.dot(shear) + 3. * m.dot(m) + bending.dot(bending)
    }
}

/// Bake a leaves-first walk. Side stacks can extend in both directions
/// from the mounted part. Every symmetry copy has its own host-side cut.
fn joints(craft: &Craft, parts: &[Instance]) -> Vec<Joint> {
    let mut order = Vec::with_capacity(parts.len().saturating_sub(1));
    let mut attach = |child: usize, parent: usize, normal: Vec3, socket: Vec3, radius: f64| {
        let inv_force = (600_000. * radius).recip();
        order.push(Joint {
            id: child,
            child,
            parent,
            part: parts[child].part,
            socket,
            normal: normal.normalized(),
            inv_force,
            inv_moment: inv_force / radius,
        });
    };
    // A section is evaluated at its supporting socket, preserving the
    // extra bending arm when a child has been moved off center.
    let axial = |child: usize, parent: usize| {
        let p = parts[parent];
        let spec = p.part.spec();
        let y = if child > parent { -spec.height } else { 0. };
        let radius = f64::from(spec.width.min(parts[child].part.spec().width)) * 0.5;
        (
            vector(p.direction([0., 1., 0.])),
            vector(p.point([0., y, 0.])),
            radius,
        )
    };
    let mut first = craft.stack.len();
    for ring in &craft.rings {
        let host = parts[ring.host];
        let spec = host.part.spec();
        let skin = spec.width * 0.5;
        let y = -0.5 * spec.height - f32::from(ring.offset) * 0.01;
        for copy in 0..ring.copies {
            let start = first + usize::from(ring.rail);
            let end = first + ring.len();
            let anchor = start + ring.anchor;
            for child in (start..anchor).chain((anchor + 1..end).rev()) {
                let parent = if child < anchor { child + 1 } else { child - 1 };
                let (n, p, r) = axial(child, parent);
                attach(child, parent, n, p, r);
            }
            // The wall fitting has a smaller effective footprint than the
            // full bore of an axial coupling.
            const FITTING: f64 = 0.8;
            if ring.rail && start < end {
                let rail = parts[first];
                let p = [0., -0.5 * rail.part.spec().height, RAIL_DEPTH * 0.5];
                attach(
                    anchor,
                    first,
                    vector(rail.direction([0., 0., 1.])),
                    vector(rail.point(p)),
                    FITTING,
                );
            }
            let angle = f32::from(ring.degrees).to_radians()
                + std::f32::consts::TAU * f32::from(copy) / f32::from(ring.copies);
            let (s, c) = angle.sin_cos();
            let wall = if ring.rail { first } else { anchor };
            attach(
                wall,
                ring.host,
                vector(host.direction([s, 0., c])),
                vector(host.point([skin * s, y, skin * c])),
                FITTING,
            );
            first = end;
        }
    }
    for child in (1..craft.stack.len()).rev() {
        let (n, p, r) = axial(child, child - 1);
        attach(child, child - 1, n, p, r);
    }
    debug_assert_eq!(first, parts.len());
    debug_assert_eq!(order.len() + 1, parts.len());
    order
}

#[derive(Debug)]
struct Stack {
    members: Vec<Member>,
    joints: Vec<Joint>,
    fixed: Moments,
    fuel: Moments,
}

impl Stack {
    fn bake(members: Vec<Member>, joints: Vec<Joint>) -> Self {
        let mut fixed = Moments::default();
        let mut fuel = Moments::default();
        for p in &members {
            fixed.add(p, p.fixed);
            fuel.add(p, p.fuel);
        }
        Self {
            members,
            joints,
            fixed,
            fuel,
        }
    }

    // Subtract the free rigid acceleration from each applied wrench.
    // Keeping products of inertia here is important for an offset load:
    // the residuals must sum to zero in both force and moment.
    fn balance(&self, fill: f64, omega: Vec3, loads: &mut [Loads]) {
        let mass = self.fixed.mass + fill * self.fuel.mass;
        let center = (self.fixed.first + self.fuel.first * fill) * mass.recip();
        let mut force = Vec3::ZERO;
        let mut torque = Vec3::ZERO;
        for (p, load) in self.members.iter().zip(loads.iter()) {
            force = force + load.force;
            torque = torque + load.torque + (p.center - center).cross(load.force);
        }
        let acceleration = force * mass.recip();
        let [x, y, z] = std::array::from_fn(|i| {
            self.fixed.columns[i] + self.fuel.columns[i] * fill
                - center.cross(AXES[i].cross(center)) * mass
        });
        // Euler's equation in the vehicle frame. The three reciprocal
        // basis vectors solve I alpha = torque - omega x I omega.
        let rhs = torque - omega.cross(x * omega.x + y * omega.y + z * omega.z);
        let yz = y.cross(z);
        let det = x.dot(yz);
        debug_assert!(det > 0.);
        let alpha = Vec3::new(rhs.dot(yz), rhs.dot(z.cross(x)), rhs.dot(x.cross(y))) * det.recip();
        for (p, load) in self.members.iter().zip(loads) {
            let r = p.center - center;
            let m = p.fixed + p.fuel * fill;
            let a = acceleration + alpha.cross(r) + omega.cross(omega.cross(r));
            load.force = load.force - a * m;
            load.torque = load.torque - (p.inertia(alpha) + omega.cross(p.inertia(omega))) * m;
        }
    }
}

#[derive(Debug)]
pub(crate) struct Structure {
    stacks: Vec<Stack>,
    damage: [f64; MAX_PARTS],
}

impl Structure {
    pub fn new(craft: &Craft, report: &Report) -> Self {
        let pad = report.instances();
        let order = joints(craft, pad);
        let stacks = report
            .groups
            .iter()
            .map(|group| {
                let supply = &report.groups[group.stage.feed].parts;
                let mut slots = [None; MAX_PARTS];
                let mut members = Vec::with_capacity(group.instances.len());
                for (id, p) in pad.iter().enumerate() {
                    // A cut filters the original layout without reordering it.
                    if let Some(v) = group.instances.get(members.len())
                        && (p.index, p.column) == (v.index, v.column)
                    {
                        slots[id] = Some(members.len());
                        members.push(Member::bake(*v, supply.contains(&v.index)));
                    }
                }
                assert_eq!(members.len(), group.instances.len());
                let joints = order
                    .iter()
                    .filter_map(|&j| {
                        Some(Joint {
                            child: slots[j.child]?,
                            parent: slots[j.parent].expect("surviving part lost its support"),
                            ..j
                        })
                    })
                    .collect();
                Stack::bake(members, joints)
            })
            .collect();
        Self {
            stacks,
            damage: [0.; MAX_PARTS],
        }
    }

    pub fn damage(&self, stages: &[Stage]) -> f64 {
        self.stacks[stages.len() - 1]
            .joints
            .iter()
            .map(|j| self.damage[j.id])
            .fold(0., f64::max)
    }

    /// Consume part-local loads in body axes, with couples about each
    /// member center. On return each child holds the resultant wrench of
    /// its outboard subtree about the attachment. Nothing is applied to
    /// the bulk motion here. The caller owns and reuses the scratch slice.
    pub fn update(
        &mut self,
        stages: &[Stage],
        omega: Vec3,
        loads: &mut [Loads],
        dt: f64,
    ) -> Stress {
        let row = stages.len() - 1;
        let stack = &self.stacks[row];
        let loads = &mut loads[..stack.members.len()];
        let fill = stages[row].fuel_fraction(stack.fuel.mass);
        stack.balance(fill, omega, loads);
        let mut peak = 0.;
        let mut stress = Stress::default();
        for j in &stack.joints {
            let p = stack.members[j.child].center;
            let load = loads[j.child];
            let support = &mut loads[j.parent];
            support.force = support.force + load.force;
            support.torque = support.torque
                + load.torque
                + (p - stack.members[j.parent].center).cross(load.force);
            loads[j.child].torque = load.torque + (p - j.socket).cross(load.force);
            let ratio2 = j.ratio_squared(loads[j.child]);
            if ratio2 > peak {
                peak = ratio2;
                if stress.damage < 1. {
                    stress.part = Some(j.part);
                }
            }
            let damage = &mut self.damage[j.id];
            if ratio2 > 1. {
                // Finite-duration overstress; twice the yield load uses
                // the joint's full damage allowance in 350 ms.
                *damage = (*damage + (ratio2.sqrt() - 1.).powi(2) * dt / 0.35).min(1.);
            }
            if *damage > stress.damage {
                stress.damage = *damage;
                if *damage >= 1. {
                    stress.part = Some(j.part);
                }
            }
        }
        stress.utilization = peak.sqrt();
        stress
    }
}

impl Structure {
    /// Stage-local child, stage-local parent and persistent child ID.
    /// The root stays at index 0 with ID 0 through every cut.
    pub fn attachments(&self, row: usize) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.stacks[row]
            .joints
            .iter()
            .map(|j| (j.child, j.parent, j.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Placement, Source};

    #[test]
    fn free_fall_local_force_and_spin_on_a_draining_pair() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        craft.insert(Part::Tank, 1).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut frame = Structure::new(&craft, &report);
        // T03 two-mass reference, a 1 kg pod atop a 1 kg + 2 kg tank.
        let stack = frame.stacks.pop().unwrap();
        let mut parts = stack.members;
        parts[0].fixed = 1.;
        parts[0].fuel = 0.;
        parts[1].fixed = 1.;
        parts[1].fuel = 2.;
        let spacing = parts[0].center.y - parts[1].center.y;
        frame.stacks.push(Stack::bake(parts, stack.joints));
        for (fuel, reaction) in [(2., 12.), (1., 32. / 3.), (0., 8.)] {
            stages[0].fuel = fuel;
            let mut loads = [Loads::default(); 2];
            loads[0].force = Vec3::X * 4.;
            loads[1].force = Vec3::X * (4. * (1. + fuel));
            frame.update(&stages, Vec3::ZERO, &mut loads, 0.1);
            assert!(loads[1].force.len() < 1e-9 && loads[1].torque.len() < 1e-9);
            loads.fill(Loads::default());
            loads[0].force = Vec3::Y * 16.;
            frame.update(&stages, Vec3::ZERO, &mut loads, 0.1);
            assert!((loads[1].force.y + reaction).abs() < 1e-9);
            loads.fill(Loads::default());
            frame.update(&stages, Vec3::Z * 2., &mut loads, 0.1);
            let tension = 4. * spacing * (1. + fuel) / (2. + fuel);
            assert!((loads[1].force.y + tension).abs() < 1e-9);
        }
    }

    #[test]
    fn off_axis_loads_leave_no_fictitious_root_support() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let index = craft.attach(Part::Tank, 0, 45, 0, 1).unwrap();
        let (craft, _) = craft
            .placed(
                Source::New(Part::Tank),
                Placement::Node { index, top: true },
                false,
            )
            .unwrap();
        let report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        let mut loads = [Loads::default(); 3];
        // The attached tank is below the tip tank in the side column.
        loads[1].force = Vec3::X * 15.;
        loads[2].force = Vec3::X * -15.;
        let length = f64::from(Part::Tank.spec().height);
        loads[2].torque = Vec3::Z * (15. * length);
        let stages = report.stages().unwrap();
        frame.update(&stages, Vec3::ZERO, &mut loads, 0.1);
        assert!((loads[1].torque.z + 15. * length * 0.5).abs() < 1e-4);
        assert!(loads[2].torque.len() < 1e-4 && loads[2].force.len() < 1e-4);
        loads.fill(Loads::default());
        loads[1].force = Vec3::new(102., 2000., 13.);
        frame.update(&stages, Vec3::new(0.2, 0.3, 0.4), &mut loads, 0.1);
        assert!(loads[0].torque.len() < 1e-8 && loads[0].force.len() < 1e-8);
    }

    #[test]
    fn damage_stays_on_each_physical_joint_across_release() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let rail = craft.attach(Part::Radial, 0, 0, 0, 2).unwrap();
        craft.mount(Part::Booster, rail).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut frame = Structure::new(&craft, &report);
        // Equal and opposite loads isolate one booster on its rail.
        let mut loads = [Loads::default(); 6];
        loads[3].force = Vec3::Z * 960_000.;
        loads[2].force = Vec3::Z * -960_000.;
        let hot = frame.update(&stages, Vec3::ZERO, &mut loads, 0.035);
        assert_eq!(hot.part, Some(Part::Booster));
        assert!((hot.damage - 0.1).abs() < 1e-6 && frame.damage[5] == 0.);
        loads.fill(Loads::default());
        let coast = frame.update(&stages, Vec3::ZERO, &mut loads, 12.);
        assert_eq!(
            (coast.utilization, coast.damage, coast.part),
            (0., hot.damage, None)
        );
        loads[1].force = Vec3::Y * 2_040_000.;
        loads[0].force = Vec3::Y * -2_040_000.;
        let mut reload = loads;
        frame.update(&stages, Vec3::ZERO, &mut loads, 0.0175);
        stages.pop();
        assert!((frame.damage(&stages) - 0.05).abs() < 1e-6);
        let failed = frame.update(&stages, Vec3::ZERO, &mut reload, 0.34);
        assert_eq!((failed.damage, failed.part), (1., Some(Part::Main)));
    }
}
