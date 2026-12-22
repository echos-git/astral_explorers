//! Stage-specific mass moments and drag faces, baked once on launch.
//! Positions are in body axes (+Y toward the nose), measured from the tip.
use crate::{
    craft::{MAX_PARTS, Part, Report},
    flight::{Gear, Stage, Vec3},
};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

const MAX_THROW: f64 = PI / 12.;
const FIN_RADIUS: f64 = 2.15;
const FIN_AREA: f64 = 0.8;

#[derive(Debug)]
pub(crate) struct Airframe {
    stacks: Vec<Stack>,
}

#[derive(Debug, Clone, Copy)]
pub struct Properties {
    pub mass: f64,
    /// Body-axis moments about the instantaneous center of mass, kg m².
    /// The attitude model neglects products of inertia.
    pub inertia: Vec3,
    pub center: Vec3,
    stack: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Loads {
    pub force: Vec3,
    pub torque: Vec3,
}
impl Loads {
    fn apply(&mut self, arm: Vec3, force: Vec3) {
        self.force = self.force + force;
        self.torque = self.torque + arm.cross(force);
    }
}

pub struct Flow {
    pub density: f64,
    pub velocity: Vec3,
    pub omega: Vec3,
    pub fins: Vec3,
}

#[derive(Debug, Clone, Copy, Default)]
struct Moments {
    mass: f64,
    first: Vec3,
    diagonal: Vec3,
}
// Diagonal of the parallel-axis tensor per unit mass.
fn shift(Vec3 { x, y, z }: Vec3) -> Vec3 {
    Vec3::new(y * y + z * z, x * x + z * z, x * x + y * y)
}

impl Moments {
    // Cylindrical part plus parallel-axis term, all about the same origin.
    fn cylinder(&mut self, center: Vec3, axis: Vec3, radius: f64, height: f64, mass: f64) {
        let transverse = radius * radius / 4. + height * height / 12.;
        let axial = radius * radius / 2.;
        let own = Vec3::new(axial, axial, axial) + shift(axis) * (transverse - axial);
        self.mass += mass;
        self.first = self.first + center * mass;
        self.diagonal = self.diagonal + (own + shift(center)) * mass;
    }
    fn plus(self, other: Self, fraction: f64) -> Self {
        Self {
            mass: self.mass + other.mass * fraction,
            first: self.first + other.first * fraction,
            diagonal: self.diagonal + other.diagonal * fraction,
        }
    }
}

#[derive(Debug)]
struct Stack {
    sites: Vec<Site>,
    thrust_moment: Vec3,
    thrust_axis: Vec3,
    has_gear: bool,
    // Upper stages remain full while this stage drains proportionally.
    fixed: Moments,
    fuel: Moments,
    fins: Option<Fins>,
}

#[derive(Debug)]
struct Site {
    center: Vec3,
    axis: Vec3,
    // Effective areas (Cd * m²) of the three flow orientations.
    fore: f64,
    aft: f64,
    side: f64,
    gear: bool,
    engine: Option<Part>,
    thrust_share: f64,
}

#[derive(Debug)]
struct Fins {
    site: usize,
    center: Vec3,
    axis: Vec3,
    radial: [Vec3; 4],
}
impl Fins {
    // Positive hinge rotation about R sends the leading edge toward R × Y.
    // The resulting normal force in forward flight gives a moment along
    // arm.y * R - FIN_RADIUS * Y. The tail's arm.y is negative.
    fn angle(radial: Vec3, command: Vec3) -> f64 {
        -MAX_THROW * (radial.dot(command) + command.y).clamp(-1., 1.)
    }
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(x), f64::from(y), f64::from(z))
}

