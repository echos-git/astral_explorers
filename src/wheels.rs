//! Physical wheels on independent suspension. The rounded tread
//! uses a single spherical witness. On a level axle its rolling radius
//! is exact, while lateral edges and strongly banked wheels are approximate.
use super::{BodyId, Drive, JointId, JointKind, Mechanism, Rigid, Vec3};
use crate::encounter::Piece;

#[derive(Debug, Clone, Copy)]
pub(super) struct Steering {
    pub angle: f64,
    pub target: Option<f64>,
    pub torque: f64,
    pub rate: f64,
    pub row: usize,
    pub work: f64,
}
impl Mechanism {
    /// Install a powered kingpin around the suspension axis. The axle
    /// is still restrained in camber. Tire forces can backdrive the rack.
    pub fn steerable(&mut self, id: JointId, torque: f64, rate: f64) {
        assert!(torque > 0. && rate > 0. && (torque + rate).is_finite());
        let joint = &mut self.joints[id.0];
        assert!(
            joint.attached
                && matches!(joint.kind, JointKind::Wheel { .. })
                && joint.steering.is_none()
        );
        joint.steering = Some(Steering {
            angle: 0.,
            target: Some(0.),
            torque,
            rate,
            row: 0,
            work: 0.,
        });
    }
    pub fn steer(&mut self, id: JointId, radians: f64) {
        assert!(radians.is_finite());
        self.joints[id.0]
            .steering
            .as_mut()
            .expect("fixed axle")
            .target = Some(radians.clamp(-1.4, 1.4));
    }
    /// Cut both motors at a wheel. Keep the physical kingpin, camber
    /// constraint, suspension and current angle, including any backdrive.
    pub fn coast_wheel(&mut self, id: JointId) {
        let joint = &mut self.joints[id.0];
        assert!(matches!(joint.kind, JointKind::Wheel { .. }));
        joint.drive = Drive::Off;
        if let Some(rack) = &mut joint.steering {
            rack.target = None;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    pub disk: BodyId,
    pub drive: JointId,
}

#[derive(Clone, Copy, Debug)]
pub struct RunningGear {
    pub frame: BodyId,
    pub wheels: [Wheel; 4],
}

impl RunningGear {
    pub const RADIUS: f64 = 0.25;
    pub const WIDTH: f64 = 0.16;
    pub const DECK: Vec3 = Vec3::new(1.56, 0.20, 0.92);
    pub const KG: f64 = 80.;
    pub const HALF_TRACK: f64 = 0.615;
    pub const HALF_BASE: f64 = 0.57;
    pub const RIDE_HEIGHT: f64 = 0.52;
    pub const TRAVEL_LIMIT: f64 = 0.10;

    pub fn tread() -> Piece {
        Piece::sphere(Vec3::ZERO, Self::RADIUS)
    }

    pub(crate) fn hub(i: usize) -> Vec3 {
        let side = if i.is_multiple_of(2) { -1. } else { 1. };
        let end = if i < 2 { 1. } else { -1. };
        Vec3::new(
            end * Self::HALF_BASE,
            Self::RADIUS - Self::RIDE_HEIGHT,
            side * Self::HALF_TRACK,
        )
    }

    pub(crate) fn bend(&self, world: &mut Mechanism, i: usize, rest: crate::flight::Deflection) {
        let joint = &mut world.joints[self.wheels[i].drive.0];
        let hub = Self::hub(i);
        let pose = crate::flight::PartPose::new(hub, rest);
        let target = super::Socket {
            local: hub + rest.translation,
            axis: pose.direction(Vec3::Y),
            guide: pose.direction(Vec3::Z),
        };
        if joint.sockets[0] == target {
            return;
        }
        // A deformed support can move the spring seat, but cannot push
        // that seat through the wheel's end stop at a fixed body pose.
        // Leave any existing solver error to the coupled projection.
        joint.sockets[0] = target;
        if let Some(stops) = joint.stops {
            let [(a, [n, ..]), (b, _)] = joint.frames(&world.bodies);
            let travel = n.dot(b - a);
            let allowed = travel.clamp(stops.low.min(joint.travel), stops.high.max(joint.travel));
            joint.sockets[0].local = target.local + target.axis * (travel - allowed);
        }
        joint.refresh_coordinates(&world.bodies);
    }

    /// Launch rolling in +X with four motors off. The origin of the
    /// installation is the ground point below the center of the chassis.
    pub fn install(world: &mut Mechanism, origin: Vec3, speed: f64, g: f64) -> Self {
        let v = Vec3::X * speed;
        let center = origin + Vec3::Y * Self::RIDE_HEIGHT;
        let frame = world.insert(Rigid::block(center, Self::DECK, Self::KG).moving(v, Vec3::ZERO));
        let wheels = std::array::from_fn(|i| {
            let hub = center + Self::hub(i);
            let disk = world.insert(
                Rigid::disk(hub, Vec3::Z, Self::RADIUS, Self::WIDTH, 7.)
                    .moving(v, Vec3::Z * (-speed / Self::RADIUS)),
            );
            let drive = world.connect(
                [frame, disk],
                JointKind::Wheel { axle: Vec3::Z },
                hub,
                Vec3::Y,
                64.,
            );
            // Preload the four springs to share the sprung mass equally.
            let k = 6000.;
            world.suspend(drive, -Self::KG * g / (4. * k), k, 510.);
            world.limit(drive, -Self::TRAVEL_LIMIT, Self::TRAVEL_LIMIT);
            if i < 2 {
                world.steerable(drive, 25., 1.8);
            }
            Wheel { disk, drive }
        });
        Self { frame, wheels }
    }

    /// Ask all four wheels to follow concentric paths about the same
    /// instantaneous turn center. Positive curvature turns toward −Z.
    /// Rate commands specify the rear-center wheel speed in rad/s.
    pub fn command(&self, world: &mut Mechanism, curvature: f64, drive: Drive) {
        let k = curvature.clamp(-0.5, 0.5);
        for (i, wheel) in self.wheels.iter().enumerate() {
            let side = if i.is_multiple_of(2) { -1. } else { 1. };
            let along = 1. + k * side * Self::HALF_TRACK;
            let across = if i < 2 { k * 2. * Self::HALF_BASE } else { 0. };
            if i < 2 {
                world.steer(wheel.drive, across.atan2(along));
            }
            let demand = match drive {
                Drive::Rate(w) => Drive::Rate(w * (along * along + across * across).sqrt()),
                other => other,
            };
            world.command(wheel.drive, demand);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const G: f64 = 9.81;
    const DT: f64 = 1. / 60.;

    fn energy(w: &Mechanism) -> f64 {
        w.energy()
            + w.bodies
                .iter()
                .map(|b| b.mass.map_or(0., |m| m.kg * G * b.center.y))
                .sum::<f64>()
    }

    #[test]
    fn blocked_bend_is_taken_up_on_unloading_without_moving_the_disk() {
        for sign in [-1., 1.] {
            let mut rig = Mechanism::default();
            let gear = RunningGear::install(&mut rig, Vec3::ZERO, 2., G);
            let wheel = gear.wheels[0];
            let joint = wheel.drive.0;
            let disk = wheel.disk.0;
            let axis = Vec3::Y * sign;
            let stop = RunningGear::TRAVEL_LIMIT;
            let initial = rig.bodies[disk];
            rig.bodies[disk].center = initial.center + axis * (stop - 0.001);
            rig.joints[joint].refresh_coordinates(&rig.bodies);
            let rest = crate::flight::Deflection {
                translation: axis * -0.004,
                rotation: Vec3::ZERO,
            };
            let center = rig.bodies[disk].center;
            gear.bend(&mut rig, 0, rest);
            assert_eq!(rig.bodies[disk].center, center);
            assert_eq!(rig.bodies[disk].velocity, initial.velocity);
            assert_eq!(rig.bodies[disk].spin, initial.spin);
            assert!((rig.reading(wheel.drive).travel - sign * stop).abs() < 1e-13);
            assert_eq!(rig.joints[joint].travel, rig.reading(wheel.drive).travel);
            rig.bodies[disk] = initial;
            rig.joints[joint].refresh_coordinates(&rig.bodies);
            gear.bend(&mut rig, 0, rest);
            assert_eq!(
                rig.joints[joint].sockets[0].local,
                RunningGear::hub(0) + rest.translation
            );
            assert!((rig.reading(wheel.drive).travel - sign * 0.004).abs() < 1e-13);
        }
    }

    struct Run {
        end: Rigid,
        work: f64,
        slip: f64,
    }

    fn run(height: f64, friction: f64, drive: Drive, dt: f64, duration: f64) -> Run {
        let mut w = Mechanism::default();
        let gear = RunningGear::install(&mut w, Vec3::X * -1.4, 1., G);
        let pairs = [-1., 1.].map(|s| {
            let slab = w.insert(Rigid::fixed(Vec3::new(
                s * 5.,
                -0.5 + if s > 0. { height } else { 0. },
                0.,
            )));
            let surface = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(5., 0.5, 4.));
            gear.wheels.map(|wheel| {
                w.collide(
                    [slab, wheel.disk],
                    [surface, RunningGear::tread()],
                    friction,
                )
            })
        });
        for wheel in gear.wheels {
            w.command(wheel.drive, drive);
        }
        let initial = energy(&w);
        let (mut loss, mut error, mut depth, mut slip) = (0f64, 0f64, 0f64, 0f64);
        for _ in 0..(duration / dt).round() as usize {
            let before = *w.body(gear.frame);
            w.step(dt, Vec3::Y * -G).unwrap();
            let after = w.body(gear.frame);
            let mut dp =
                after.momentum() - before.momentum() + Vec3::Y * (RunningGear::KG * G * dt);
            let mut dl = after.angular_momentum() - before.angular_momentum();
            for wheel in gear.wheels {
                let r = w.reaction(wheel.drive);
                dp = dp + r.support.push + r.impact.push;
                dl = dl - r.support.angular[0] - r.impact.angular[0];
            }
            assert!(dp.len() < 1e-8 && dl.len() < 1e-8);
            for pair in pairs.into_iter().flatten() {
                let state = w.contact(pair);
                loss += state.loss;
                depth = depth.max(state.penetration);
                if state.impulse.y > 0. {
                    slip = slip.max(state.slip);
                }
            }
            for wheel in gear.wheels {
                error = error.max(w.reading(wheel.drive).error);
            }
        }
        let mut work = 0.;
        for wheel in gear.wheels {
            let r = w.reading(wheel.drive);
            loss += r.damping_loss + r.stop_loss;
            work += r.motor_work + r.steering_work;
            if let Drive::Effort(torque) = drive {
                assert!((r.rotation * torque - r.motor_work).abs() < 0.005);
            }
            if height == 0. && matches!(drive, Drive::Off) {
                let disk = w.body(wheel.disk);
                let rolling = disk.velocity.x + RunningGear::RADIUS * disk.spin.z;
                assert!(rolling.abs() < 0.0001 && (r.rotation + 4. * duration).abs() < 0.001);
            }
        }
        let end = w.body(gear.frame);
        let residual = energy(&w) - initial + loss - work;
        eprintln!(
            "h={height} mu={friction} [{drive:?}, {dt:.5}] x={:.6} y={:.6} vx={:.6} work={work:.5}J loss={loss:.5}J residual={residual:.8}J err/hole={:.5}/{:.5}mm slip={slip:.5}",
            end.center.x,
            end.center.y,
            end.velocity.x,
            error * 1000.,
            depth * 1000.
        );
        assert!(depth < 0.0002 && error < 0.0002);
        assert!(residual.abs() < 0.001 * (61. + work.abs()));
        Run {
            end: *end,
            work,
            slip,
        }
    }

    #[test]
    fn wheels_cross_a_seam_and_steps() {
        let coast = run(0., 0.95, Drive::Off, DT, 5.);
        assert!(coast.work.abs() < 1e-10);
        assert!((coast.end.center.x - 3.6).abs() < 0.0002);
        assert!(coast.slip < 0.0001);
        let roll = |h, dt| {
            let r = run(h, 0.95, Drive::Rate(-4.), dt, 3.5);
            assert!((r.end.center.y - RunningGear::RIDE_HEIGHT - h).abs() < 0.0002);
            assert!((r.end.velocity.x - 1.).abs() < 0.001 && r.end.center.x > 2.);
            assert!(r.work > 108. * G * h);
            r
        };
        roll(0.01, DT);
        let step = roll(0.05, DT);
        let refined = roll(0.05, DT / 16.);
        assert!((step.end.center.x - refined.end.center.x).abs() < 0.001);
        assert!((step.work - refined.work).abs() < 0.01 * refined.work);
        // The same 1 m/s approach has too little energy to bring the
        // rear wheels up after losing the first impact and damper work.
        let stalled = run(0.05, 0.95, Drive::Off, DT, 3.5);
        assert!(stalled.end.center.x < RunningGear::HALF_BASE && stalled.end.velocity.x < 0.);
        let low = run(0., 0.05, Drive::Effort(-9.), DT, 0.5);
        let high = run(0., 0.95, Drive::Effort(-9.), DT, 0.5);
        assert!(low.slip > 3. && high.slip < 0.02);
        assert!(high.end.velocity.x > low.end.velocity.x + 0.3);
        assert!((low.end.velocity.x - 1. - 0.05 * G * 0.5).abs() < 0.001);
    }

    #[test]
    fn steering_tracks_a_curve_and_brakes() {
        let mut w = Mechanism::default();
        let gear = RunningGear::install(&mut w, Vec3::ZERO, 2., G);
        let slab = w.insert(Rigid::fixed(Vec3::Y * (-0.5)));
        let surface = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(20., 0.5, 20.));
        let ids = gear
            .wheels
            .map(|wheel| w.collide([slab, wheel.disk], [surface, RunningGear::tread()], 0.95));
        let initial = energy(&w);
        let mut loss = 0.;
        gear.command(&mut w, 0.24, Drive::Rate(-8.));
        for _ in 0..180 {
            w.step(DT, Vec3::Y * -G).unwrap();
            for pair in ids {
                loss += w.contact(pair).loss;
            }
        }
        let body = w.body(gear.frame);
        let mut spent = 0.;
        let mut tilt = 0f64;
        let mut steering_work = 0.;
        for wheel in gear.wheels {
            let state = w.reading(wheel.drive);
            loss += state.damping_loss + state.stop_loss;
            spent += state.motor_work;
            steering_work += state.steering_work;
            tilt = tilt.max(state.misalignment);
        }
        let residual = energy(&w) - initial + loss - spent - steering_work;
        eprintln!(
            "yaw={:.6}rad/s motor={spent:.5} steer={steering_work:.5}J residual={residual:.6}J misalignment={tilt:.7}rad",
            body.spin.y
        );
        assert!((body.spin.y - 2. * 0.24).abs() < 0.001);
        assert!(tilt < 0.0001);
        assert!(steering_work > 0. && residual.abs() < 0.001 * 244.);
        let [inside, outside, ..] = gear.wheels.map(|wheel| w.reading(wheel.drive));
        assert!(inside.steering > outside.steering && outside.steering > 0.2);
        assert!(inside.rotation.abs() < outside.rotation.abs());
        gear.command(&mut w, 0., Drive::Rate(0.));
        for _ in 0..120 {
            w.step(DT, Vec3::Y * -G).unwrap();
        }
        let stopped = w.body(gear.frame);
        eprintln!("postbrake speed {:.6}m/s", stopped.velocity.len());
        assert!(stopped.velocity.len() < 0.001 && stopped.spin.len() < 0.001);
    }
}
