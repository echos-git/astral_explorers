//! A lightweight robotic attachment. The parent and driven body already
//! carry their full masses. Recover strains in the intervening bracket
//! from the accepted reaction, without applying it to either body twice.
use super::{
    Compliance, Deflection, Limits, Loads, PULSE_TIME, Section, Set, Vec3, fitting_ratio_squared,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MountState {
    #[default]
    Sound,
    Bent,
    Disabled,
    Detached,
}

#[derive(Clone)]
pub(crate) struct Bracket {
    root: Vec3,
    arm: Vec3,
    normal: Vec3,
    fitting: Compliance,
    beam: Compliance,
    inv_force: f64,
    inv_moment: f64,
    wall_scale: f64,
    limits: Limits,
    memory: Set,
    tail: Loads,
    damage: f64,
    pub state: MountState,
    pub peak: f64,
}

impl Bracket {
    pub fn new(root: Vec3, hub: Vec3, normal: Vec3, radius: f64) -> Self {
        let arm = hub - root;
        let inv_force = (600_000. * radius).recip();
        Self {
            root,
            arm,
            normal,
            fitting: Compliance::socket(normal, radius),
            beam: Compliance::beam(arm, Section::shell(radius)),
            inv_force,
            inv_moment: inv_force / radius,
            wall_scale: (1.45e6 * radius).powi(-2),
            limits: Limits {
                lever: radius,
                jam: 0.002,
                fracture: 0.020,
            },
            memory: Set::default(),
            tail: Loads::default(),
            damage: 0.,
            state: MountState::Sound,
            peak: 0.,
        }
    }

    pub fn set(&self) -> Deflection {
        self.memory.rest()
    }

    /// Both inputs are time integrals about the parent center in its
    /// local axes. Give an instantaneous strike the same finite duration
    /// as an impact on a rocket wall. All permanent set lives at the hub.
    pub fn respond(&mut self, steady: Loads, impact: Loads, dt: f64) {
        if self.state == MountState::Detached || dt <= 0. {
            return;
        }
        self.tail.force = self.tail.force + impact.force;
        self.tail.torque = self.tail.torque + impact.torque;
        let f = -(-dt / PULSE_TIME).exp_m1();
        let force = (steady.force + self.tail.force * f) * dt.recip();
        let torque = (steady.torque + self.tail.torque * f) * dt.recip();
        self.tail.force = self.tail.force * (1. - f);
        self.tail.torque = self.tail.torque * (1. - f);
        let support = Loads {
            force,
            torque: torque - self.root.cross(force),
        };
        let tip = Loads {
            force,
            torque: support.torque - self.arm.cross(force),
        };
        let root = fitting_ratio_squared(self.normal, self.inv_force, self.inv_moment, support);
        let bending = support
            .torque
            .dot(support.torque)
            .max(tip.torque.dot(tip.torque));
        let shell = (force.dot(force) + 2. * bending / self.limits.lever.powi(2)) * self.wall_scale;
        let usage = root.max(shell).sqrt();
        self.peak = self.peak.max(usage);
        if usage <= 1. {
            return;
        }
        let seam = self.fitting.displacement(support).shifted(self.arm);
        let wall = self.beam.displacement(tip);
        let excess = (usage - 1.).powi(2) * dt / 0.35;
        let fraction = ((1. - self.damage) / excess).min(1.);
        self.damage += excess * fraction;
        self.memory.advance(
            tip,
            seam,
            wall,
            [root.sqrt(), shell.sqrt()],
            dt * fraction,
            None,
        );
        let rest = self.memory.rest();
        self.state = if self.damage >= 1. - 1e-12
            || self
                .limits
                .reached(rest + seam + wall, self.limits.fracture)
        {
            MountState::Detached
        } else if self.state == MountState::Disabled || self.limits.reached(rest, self.limits.jam) {
            MountState::Disabled
        } else {
            MountState::Bent
        };
    }
}
