//! Rigid hulls against the rotating spherical surface. Profile rings and
//! point features are baked in the same model space as the mass moments.
//! Only the current contact set needs planetary precision.
use super::{Attitude, Body, Gear, LAND_HORIZONTAL, LAND_VERTICAL, State, Vec3, rotation::Basis};
use crate::{
    airframe::{Loads, Properties},
    craft::{Group, Part, RAIL_DEPTH},
};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

// Include coplanar contacts across a foot, even on the smaller primary.
const SKIN: f64 = 0.00018;

#[derive(Debug, Default)]
pub(super) struct Contact {
    pub touching: bool,
    pub damaged: bool,
    pub supported: bool,
    pub speed: f64,
}

#[derive(Debug)]
struct Frame {
    center: Vec3,
    axis: Vec3,
    right: Vec3,
    kind: Part,
    id: usize,
}

#[derive(Debug)]
struct Feature {
    at: Vec3,
    radius: f64,
    part: usize,
    gear: Option<Gear>,
    bell: bool,
}

impl Feature {
    /// Closest point on this rim to the center of the planet. The cardinal
    /// fallback also fixes a deterministic ordering for a level touchdown.
    fn nearest(&self, origin: Vec3, frame: &Frame) -> Vec3 {
        if self.radius == 0. {
            return self.at;
        }
        let p = origin + self.at;
        // The double cross removes axial cancellation error before a
        // nearly level ring's tiny projected offset is normalized.
        let radial = frame.axis.cross(p.cross(frame.axis));
        let len = radial.len();
        let dir = if len < 1e-8 {
            frame.right
        } else {
            radial * (-1. / len)
        };
        self.at + dir * self.radius
    }
}

#[derive(Debug)]
pub(super) struct Hull {
    frames: Vec<Frame>,
    pub damage: Vec<u8>,
    features: Vec<Feature>,
    midpoint: Vec3,
    extent: f64,
    points: Vec<Point>,
}

// Gameplay work budgets in joules above the elastic allowance. A larger
// vehicle bearing down on the same hardware consumes more of that budget.
fn capacity(kind: Part) -> f64 {
    match kind {
        Part::Engine => 115_000.,
        Part::Main => 850_000.,
        Part::Booster => 240_000.,
        Part::Gear => 270_000.,
        Part::Tank => 300_000.,
        Part::Core => 1_200_000.,
        Part::Capsule => 450_000.,
        Part::Split | Part::Adapter | Part::Radial => 90_000.,
    }
}

fn percent(loss: f64) -> u8 {
    if loss > 0. {
        (loss * 100.).max(1.) as u8
    } else {
        0
    }
}

