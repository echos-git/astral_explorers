//! A nearly coaxial, isolated pair can exchange compression over real
//! time. The contact disk and both frame responses are recomputed from
//! the last accepted state. Other impacts keep the general patch solver.
use super::*;
use crate::craft::structure::{Pad, Port};

/// The frame sees the same mean force as the trajectory and attitude.
/// These forces consume neither fuel nor a second residual pulse.
pub(in crate::flight) struct ContactLoad {
    port: Port,
    arm: Vec3,
    force: Vec3,
    newtons: f64,
}

impl ContactLoad {
    pub(in crate::flight) fn apply(&self, attitude: &mut Attitude, burn: &mut Burn<'_>) -> Vec3 {
        let load = self.port.load(self.newtons);
        let part = &mut attitude.parts[self.port.slot];
        part.force = part.force + load.force;
        part.torque = part.torque + load.torque;
        let total = burn.direction * burn.force + self.force;
        burn.force = total.len();
        if burn.force > 0. {
            burn.direction = total * burn.force.recip();
        }
        self.arm.cross(self.force)
    }
}

// Two axial pads share one relative spring. Set the strength by reduced
// mass so similar approaches have comparable duration and indentation.
const OMEGA: f64 = 80.;
pub(super) const STEP: f64 = CONTROL_DT / 64.;
// The fastest local damping time is 0.25 ms. Large stacks can carry
// axial waves for much longer than a nominal collision duration.
const MAX_LOCAL_RATE: f64 = 4000.;

#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Compression {
    pub(super) features: [u32; 2],
    normal: Vec3,
    topology: u64,
    stiffness: f64,
    damper: f64,
    slip_limit: f64,
    // Energy still compressed between the two skins. On a handoff
    // that removes this spring it must leave with the contact.
    pub(super) stored: f64,
}

struct Face {
    gap: f64,
    normal: Vec3,
    arms: [Vec3; 2],
    ports: [Port; 2],
    drift: f64,
}

impl Compression {
    fn face(&self, world: &Flight) -> Option<Face> {
        if world.debris.len() != 1 || world.topology != self.topology {
            return None;
        }
        let views = [world.collider(0), world.collider(1)];
        let [a, b] = &views;
        let (left, x) = a.contact_piece(self.features[0])?;
        let (right, y) = b.contact_piece(self.features[1])?;
        let disk = encounter::cap_disk(
            left,
            right,
            Touch {
                time: 0.,
                normal: self.normal,
                arm_a: Vec3::ZERO,
                arm_b: Vec3::ZERO,
                penetration: 0.,
            },
        )?;
        let n = disk.normal;
        let arms = [disk.arm, disk.arm - (b.pos - a.pos)];
        if disk.radius < 0.05 || disk.gap < -0.015 || n.dot(self.normal) < 0.99999 {
            return None;
        }
        let ports = std::array::from_fn(|i| {
            let view = &views[i];
            let slot = [x, y][i];
            Port {
                slot,
                arm: view.props.center + view.basis.local(arms[i]) - view.hull.member(slot).1,
                axis: view.basis.local(if i == 0 { n * -1. } else { n }),
            }
        });
        let relative = b.vel - a.vel + b.spin.cross(arms[1]) - a.spin.cross(arms[0]);
        let drift = relative.dot(n);
        if (relative - n * drift).len() > self.slip_limit {
            return None;
        }
        // Every other shape must be safely behind this common plane at
        // both ends of the substep. The moving frame may include a jet
        // ring or unpowered engines. Never silently omit a second support.
        for (i, body) in views.iter().enumerate() {
            if body.rest || body.gear.moving() || body.spin.len() > 0.02 {
                return None;
            }
            let axis = if i == 0 { n } else { n * -1. };
            for (index, solid) in body.hull.solids().iter().enumerate() {
                if index == (self.features[i] >> 8) as usize
                    || (solid.leg() && body.gear == Gear::Missing)
                {
                    continue;
                }
                let piece = placed(
                    body.hull.member_piece(solid, body.gear),
                    body.hull.pose(solid.slot),
                    body.props.center,
                    body.basis,
                );
                if (arms[i] - piece.support(axis)).dot(axis) < 0.025 {
                    return None;
                }
            }
        }
        Some(Face {
            gap: disk.gap,
            normal: n,
            arms,
            ports,
            drift,
        })
    }