impl Airframe {
    /// Bake the visible columns after each cut. Only two faces on the
    /// same column shield one another, including across a stack decoupler.
    pub fn new(report: &Report) -> Self {
        use Part::*;
        let mut stacks = Vec::with_capacity(report.groups.len());
        for group in &report.groups {
            let mut sites = Vec::<Site>::with_capacity(group.instances.len());
            // Column numbers are assigned once for the full vehicle. A cut
            // may leave gaps, but no column can lack a part before launch.
            let mut previous: [Option<(usize, f64, Vec3)>; MAX_PARTS] = [None; MAX_PARTS];
            let mut fixed = Moments::default();
            let mut fuel = Moments::default();
            let mut fins = None;
            let mut thrust_moment = Vec3::ZERO;
            let supply = &report.groups[group.stage.feed].parts;
            for (i, instance) in group.instances.iter().enumerate() {
                let part = instance.part;
                let spec = part.spec();
                let radius = f64::from(spec.width) * 0.5;
                let height = f64::from(spec.height);
                let pose = instance.transform();
                let p = vector(pose.center());
                let axis = vector(pose.direction([0., 1., 0.]));
                if spec.fuel > 0. && supply.contains(&instance.index) {
                    fixed.cylinder(p, axis, radius, height, spec.dry);
                    fuel.cylinder(p, axis, radius, height, spec.fuel);
                } else {
                    fixed.cylinder(p, axis, radius, height, spec.dry + spec.fuel);
                }
                if instance.firing {
                    thrust_moment = thrust_moment + p.cross(axis) * spec.thrust;
                }

                let disk = PI * radius * radius;
                let bottom = p - axis * (height * 0.5);
                let top = p + axis * (height * 0.5);
                let above = previous[instance.column].replace((i, disk, bottom));
                let covered = if let Some((j, prev_disk, prev_bottom)) = above
                    && (axis - sites[j].axis).len() < 1e-5
                    && (top - prev_bottom).len() < 0.001
                {
                    let overlap = disk.min(prev_disk);
                    sites[j].aft = (prev_disk - overlap) * 0.73;
                    overlap
                } else {
                    0.
                };
                let face_cd = match part {
                    Capsule => 0.145,
                    Adapter | Booster => 0.12,
                    _ => 0.82,
                };
                let side_cd = if part == Booster { 0.48 } else { 0.45 };
                sites.push(Site {
                    center: p,
                    axis,
                    fore: (disk - covered) * face_cd,
                    aft: 0.73 * disk,
                    side: side_cd * height * radius * 2.,
                    gear: part == Gear,
                    engine: instance.firing.then_some(part),
                    thrust_share: if instance.firing {
                        spec.thrust / group.stage.thrust
                    } else {
                        0.
                    },
                });
                if part == Main && instance.column == 0 && instance.exposed {
                    fins = Some(Fins {
                        site: i,
                        center: vector(pose.point([0., 1.05 - spec.height, 0.])),
                        axis,
                        radial: std::array::from_fn(|j| {
                            let (x, z) = (FRAC_PI_4 + j as f64 * FRAC_PI_2).sin_cos();
                            vector(pose.direction([x as f32, 0., z as f32]))
                        }),
                    });
                }
            }
            if group.stage.thrust > 0. {
                thrust_moment = thrust_moment * group.stage.thrust.recip();
            }
            stacks.push(Stack {
                sites,
                thrust_moment,
                thrust_axis: group.stage.axis,
                fixed,
                fuel,
                fins,
                has_gear: group.instances.iter().any(|p| p.part == Gear),
            });
        }
        Self { stacks }
    }

    pub fn properties(&self, stages: &[Stage]) -> Properties {
        let stack = stages.len() - 1;
        let current = &self.stacks[stack];
        let fraction = stages[stack].fuel_fraction(current.fuel.mass);
        let m = current.fixed.plus(current.fuel, fraction);
        let center = m.first * m.mass.recip();
        let inertia = m.diagonal - shift(center) * m.mass;
        Properties {
            mass: m.mass,
            inertia,
            center,
            stack,
        }
    }

    /// Re-bake only on damage changes. A disabled nozzle contributes
    /// neither propellant flow nor a share of steering or thrust loads.
    pub fn apply_damage(&mut self, row: usize, stage: &mut Stage, damage: &[u8]) {
        let stack = &mut self.stacks[row];
        debug_assert_eq!(stack.sites.len(), damage.len());
        let mut thrust = 0.;
        let mut flow = 0.;
        let mut axis = Vec3::ZERO;
        let mut moment = Vec3::ZERO;
        stack.has_gear = false;
        for (site, &loss) in stack.sites.iter_mut().zip(damage) {
            site.gear &= loss < 100;
            stack.has_gear |= site.gear;
            if let Some(engine) = site.engine {
                let spec = engine.spec();
                let output = spec.thrust * (1. - f64::from(loss) * 0.01);
                site.thrust_share = output;
                thrust += output;
                flow += output / spec.isp;
                axis = axis + site.axis * output;
                moment = moment + site.center.cross(site.axis) * output;
            }
        }
        let scale = if thrust > 0. { thrust.recip() } else { 0. };
        for site in &mut stack.sites {
            site.thrust_share *= scale;
        }
        stage.thrust = thrust;
        stage.isp = if flow > 0. { thrust / flow } else { 0. };
        stage.axis = axis * scale;
        stack.thrust_axis = stage.axis;
        stack.thrust_moment = moment * scale;
    }

    /// Transport the combined engine moment from the model origin to the
    /// current center of mass. All active nozzles share one throttle.
    pub fn thrust_torque(&self, props: Properties, force: f64) -> Vec3 {
        let stack = &self.stacks[props.stack];
        (stack.thrust_moment - props.center.cross(stack.thrust_axis)) * force
    }