fn vec3([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

impl Hull {
    pub fn new(group: &Group) -> Self {
        use Part::{Adapter, Booster, Capsule, Engine, Main, Radial, Tank};
        let mut frames = Vec::with_capacity(group.instances.len());
        let mut features = Vec::with_capacity(group.instances.len() * 4);
        let mut low = Vec3::ZERO;
        let mut high = Vec3::ZERO;
        let mut capacity = 0;
        for (part, v) in group.instances.iter().enumerate() {
            let spec = v.part.spec();
            let h = spec.height;
            let r = spec.width * 0.5;
            let pose = *v;
            frames.push(Frame {
                kind: v.part,
                id: part,
                center: vec3(pose.center()),
                axis: vec3(pose.direction([0., 1., 0.])).normalized(),
                right: vec3(pose.direction([1., 0., 0.])).normalized(),
            });
            let mut add = |local, radius: f32, gear| {
                let at = vec3(pose.point(local));
                let radius = f64::from(radius);
                low.x = low.x.min(at.x - radius);
                low.y = low.y.min(at.y - radius);
                low.z = low.z.min(at.z - radius);
                high.x = high.x.max(at.x + radius);
                high.y = high.y.max(at.y + radius);
                high.z = high.z.max(at.z + radius);
                capacity += if radius == 0. { 1 } else { 4 };
                features.push(Feature {
                    at,
                    radius,
                    part,
                    gear,
                    bell: local[1] == -h && (v.part == Booster || v.exposed && v.part.motor()),
                });
            };
            // Envelope of the load-bearing profiles in vehicle.rs. Cosmetic
            // detail and fin deflection do not move collision geometry.
            let mut ring = |depth: f32, radius| add([0., -depth, 0.], radius, None);
            match v.part {
                Capsule => {
                    ring(0., 0.38);
                    ring(2.79, r);
                    ring(h, 1.25);
                }
                Booster => {
                    ring(0., 0.);
                    ring(0.26, 0.215);
                    ring(1.21, 0.68);
                    ring(1.47, r);
                    ring(5.68, r);
                    ring(h, 0.51);
                    for a in [-50_f32, 0., 50.] {
                        let (x, z) = a.to_radians().sin_cos();
                        for d in [5.48, 6.02] {
                            add([x * 1.4, -d, z * 1.4], 0., None);
                        }
                    }
                }
                Main | Engine if v.exposed => {
                    ring(0., r);
                    ring(0.51, r);
                    if v.part == Engine {
                        ring(h, 0.78);
                    } else {
                        for i in 0..3 {
                            let (x, z) = (i as f32 * TAU / 3.).sin_cos();
                            add([x * 0.795, -h, z * 0.795], 0.48, None);
                        }
                        if v.column == 0 {
                            for j in 0..4 {
                                let (x, z) = (FRAC_PI_4 + j as f32 * FRAC_PI_2).sin_cos();
                                for d in [h - 1.35, h - 0.55] {
                                    add([x * 2.55, -d, z * 2.55], 0., None);
                                }
                            }
                        }
                    }
                }
                Radial => {
                    for x in [-r, r] {
                        for y in [0., -h] {
                            for z in [-0.5, 0.5] {
                                add([x, y, z * RAIL_DEPTH], 0., None);
                            }
                        }
                    }
                }
                Part::Gear => {
                    ring(0., r);
                    ring(h, r);
                    for j in 0..4 {
                        let (x, z) = (FRAC_PI_4 + j as f32 * FRAC_PI_2).sin_cos();
                        add([x * 1.57, 2.91, z * 1.57], 0., Some(Gear::Stowed));
                        for a in [-0.28, 0.28] {
                            for b in [2.95 - 0.23, 2.95 + 0.23] {
                                add(
                                    [x * b + z * a, -2.99, z * b - x * a],
                                    0.,
                                    Some(Gear::Deployed),
                                );
                            }
                        }
                    }
                }
                _ => {
                    ring(
                        0.,
                        if v.part == Adapter {
                            Tank.spec().width * 0.5
                        } else {
                            r
                        },
                    );
                    ring(h, r);
                }
            }
        }
        Self {
            damage: vec![0; frames.len()],
            frames,
            features,
            midpoint: (low + high) * 0.5,
            extent: (high - low).len() * 0.5,
            points: Vec::with_capacity(capacity),
        }
    }

    pub fn set_id(&mut self, slot: usize, id: usize) {
        self.frames[slot].id = id;
    }

    /// Damage follows the pad ordinal through later cuts. Change the
    /// contact profile once when a bell or a set of legs gives way.
    pub fn apply_damage(&mut self, loss: &[f64]) -> bool {
        if !self
            .frames
            .iter()
            .zip(&self.damage)
            .any(|(frame, &old)| percent(loss[frame.id]) != old)
        {
            return false;
        }
        self.features.retain_mut(|site| {
            let frame = &self.frames[site.part];
            if self.damage[site.part] < 100 && loss[frame.id] >= 1. {
                if site.gear.is_some() {
                    return false;
                }
                if site.bell {
                    site.at = site.at + frame.axis * f64::from(frame.kind.crush_depth());
                }
            }
            true
        });
        for (frame, value) in self.frames.iter().zip(&mut self.damage) {
            *value = percent(loss[frame.id]);
        }
        true
    }

    pub fn destroyed(&self) -> bool {
        let mut pod_lost = false;
        let mut surviving = false;
        for (frame, &damage) in self.frames.iter().zip(&self.damage) {
            if frame.kind == Part::Capsule {
                if damage < 100 {
                    return false;
                }
                pod_lost = true;
            }
            surviving |= damage < 100;
        }
        pod_lost || !surviving
    }

    pub fn worst_hit(&self) -> Option<(Part, u8)> {
        self.frames
            .iter()
            .zip(&self.damage)
            .filter(|&(_, &loss)| loss > 0)
            .max_by_key(|&(_, &loss)| loss)
            .map(|(frame, &loss)| (frame.kind, loss))
    }

    /// Conservative extent about a moving mass center, for both gear poses.
    pub fn radius(&self, center: Vec3) -> f64 {
        self.extent + (self.midpoint - center).len()
    }

    pub fn clearance(&self, body: Body, pos: Vec3, basis: Basis, center: Vec3, gear: Gear) -> f64 {
        let origin = basis.local(pos) - center;
        let mut nearest = f64::INFINITY;
        for feature in &self.features {
            if feature.gear.is_some_and(|g| g != gear) {
                continue;
            }
            let p = origin + feature.nearest(origin, &self.frames[feature.part]);
            nearest = nearest.min(p.dot(p));
        }
        nearest.sqrt() - body.radius()
    }

    /// Both State fields are primary-relative. Work in rotating ground
    /// velocity, resolved in the vehicle axes. Projection removes geometric
    /// overlap without injecting kinetic energy into the velocity solve.
    pub fn solve(
        &mut self,
        body: Body,
        local: &mut State,
        attitude: &mut Attitude,
        props: Properties,
        loss: &mut [f64],
        gear: Gear,
    ) -> Contact {
        attitude.parts.fill(Loads::default());
        self.points.clear();
        let basis = attitude.basis;
        let gap = self.clearance(body, local.r, basis, props.center, gear);
        if gap > SKIN {
            return Contact::default();
        }
        let up = local.r.normalized();
        if gap < 0. {
            local.r = local.r + up * (1e-9 - gap);
        }
        let origin = basis.local(local.r) - props.center;
        let mut motion = Motion {
            velocity: basis.local(local.v - body.surface_velocity(local.r)),
            spin: attitude.omega(props.inertia) + basis.local(Vec3::Z * body.angular_speed()),
            inv_mass: props.mass.recip(),
            inv_i: Vec3::new(
                props.inertia.x.recip(),
                props.inertia.y.recip(),
                props.inertia.z.recip(),
            ),
        };
        let limit_sq = (body.radius() + SKIN).powi(2);
        for feature in &self.features {
            if feature.gear.is_some_and(|g| g != gear) {
                continue;
            }
            let frame = &self.frames[feature.part];
            let first = feature.nearest(origin, frame);
            let p = origin + first;
            if p.dot(p) > limit_sq {
                continue;
            }
            // A flat rim carries moments. Use its other three quadrants
            // only when they really are within the same thin contact band.
            let a = first - feature.at;
            let b = frame.axis.cross(a);
            let count = if feature.radius == 0. { 1 } else { 4 };
            for radial in [a, b, a * -1., b * -1.].into_iter().take(count) {
                let pos = feature.at + radial;
                let surface = origin + pos;
                if surface.dot(surface) > limit_sq {
                    continue;
                }
                self.points
                    .push(motion.point(pos - props.center, surface.normalized(), feature));
            }
        }
        // Only the final accumulated impulses are applied to the vehicle.
        let before = motion;
        // Start a flat impact with the translational impulse shared over
        // its footprint. Starting one rim point at a time leaves spurious
        // spin on tall rockets even after several friction iterations.
        if self.points.len() > 1 {
            let share = props.mass / self.points.len() as f64;
            for point in &mut self.points {
                let vn = before.at(point.arm).dot(point.normal);
                point.push = (point.rebound - vn).max(0.) * share;
                motion.apply(point.arm, point.normal * point.push);
            }
        }
        for _ in 0..24 {
            for point in &mut self.points {
                motion.project(point);
            }
        }
        let mut result = Contact::default();
        let mut total = Loads::default();
        for point in &self.points {
            let impulse = point.normal * point.push + point.friction;
            if point.push == 0. && point.separating {
                continue;
            }
            result.touching = true;
            let frame = &self.frames[point.part];
            result.speed = result.speed.max(before.at(point.arm).len());
            let damage = &mut loss[frame.id];
            if point.push > 0. && *damage < 1. {
                let work = point.damaging_work(&before, &motion);
                if work > 0. {
                    *damage = (*damage + work / capacity(frame.kind)).min(1.);
                    result.damaged |= percent(*damage) != self.damage[point.part];
                }
            }
            let part = &mut attitude.parts[point.part];
            let offset = props.center + point.arm - frame.center;
            part.force = part.force + impulse;
            part.torque = part.torque + offset.cross(impulse);
            total.force = total.force + impulse;
            total.torque = total.torque + point.arm.cross(impulse);
        }
        local.v = local.v + basis.world(total.force) * motion.inv_mass;
        attitude.momentum = attitude.momentum + basis.world(total.torque);
        result.supported = result.touching && supported(&self.points, basis.local(up));
        result
    }
}

#[derive(Debug)]
struct Point {
    part: usize,
    arm: Vec3,
    normal: Vec3,
    normal_mass: f64,
    tangent_mass: f64,
    grip: f64,
    push: f64,
    friction: Vec3,
    cushion: f64,
    rebound: f64,
    separating: bool,
}

impl Point {
    /// Work removed by the solved impulse equals minus its dot product
    /// with midpoint velocity. Summing over a rim therefore shares one
    /// energy loss between its points, independent of iteration count.
    fn damaging_work(&self, before: &Motion, after: &Motion) -> f64 {
        let incoming = before.at(self.arm);
        let normal = incoming.dot(self.normal);
        let slip = incoming - self.normal * normal;
        let slip2 = slip.dot(slip);
        if -normal <= self.cushion && slip2 <= LAND_HORIZONTAL.powi(2) {
            return 0.;
        }
        let mid = (incoming + after.at(self.arm)) * 0.5;
        let compression = -self.push * mid.dot(self.normal);
        let scrape = -self.friction.dot(mid);
        // Only energy above the soft-landing and slip allowances counts.
        // Coupled contact can return work along one of the two axes.
        let mut work = 0.;
        if -normal > self.cushion {
            work += compression.max(0.) * (1. - (self.cushion / normal).powi(2));
        }
        if slip2 > LAND_HORIZONTAL.powi(2) {
            work += scrape.max(0.) * (1. - LAND_HORIZONTAL.powi(2) / slip2);
        }
        work.min((compression + scrape).max(0.))
    }
}

// A support polygon contains the gravity line strictly inside it iff
// no closed half-plane through the mass center contains all its vertices.
fn supported(points: &[Point], up: Vec3) -> bool {
    if points.len() < 3 {
        return false;
    }
    let mut nonzero = false;
    for p in points {
        let side = up.cross(p.arm);
        if side.dot(side) < 1e-14 {
            continue;
        }
        nonzero = true;
        if !points.iter().any(|q| side.dot(q.arm) < -1e-8) {
            return false;
        }
    }
    nonzero
}

#[derive(Clone, Copy)]
struct Motion {
    velocity: Vec3,
    spin: Vec3,
    inv_mass: f64,
    inv_i: Vec3,
}
impl Motion {
    fn at(&self, arm: Vec3) -> Vec3 {
        self.velocity + self.spin.cross(arm)
    }
    fn rotate(&self, torque: Vec3) -> Vec3 {
        Vec3::new(
            torque.x * self.inv_i.x,
            torque.y * self.inv_i.y,
            torque.z * self.inv_i.z,
        )
    }
    fn apply(&mut self, arm: Vec3, impulse: Vec3) {
        self.velocity = self.velocity + impulse * self.inv_mass;
        self.spin = self.spin + self.rotate(arm.cross(impulse));
    }
    fn point(&self, arm: Vec3, normal: Vec3, feature: &Feature) -> Point {
        let foot = feature.gear == Some(Gear::Deployed);
        let vn = self.at(arm).dot(normal);
        let axis = arm.cross(normal);
        let normal_mass = (self.inv_mass + axis.dot(self.rotate(axis))).recip();
        // Bound both eigenvalues of the tangent inverse mass by its trace
        // (minus one copy of the isotropic translation). This keeps the
        // projected disk step dissipative even on a long, asymmetric hull.
        let r2 = arm.dot(arm);
        let rotational = self.inv_i.x * (r2 - arm.x * arm.x)
            + self.inv_i.y * (r2 - arm.y * arm.y)
            + self.inv_i.z * (r2 - arm.z * arm.z);
        let tangent_mass = (self.inv_mass + rotational - axis.dot(self.rotate(axis))).recip();
        let normal_limit = if foot { LAND_VERTICAL } else { 2. };
        Point {
            part: feature.part,
            arm,
            normal,
            normal_mass,
            tangent_mass,
            grip: if foot { 0.9 } else { 0.45 },
            push: 0.,
            friction: Vec3::ZERO,
            cushion: normal_limit,
            // No rebound from static support. Hard strikes return a small
            // fraction of excess closing speed along the local normal.
            rebound: ((-vn - normal_limit) * 0.1).clamp(0., 1.5),
            separating: vn > 1e-7,
        }
    }
    fn project(&mut self, p: &mut Point) {
        let normal_speed = self.at(p.arm).dot(p.normal);
        let push = (p.push + (p.rebound - normal_speed) * p.normal_mass).max(0.);
        self.apply(p.arm, p.normal * (push - p.push));
        p.push = push;

        let velocity = self.at(p.arm);
        let slip = velocity - p.normal * velocity.dot(p.normal);
        let mut next = p.friction - slip * p.tangent_mass;
        let limit = p.grip * push;
        let squared = next.dot(next);
        if squared > limit * limit {
            next = next * (limit / squared.sqrt());
        }
        self.apply(p.arm, next - p.friction);
        p.friction = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{airframe::Airframe, craft::Craft};

    fn lander() -> (Hull, Attitude, Properties, [f64; 3]) {
        let mut craft = Craft::empty();
        for part in [Part::Tank, Part::Gear, Part::Engine] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let report = craft.check();
        let props = Airframe::new(&report).properties(&report.stages().unwrap());
        let mut attitude = Attitude::new(craft.count());
        attitude.match_surface_spin(Body::Vale, props.inertia);
        (Hull::new(&report.groups[0]), attitude, props, [0.; 3])
    }

    #[test]
    fn feet_absorb_impulse_and_grip_in_the_surface_frame() {
        let (mut hull, mut attitude, props, mut loss) = lander();
        let planet = Body::Vale;
        let r = Vec3::Y * (planet.radius() + 3.45 + 2.99 + props.center.y);
        let mut state = State {
            r,
            v: planet.surface_velocity(r) + Vec3::new(0.3, -1.5, 0.),
        };
        let before = state.v;
        let hit = hull.solve(
            planet,
            &mut state,
            &mut attitude,
            props,
            &mut loss,
            Gear::Deployed,
        );
        assert!(hit.touching && hit.supported && !hit.damaged);
        assert!((state.v - planet.surface_velocity(r)).len() < 0.001);
        assert_eq!(attitude.parts[0].force, Vec3::ZERO);
        assert_eq!(attitude.parts[2].force, Vec3::ZERO);
        assert!((attitude.parts[1].force - (state.v - before) * props.mass).len() < 1e-8);
        // A launch immediately after contact must not receive a second kick.
        state.v = state.v + Vec3::Y;
        let before = state.v;
        assert!(
            !hull
                .solve(
                    planet,
                    &mut state,
                    &mut attitude,
                    props,
                    &mut loss,
                    Gear::Deployed
                )
                .touching
        );
        assert_eq!(state.v, before);
    }

    #[test]
    fn tilt_selects_the_low_foot_and_spin_can_strike_without_descent() {
        let (mut hull, mut attitude, props, mut loss) = lander();
        let planet = Body::Vale;
        attitude.basis = attitude.basis.turn(Vec3::Z * 0.21);
        let basis = attitude.basis;
        let initial = Vec3::Y * planet.radius();
        let gap = |gear| hull.clearance(planet, initial, basis, props.center, gear);
        assert!(gap(Gear::Deployed) < gap(Gear::Stowed) - 0.7);
        let r = initial - Vec3::Y * (gap(Gear::Deployed) + 0.001);
        let mut state = State {
            r,
            v: planet.surface_velocity(r) - Vec3::Y,
        };
        let hit = hull.solve(
            planet,
            &mut state,
            &mut attitude,
            props,
            &mut loss,
            Gear::Deployed,
        );
        assert!(hit.touching && !hit.supported && !hit.damaged);
        assert!(attitude.momentum.z < 0.);
        assert!(
            hull.clearance(planet, state.r, basis, props.center, Gear::Deployed)
                .abs()
                < 1e-7
        );
        attitude.momentum = Vec3::Z * (6. * props.inertia.z);
        state.v = planet.surface_velocity(state.r);
        let hit = hull.solve(
            planet,
            &mut state,
            &mut attitude,
            props,
            &mut loss,
            Gear::Deployed,
        );
        assert!(hit.damaged && hit.speed > LAND_VERTICAL);
        assert!(loss[1] > 0. && loss[0] == 0. && loss[2] == 0.);
    }
}