    fn eligible(&self, world: &Flight) -> bool {
        world.status == Status::Flying
            && world.debris.len() == 1
            && world.main_thrust() == 0.
            && !world.autopilot
            && !world.ground.transmitting
            && world.debris[0].body == world.body
            && world.collider(1).thrust == 0.
            && world.arc().local.r.len() > world.body.radius() + ATMOSPHERE + 1000.
            && world.topology == self.topology
    }
}

impl Workspace {
    pub(super) fn start_compression(&mut self, world: &mut Flight) -> bool {
        if self.contacts.len() != 4 {
            return false;
        }
        let c = &self.contacts[0];
        let closing = -c.before.dot(c.hit.normal);
        if self.interrupted.is_some()
            || c.ids != [0, 1]
            || world.debris.len() != 1
            || !(0.25..=HARDWARE.cushion).contains(&closing)
            || self
                .contacts
                .iter()
                .any(|p| p.ids != c.ids || p.features != c.features)
        {
            return false;
        }
        let [a, b] = c.ids.map(|id| world.collider(id));
        let reduced = (a.props.mass.recip() + b.props.mass.recip()).recip();
        let mut pulse = Compression {
            features: c.features,
            normal: c.hit.normal,
            topology: world.topology,
            stiffness: reduced * OMEGA * OMEGA,
            damper: 8. * reduced * OMEGA,
            slip_limit: 0.02,
            stored: 0.,
        };
        if !pulse.eligible(world)
            || world.reaction.busy()
            || world.attitude.axes != Vec3::ZERO
            || world.hold != Hold::Inertial
        {
            return false;
        }
        let Some(face) = pulse.face(world) else {
            return false;
        };
        if face.gap.abs() > 1e-6 || face.drift >= -0.25 {
            return false;
        }
        // The whole-vehicle damping scale can reverse the light
        // surface twice before its first elastic wave reaches a tank.
        // Bound the initial rate by the two local point masses, using
        // each member's actual rotation arm and current fill.
        let [left, right] = face.ports;
        let row = world.physical_row();
        let a_inv =
            world
                .structure
                .surface_inverse_mass(row, world.stages[row].loads[left.slot], left);
        let Some(b_inv) = world.debris[0].surface_inverse_mass(right) else {
            return false;
        };
        pulse.damper = pulse.damper.min(MAX_LOCAL_RATE / (a_inv + b_inv));
        // Once loaded, allow the slight spin from a displaced centre
        // of pressure. Bound lateral speed by 5% of the initial approach
        // while still testing actual disk overlap and tilt at every step.
        pulse.slip_limit = pulse.slip_limit.max(0.05 * closing);
        let event = Collision {
            time: world.time,
            bodies: c.ids,
            parts: [a.hull.member(c.slots[0]).0, b.hull.member(c.slots[1]).0],
            position: a.pos + face.arms[0],
            closing_speed: closing,
            impulse: Vec3::ZERO,
            dissipated: 0.,
        };
        // Verify at first touch that both assemblies support the linear
        // tangent and have no conflicting wall or pending load.
        if pulse.plan(world, &face, STEP).is_none() {
            return false;
        }
        // A first-touch stop must invalidate both orbital previews even
        // though the velocity change belongs to the following interval.
        world.displace(Vec3::ZERO);
        world.debris[0].displace(Vec3::ZERO);
        world.last_collision = Some(event);
        world.collision_count += 1;
        world.compression = Some(pulse);
        world.manifold.clear();
        self.index.invalidate();
        self.loaded.clear();
        true
    }
}

struct Plan {
    loads: [ContactLoad; 2],
    end: f64,
    loss: f64,
}