    pub fn has_gear(&self, stages: &[Stage]) -> bool {
        self.stacks[stages.len() - 1].has_gear
    }

    pub fn has_fins(&self, props: Properties) -> bool {
        self.stacks[props.stack].fins.is_some()
    }
    pub fn fin_angles(&self, props: Properties, command: Vec3) -> [f32; 4] {
        self.stacks[props.stack].fins.as_ref().map_or([0.; 4], |f| {
            f.radial.map(|r| Fins::angle(r, command) as f32)
        })
    }

    /// Keep the aggregate drive and the structural inputs consistent.
    /// The command part carries the wheel couple. Share the remaining
    /// steering torque among the same nozzles that supply thrust.
    pub fn drive(
        &self,
        props: Properties,
        parts: &mut [Loads],
        force: f64,
        wheel: Vec3,
        steering: Vec3,
    ) {
        parts[0].torque = parts[0].torque + wheel;
        if force != 0. {
            for (part, site) in parts.iter_mut().zip(&self.stacks[props.stack].sites) {
                if site.thrust_share > 0. {
                    part.force = part.force + site.axis * (force * site.thrust_share);
                    part.torque = part.torque + steering * site.thrust_share;
                }
            }
        }
    }

    /// Air-relative velocity at each part includes the spin of the vehicle.
    /// Weight axial and cross-flow areas by squared direction cosines.
    /// No node or geometry lookups are needed in the integration loop.
    pub fn loads(
        &self,
        props: Properties,
        gear: Gear,
        flow: Flow,
        mut parts: Option<(&mut [Loads], &mut [f64])>,
    ) -> Loads {
        let Flow {
            density,
            velocity,
            omega,
            fins,
        } = flow;
        let mut result = Loads::default();
        if density <= 0. {
            return result;
        }
        let stack = &self.stacks[props.stack];
        let half_rho = 0.5 * density;
        for (i, site) in stack.sites.iter().enumerate() {
            let arm = site.center - props.center;
            let v = velocity + omega.cross(arm);
            let speed_sq = v.dot(v);
            if speed_sq == 0. {
                continue;
            }
            let along = v.dot(site.axis);
            let axial = if along >= 0. { site.fore } else { site.aft };
            let mut pressure_area =
                axial * along * along + site.side * (speed_sq - along * along).max(0.);
            if site.gear && gear == Gear::Deployed {
                pressure_area += 1.25 * speed_sq;
            }
            let force = v * (-half_rho * pressure_area / speed_sq.sqrt());
            result.apply(arm, force);
            if let Some((sites, watts)) = &mut parts {
                sites[i].force = force;
                watts[i] = -force.dot(v);
            }
        }
        if let Some(tail) = &stack.fins {
            for r in tail.radial {
                let arm = r * FIN_RADIUS + tail.center - props.center;
                let v = velocity + omega.cross(arm);
                let speed_sq = v.dot(v);
                if speed_sq == 0. {
                    continue;
                }
                let (s, c) = Fins::angle(r, fins).sin_cos();
                let normal = r.cross(tail.axis) * c - tail.axis * s;
                // A normal-pressure approximation provides lift and induced
                // drag together. The slope softens toward broadside flow.
                let incidence = v.dot(normal) / speed_sq.sqrt();
                let cn = incidence * (2.3 - 1.15 * incidence * incidence);
                let force = normal * (-half_rho * FIN_AREA * speed_sq * cn);
                result.apply(arm, force);
                if let Some((sites, watts)) = &mut parts {
                    watts[tail.site] -= force.dot(v);
                    sites[tail.site]
                        .apply(arm - (stack.sites[tail.site].center - props.center), force);
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Craft;

    #[test]
    fn offset_and_tilt_change_the_thrust_line_and_expose_misaligned_faces() {
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        c.insert(Part::Main, 1).unwrap();
        let mut pose = c.pose(1).unwrap();
        pose.offset[0] = 100;
        c.set_pose(1, pose).unwrap();
        let report = c.check();
        let a = Airframe::new(&report);
        let p = a.properties(&report.stages().unwrap());
        assert!((a.thrust_torque(p, 1.).z - 15240. / 16040.).abs() < 1e-9);
        assert!(a.stacks[0].sites[1].fore > 0.);
        pose.rotation[2] = 90;
        c.set_pose(1, pose).unwrap();
        let report = c.check();
        assert!((report.groups[0].stage.axis + Vec3::X).len() < 1e-6);
        let a = Airframe::new(&report);
        let p = a.properties(&report.stages().unwrap());
        assert!(a.thrust_torque(p, 1.).z < 0.);
    }

    #[test]
    fn radial_mass_thrust_and_drag_follow_fuel_and_release() {
        let mut core = Craft::empty();
        core.insert(Part::Core, 0).unwrap();
        core.insert(Part::Main, 1).unwrap();
        let bare = core.check();
        let frame = Airframe::new(&bare);
        let bare_props = frame.properties(&bare.stages().unwrap());
        let drag = |a: &Airframe, p| {
            -a.loads(
                p,
                Gear::Stowed,
                Flow {
                    density: 2.,
                    velocity: Vec3::Y,
                    omega: Vec3::ZERO,
                    fins: Vec3::ZERO,
                },
                None,
            )
            .force
            .y
        };
        let frontal = drag(&frame, bare_props);
        for count in [1, 2] {
            let mut craft = core.clone();
            let rack = craft.attach(Part::Radial, 0, 90, 0, count).unwrap();
            craft.mount(Part::Booster, rack).unwrap();
            let report = craft.check();
            let a = Airframe::new(&report);
            let mut stages = report.stages().unwrap();
            let p = a.properties(&stages);
            let moment = a.thrust_torque(p, 1.);
            let expected =
                frontal + f64::from(count) * PI * (0.82 * 0.29f64.powi(2) + 0.12 * 0.71f64.powi(2));
            assert!((drag(&a, p) - expected).abs() < 1e-6);
            assert!(a.has_fins(p));
            assert_eq!(a.thrust_torque(p, 0.), Vec3::ZERO);
            stages.last_mut().unwrap().fuel = 0.;
            let empty = a.properties(&stages);
            if count == 1 {
                assert!(p.center.x > empty.center.x && empty.center.x > 0.);
                assert!(moment.z > 0.);
                assert!(a.thrust_torque(empty, 1.).z > moment.z);
            } else {
                assert!(p.center.x.hypot(p.center.z) < 1e-6);
                assert!(moment.len() < 1e-6);
            }
            stages.pop();
            let released = a.properties(&stages);
            assert_eq!(released.center, bare_props.center);
            assert_eq!(released.inertia, bare_props.inertia);
            assert_eq!(drag(&a, released), frontal);
            assert_eq!(a.thrust_torque(released, 1.), Vec3::ZERO);
        }
    }

    #[test]
    fn covered_faces_and_stage_release() {
        // Compare at unit dynamic pressure. An extra inline tank changes
        // broadside drag but both axial disks are completely shielded.
        let drag = |c: &Craft, direction: Vec3, separate: bool| {
            let report = c.check();
            let a = Airframe::new(&report);
            let mut stages = report.stages().unwrap();
            if separate {
                stages.pop();
            }
            let p = a.properties(&stages);
            -a.loads(
                p,
                Gear::Stowed,
                Flow {
                    density: 2.,
                    velocity: direction,
                    omega: Vec3::ZERO,
                    fins: Vec3::ZERO,
                },
                None,
            )
            .force
            .dot(direction)
        };
        let mut c = Craft::default();
        let fore = drag(&c, Vec3::Y, false);
        let side = drag(&c, Vec3::X, false);
        assert!((1.4..1.8).contains(&fore));
        c.insert(Part::Tank, 1).unwrap();
        assert_eq!(fore, drag(&c, Vec3::Y, false));
        assert!(drag(&c, Vec3::X, false) > side);
        assert!(drag(&c, Vec3::Y, true) < fore);
        assert!(drag(&c, Vec3::Y * -1., true) > fore);
        c.insert(Part::Core, 1).unwrap();
        assert!(drag(&c, Vec3::Y, false) > fore);
    }

    #[test]
    fn atlas_controls_follow_dynamic_pressure_and_stage() {
        let mut c = Craft::default();
        c.rotate(7, false).unwrap();
        let report = c.check();
        let mut stages = report.stages().unwrap();
        let a = Airframe::new(&report);
        let torque = |p, rho, command| {
            a.loads(
                p,
                Gear::Stowed,
                Flow {
                    density: rho,
                    velocity: Vec3::Y * 100.,
                    omega: Vec3::ZERO,
                    fins: command,
                },
                None,
            )
            .torque
        };
        let p = a.properties(&stages);
        for command in [Vec3::X, Vec3::Y, Vec3::Z] {
            let moment = torque(p, 1., command).dot(command);
            assert!(moment > 0.);
            assert_eq!(torque(p, 0.5, command).dot(command), 0.5 * moment);
            assert_eq!(torque(p, 0., command), Vec3::ZERO);
        }
        stages.pop();
        let separated = a.properties(&stages);
        assert!(separated.inertia.x < p.inertia.x);
        assert_eq!(torque(separated, 1., Vec3::X), Vec3::ZERO);
    }
}
