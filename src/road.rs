//! A local proving ground on Vale. Obstacles, the loose test weight and
//! every rolling assembly use the same contact solver with explicit pairs.
//! The renderer builds its course from the exact shapes installed here.
use super::{
    VALE_G, Vec3,
    mechanism::{BodyId, ContactId, Drive, Mechanism, Rigid, RunningGear, Unresolved},
};
pub use crate::craft::structure::MountState;
use crate::{airframe::Loads, craft::structure::Bracket, encounter::Piece};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Concrete,
    Lip,
    Step,
    Slick,
    Ramp,
    Fence,
}

#[derive(Clone, Copy, Debug)]
pub struct Slab {
    pub center: Vec3,
    pub size: Vec3,
    pub tilt: f64,
    pub finish: Finish,
}

impl Slab {
    const fn new(finish: Finish, center: [f64; 3], size: [f64; 3], tilt: f64) -> Self {
        Self {
            finish,
            center: Vec3::new(center[0], center[1], center[2]),
            size: Vec3::new(size[0], size[1], size[2]),
            tilt,
        }
    }
    fn grip(self) -> f64 {
        match self.finish {
            Finish::Slick => 0.10,
            Finish::Fence => 0.5,
            _ => 0.95,
        }
    }
}

pub const COURSE: &[Slab] = &[
    Slab::new(Finish::Concrete, [15., -0.5, 0.], [80., 1., 32.], 0.),
    Slab::new(Finish::Lip, [5.5, 0.005, 0.], [3., 0.01, 4.5], 0.),
    Slab::new(Finish::Step, [11., 0.025, 0.], [4., 0.05, 4.5], 0.),
    Slab::new(Finish::Slick, [16., 0.002, -7.], [24., 0.004, 5.], 0.),
    Slab::new(Finish::Ramp, [9., -0.05, 7.], [5., 0.84, 4.5], 0.16),
    Slab::new(Finish::Fence, [15., 0.65, 16.], [80., 1.3, 0.30], 0.),
    Slab::new(Finish::Fence, [15., 0.65, -16.], [80., 1.3, 0.30], 0.),
    Slab::new(Finish::Fence, [-25., 0.65, 0.], [0.30, 1.3, 32.], 0.),
    Slab::new(Finish::Fence, [55., 0.65, 0.], [0.30, 1.3, 32.], 0.),
];

pub const BALL: f64 = 0.31;
pub const BALL_KG: f64 = 14.;
pub const TICK: f64 = 1. / 60.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pedal {
    #[default]
    Coast,
    Forward,
    Reverse,
    Brake,
    Crawl,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub pedal: Pedal,
    /// Positive turns left.
    pub steering: i8,
}

