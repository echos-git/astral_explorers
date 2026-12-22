//! Physical wheels on independent suspension. The rounded tread
//! uses a single spherical witness. On a level axle its rolling radius
//! is exact, while lateral edges and strongly banked wheels are approximate.
use super::{BodyId, JointId, JointKind, Mechanism, Rigid, Vec3};
use crate::encounter::Piece;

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

    pub fn tread() -> Piece {
        Piece::sphere(Vec3::ZERO, Self::RADIUS)
    }

    /// Launch rolling in +X with four motors off. The origin of the
    /// installation is the ground point below the center of the chassis.
    pub fn install(world: &mut Mechanism, origin: Vec3, speed: f64, g: f64) -> Self {
        let v = Vec3::X * speed;
        let center = origin + Vec3::Y * Self::RIDE_HEIGHT;
        let frame = world.insert(Rigid::block(center, Self::DECK, Self::KG).moving(v, Vec3::ZERO));
        let wheels = std::array::from_fn(|i| {
            let side = if i % 2 == 0 { -1. } else { 1. };
            let end = if i < 2 { 1. } else { -1. };
            let hub =
                origin + Vec3::new(end * Self::HALF_BASE, Self::RADIUS, side * Self::HALF_TRACK);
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
            world.limit(drive, -0.10, 0.10);
            Wheel { disk, drive }
        });
        Self { frame, wheels }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Drive;
    use super::*;
    const G: f64 = 9.81;
    const DT: f64 = 1. / 60.;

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
        let energy = |w: &Mechanism| {
            w.energy()
                + w.bodies
                    .iter()
                    .map(|b| b.mass.map_or(0., |m| m.kg * G * b.center.y))
                    .sum::<f64>()
        };
        let initial = energy(&w);
        let (mut loss, mut error, mut depth, mut slip) = (0f64, 0f64, 0f64, 0f64);
        for _ in 0..(duration / dt).round() as usize {
            w.step(dt, Vec3::Y * -G).unwrap();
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
            work += r.motor_work;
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
        assert_eq!(coast.work, 0.);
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
}