impl Compression {
    fn plan(&self, world: &Flight, face: &Face, h: f64) -> Option<Plan> {
        let row = world.physical_row();
        let left =
            world
                .structure
                .surface_response(row, &world.stages[row].loads, face.ports[0], h)?;
        let right = world.debris[0].surface_response(face.ports[1], h)?;
        let pad = Pad {
            gap: face.gap,
            drift: face.drift * h,
            stiffness: self.stiffness,
            damping_rate: self.damper / h,
            rise: 0.0005,
        };
        let [pressure] = left.couple(right, [pad])?;
        let force = face.normal * pressure.force;
        Some(Plan {
            loads: std::array::from_fn(|i| ContactLoad {
                port: face.ports[i],
                arm: face.arms[i],
                force: if i == 0 { force * -1. } else { force },
                newtons: pressure.force,
            }),
            end: pressure.end,
            loss: pressure.loss,
        })
    }
}

impl Workspace {
    /// Accept one finite interval or discard the trial in full. The
    /// command clock and any pending release always get the next turn.
    pub(super) fn compress(&mut self, world: &mut Flight, pulse: Compression, target: f64) -> bool {
        if !pulse.eligible(world) {
            return false;
        }
        let Some(face) = pulse.face(world) else {
            return false;
        };
        // Resolve the force rise on the surface masses first. After
        // two and twelve local damping times the bonded members dominate.
        // The final interval still fits one 960 Hz material step. Every
        // trial below checks the actual deformed gap before committing.
        let age = world.time - world.last_collision.expect("coupled impact").time;
        let step = if age < 2. / MAX_LOCAL_RATE {
            CONTROL_DT / 384.
        } else if age < 12. / MAX_LOCAL_RATE {
            CONTROL_DT / 56.
        } else {
            CONTROL_DT / 20.
        };
        // Absorb round-off at a command boundary without adding a
        // vanishing step or exceeding the structural integration limit.
        let slop = (128. * f64::EPSILON * target.abs().max(1.)).min(step * 0.01);
        let mut end = if target - world.time <= step + slop {
            target
        } else {
            world.time + step
        };
        for _ in 0..8 {
            let h = end - world.time;
            if h <= 0. {
                return false;
            }
            let Some(plan) = pulse.plan(world, &face, h) else {
                return false;
            };
            let mut trial = self.snapshot(world);
            trial.advance_loaded(end, None, Some(&plan.loads[0]));
            if trial.time != end || trial.topology != world.topology || trial.debris.len() != 1 {
                self.trial = Some(trial);
                return false;
            }
            trial.debris[0].step_loaded(end, &trial.terrain, Some(&plan.loads[1]));
            let accepted = trial.debris[0].time == end
                && trial.body == world.body
                && trial.debris[0].body == world.body
                && trial.status == world.status;
            let Some(after) = pulse.face(&trial).filter(|_| accepted) else {
                self.trial = Some(trial);
                return false;
            };
            if (after.gap - plan.end).abs() > 2e-7 {
                self.trial = Some(trial);
                self.stats.refinements += 1;
                end = world.time + 0.5 * h;
                continue;
            };
            let hit = trial.last_collision.as_mut().unwrap();
            hit.impulse = hit.impulse + plan.loads[1].force * h;
            let internal = |old: Stress, new: Stress| {
                new.damping_loss + (new.plastic_energy - old.plastic_energy).max(0.)
            };
            hit.dissipated += plan.loss
                + internal(world.stress, trial.stress)
                + internal(
                    world.debris[0].stress().unwrap(),
                    trial.debris[0].stress().unwrap(),
                );
            if after.gap < 0. || (after.gap < 1e-6 && after.drift < 0.) {
                trial.compression = Some(Compression {
                    stored: 0.5 * pulse.stiffness * after.gap.min(0.).powi(2),
                    ..pulse
                });
            }
            std::mem::swap(world, trial.as_mut());
            self.trial = Some(trial);
            self.stats.coupled_steps += 1;
            self.stats.coupled_peak_force =
                self.stats.coupled_peak_force.max(plan.loads[1].newtons);
            self.stats.coupled_peak_ratio = self
                .stats
                .coupled_peak_ratio
                .max(world.stress.utilization)
                .max(world.debris[0].stress().unwrap().utilization);
            world.commit_piece_cuts();
            return true;
        }
        false
    }
}