#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub center: Vec3,
    pub ahead: Vec3,
    pub up: Vec3,
}
impl Pose {
    fn new(body: &Rigid) -> Self {
        Self {
            center: body.center(),
            ahead: body.direction(Vec3::X),
            up: body.direction(Vec3::Y),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Tire {
    pub mount: MountState,
    pub peak: f64,
    pub pose: Pose,
    pub stroke: f64,
    pub support: f64,
    pub slip: f64,
    pub effort: f64,
    pub spin: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Telemetry {
    pub frame: Pose,
    pub wheels: [Tire; 4],
    pub ball: Pose,
    pub speed: f64,
    pub distance: f64,
    pub time: f64,
    pub motor_work: f64,
    pub power: f64,
}

pub struct Road {
    rig: Mechanism,
    rover: RunningGear,
    mounts: [Bracket; 4],
    ball: BodyId,
    pairs: Vec<[ContactId; 4]>,
    time: f64,
    distance: f64,
    work: f64,
    power: f64,
    dt: f64,
}

impl Default for Road {
    fn default() -> Self {
        Self::new(0.)
    }
}

impl Road {
    /// Lane offset in metres. The start line spans every test surface.
    pub fn new(lane: f64) -> Self {
        assert!(lane.abs() <= 13.);
        let mut rig = Mechanism::default();
        let rover = RunningGear::install(&mut rig, Vec3::Z * lane, 0., VALE_G);
        let mounts = std::array::from_fn(|i| {
            let hub = RunningGear::hub(i);
            let axis = Vec3::Z * hub.z.signum();
            let root = Vec3::X * hub.x + axis * (RunningGear::DECK.z * 0.5);
            Bracket::new(root, hub, axis, 0.044)
        });
        let mut pairs = Vec::with_capacity(COURSE.len() + 1);
        let ball = rig.insert(Rigid::sphere(Vec3::new(17., BALL, 0.50), BALL, BALL_KG));
        let ball_shape = Piece::sphere(Vec3::ZERO, BALL);
        let shell = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, RunningGear::DECK * 0.5);
        let tread = RunningGear::tread();
        for &slab in COURSE {
            let base = rig.insert(Rigid::fixed(slab.center).rotated(Vec3::Z * slab.tilt));
            let shape = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, slab.size * 0.5);
            let mu = slab.grip();
            rig.collide([base, ball], [shape, ball_shape], mu);
            rig.collide([base, rover.frame], [shape, shell], mu);
            pairs.push(
                rover
                    .wheels
                    .map(|w| rig.collide([base, w.disk], [shape, tread], mu)),
            );
        }
        rig.collide([ball, rover.frame], [ball_shape, shell], 0.5);
        pairs.push(
            rover
                .wheels
                .map(|w| rig.collide([ball, w.disk], [ball_shape, tread], 0.5)),
        );
        Self {
            rig,
            rover,
            mounts,
            ball,
            pairs,
            time: 0.,
            distance: 0.,
            work: 0.,
            power: 0.,
            dt: 0.,
        }
    }

    pub fn tick(&mut self, input: Input) -> Result<(), Unresolved> {
        let body = self.rig.body(self.rover.frame);
        let before = body.center();
        let speed = body.velocity().dot(body.direction(Vec3::X));
        // Keep lateral acceleration manageable as speed rises. Coasting
        // unpowers the drives. Braking explicitly requests zero shaft rate.
        let curvature = 0.43 * f64::from(input.steering.clamp(-1, 1)) / (1. + speed * speed / 12.);
        let command = match input.pedal {
            Pedal::Coast => Drive::Off,
            Pedal::Brake => Drive::Rate(0.),
            Pedal::Crawl => Drive::Rate(-1. / RunningGear::RADIUS),
            Pedal::Forward | Pedal::Reverse => Drive::Off,
        };
        self.rover.command(&mut self.rig, curvature, command);
        if matches!(input.pedal, Pedal::Forward | Pedal::Reverse) {
            // Torque falls to zero at the unloaded shaft speed. Read each
            // actual wheel, so an airborne or sliding tire cannot run away.
            let sign = if input.pedal == Pedal::Forward {
                -1.
            } else {
                1.
            };
            let frame_spin = self.rig.body(self.rover.frame).spin();
            for wheel in self.rover.wheels {
                let disk = self.rig.body(wheel.disk);
                let omega = (disk.spin() - frame_spin).dot(disk.direction(Vec3::Z));
                let torque = sign * 32. * ((32. - omega * sign) / 8.).clamp(0., 1.);
                self.rig.command(wheel.drive, Drive::Effort(torque));
            }
        }
        for (mount, wheel) in self.mounts.iter().zip(self.rover.wheels) {
            if matches!(mount.state, MountState::Disabled | MountState::Detached) {
                self.rig.command(wheel.drive, Drive::Off);
            }
        }
        let result = self.rig.step(TICK, Vec3::Y * (-VALE_G));
        self.dt = result.map_or_else(|e| e.elapsed, |_| TICK);
        self.time += self.dt;
        self.react();
        self.distance += (self.rig.body(self.rover.frame).center() - before).len();
        let work = self
            .rover
            .wheels
            .iter()
            .map(|w| {
                let r = self.rig.reading(w.drive);
                r.motor_work + r.steering_work
            })
            .sum::<f64>();
        self.power = if self.dt > 0. {
            (work - self.work) / self.dt
        } else {
            0.
        };
        self.work = work;
        result
    }

    fn react(&mut self) {
        let frame = self.rig.body(self.rover.frame);
        let x = frame.direction(Vec3::X);
        let y = frame.direction(Vec3::Y);
        let z = x.cross(y);
        let local = |a: Vec3| Vec3::new(x.dot(a), y.dot(a), z.dot(a));
        let on_frame = |r: super::mechanism::Transmitted| Loads {
            force: local(r.push) * -1.,
            torque: local(r.angular[0]),
        };
        let mut released = false;
        for (i, wheel) in self.rover.wheels.iter().enumerate() {
            let mount = &mut self.mounts[i];
            if mount.state == MountState::Detached {
                continue;
            }
            let old = mount.set();
            let r = self.rig.reaction(wheel.drive);
            mount.respond(on_frame(r.support), on_frame(r.impact), self.dt);
            if mount.state == MountState::Detached {
                self.rig.release(wheel.drive);
                released = true;
                // Now free to tumble. Use the real disk width for
                // side contacts and let the rover roll over the wheel.
                let disk = Piece::tapered(
                    Vec3::ZERO,
                    Vec3::Z,
                    RunningGear::WIDTH,
                    RunningGear::RADIUS,
                    RunningGear::RADIUS,
                );
                for pairs in &self.pairs {
                    self.rig.reshape(pairs[i], wheel.disk, disk);
                }
                let shell = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, RunningGear::DECK * 0.5);
                self.rig
                    .collide([self.rover.frame, wheel.disk], [shell, disk], 0.75);
                for (j, peer) in self.rover.wheels.iter().enumerate() {
                    if j != i && self.mounts[j].state != MountState::Detached {
                        self.rig
                            .collide([peer.disk, wheel.disk], [disk, disk], 0.75);
                    }
                }
            } else if old != mount.set() {
                self.rover.bend(&mut self.rig, i, mount.set());
            }
        }
        if released {
            self.rig.refit();
        }
    }

    pub fn view(&self) -> Telemetry {
        let frame = self.rig.body(self.rover.frame);
        let wheels = std::array::from_fn(|i| {
            let w = self.rover.wheels[i];
            let disk = self.rig.body(w.disk);
            let mut impulse = 0.;
            let mut slip = 0_f64;
            for ids in &self.pairs {
                let c = self.rig.contact(ids[i]);
                if c.impulse.y > 0. {
                    impulse += c.impulse.y;
                    slip = slip.max(c.slip);
                }
            }
            let drive = self.rig.reading(w.drive);
            Tire {
                mount: self.mounts[i].state,
                peak: self.mounts[i].peak,
                pose: Pose::new(disk),
                stroke: if self.mounts[i].state == MountState::Detached {
                    0.
                } else {
                    drive.travel
                },
                effort: drive.effort,
                spin: disk.spin().dot(disk.direction(Vec3::Z)),
                support: if self.dt > 0. { impulse / self.dt } else { 0. },
                slip,
            }
        });
        Telemetry {
            frame: Pose::new(frame),
            wheels,
            ball: Pose::new(self.rig.body(self.ball)),
            speed: frame.velocity().dot(frame.direction(Vec3::X)),
            distance: self.distance,
            time: self.time,
            motor_work: self.work,
            power: self.power,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drive_the_course() {
        for (lane, pedal, ticks) in [
            (0., Pedal::Crawl, 1200),
            (0., Pedal::Forward, 540),
            (7., Pedal::Forward, 420),
            (-7., Pedal::Forward, 420),
        ] {
            let mut run = Road::new(lane);
            let mut high = 0f64;
            let mut slip = 0f64;
            let mut unloaded = 0;
            for i in 0..ticks {
                run.tick(Input { pedal, steering: 0 })
                    .unwrap_or_else(|e| panic!("lane={lane} tick={i} {e:?}"));
                let v = run.view();
                high = high.max(v.frame.center.y);
                for wheel in v.wheels {
                    slip = slip.max(wheel.slip);
                }
                if v.wheels.iter().all(|wheel| wheel.support == 0.) {
                    unloaded += 1;
                }
            }
            let view = run.view();
            eprintln!("mounts {:?}", view.wheels.map(|w| (w.mount, w.peak)));
            assert!(view.frame.up.y > 0.98 && view.motor_work.is_finite());
            if pedal == Pedal::Crawl || lane != 0. {
                assert!(view.wheels.iter().all(|w| w.mount == MountState::Sound));
            }
            if pedal == Pedal::Crawl {
                assert!(view.frame.center.x > 19. && view.ball.center.x > 20.);
                assert!((view.speed - 1.).abs() < 0.005 && high > 0.57);
            } else if lane > 0. {
                assert!(high > 1.2 && unloaded > 15 && slip < 0.2);
            } else if lane < 0. {
                assert!(high < 0.55 && unloaded == 0 && slip > 1.);
            } else {
                // A simultaneous fence collision can leave a vanishing
                // fraction of a substep for the suspension constraints.
                assert!((53.5..54.4).contains(&view.frame.center.x));
                // The broken front end can rebound slightly while the
                // rear motors still run. It must stay inside the fence.
                assert!(view.speed.abs() < 0.5 && high < 1.5);
                let hits = view.wheels.map(|w| w.mount);
                assert!(hits.contains(&MountState::Detached));
                assert!(hits.contains(&MountState::Disabled));
                for t in view.wheels {
                    assert!(t.pose.center.y > 0.06 && t.pose.center.x < 54.86);
                    if t.mount == MountState::Detached || t.mount == MountState::Disabled {
                        assert_eq!(t.effort, 0.);
                    }
                }
            }
            eprintln!(
                "{lane} {pedal:?} pos {:?}, v {:.5} slip {slip:.4}, ypeak {high:.3} air {unloaded} ball {:?}",
                view.frame.center, view.speed, view.ball.center
            );
        }
    }
}
