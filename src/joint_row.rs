//! Velocity constraints for articulations. Store the Jacobian and its
//! inverse-inertia response in one local frame for the entire solve.
use super::{Motion, Vec3};

#[derive(Clone, Copy)]
pub(super) struct Axis {
    pub linear: Vec3,
    pub angular: [Vec3; 2],
}

impl Axis {
    // Both impulses act on the same line through the moving anchor.
    // This includes the rotation of a sliding guide about its own base.
    pub fn line(n: Vec3, arms: [Vec3; 2]) -> Self {
        Self {
            linear: n,
            angular: arms.map(|r| r.cross(n)),
        }
    }
    pub fn couple(n: Vec3) -> Self {
        Self {
            linear: Vec3::ZERO,
            angular: [n; 2],
        }
    }
    pub fn speed(&self, a: &Motion, b: &Motion) -> f64 {
        self.linear.dot(b.vel - a.vel) + self.angular[1].dot(b.spin) - self.angular[0].dot(a.spin)
    }
}

pub(super) struct Row {
    pair: [usize; 2],
    axis: Axis,
    turn: [Vec3; 2],
    goal: f64,
    effective: f64,
    softness: f64,
    range: [f64; 2],
    before: f64,
    pub impulse: f64,
}

impl Row {
    pub fn new(pair: [usize; 2], axis: Axis, state: &[Motion], goal: f64, range: [f64; 2]) -> Self {
        let [a, b] = pair.map(|i| &state[i]);
        let [x, y] = axis.angular;
        let turn = [a.inv_i.apply(x), b.inv_i.apply(y)];
        let response = axis.linear.dot(axis.linear) * (a.inv_mass + b.inv_mass)
            + x.dot(turn[0])
            + y.dot(turn[1]);
        debug_assert!(response > 0.);
        Self {
            pair,
            axis,
            turn,
            goal,
            effective: response.recip(),
            softness: 0.,
            range,
            before: axis.speed(a, b),
            impulse: 0.,
        }
    }

    /// Implicit midpoint Kelvin-Voigt suspension. The spring acts on
    /// x + h * mean_rate/2 and the damper acts on mean_rate. Substituting
    /// mean_rate = (start + end)/2 gives one compliant velocity row.
    pub fn suspension(mut self, x: f64, k: f64, damping: f64, h: f64) -> Self {
        let resistance = 0.5 * damping + 0.25 * h * k;
        self.goal = -k * x / resistance - self.before;
        self.softness = (h * resistance).recip();
        self.effective = (self.effective.recip() + self.softness).recip();
        self
    }

    #[inline]
    pub fn solve(&mut self, motion: &mut [Motion]) -> f64 {
        let [a, b] = self.pair;
        let speed = self.axis.speed(&motion[a], &motion[b]);
        let old = self.impulse;
        self.impulse = (old + (self.goal - speed - self.softness * old) * self.effective)
            .clamp(self.range[0], self.range[1]);
        let change = self.impulse - old;
        if change == 0. {
            return 0.;
        }
        let linear = self.axis.linear * change;
        motion[a].vel = motion[a].vel - linear * motion[a].inv_mass;
        motion[b].vel = motion[b].vel + linear * motion[b].inv_mass;
        motion[a].spin = motion[a].spin - self.turn[0] * change;
        motion[b].spin = motion[b].spin + self.turn[1] * change;
        change.abs() / self.effective
    }

    /// Signed kinetic work. Use the final projected velocities including
    /// contributions from every other constraint, never intermediate passes.
    pub fn work(&self, motion: &[Motion]) -> f64 {
        self.impulse * self.mean(motion)
    }

    pub fn mean(&self, motion: &[Motion]) -> f64 {
        0.5 * (self.before + self.speed(motion))
    }
    pub fn speed(&self, motion: &[Motion]) -> f64 {
        let [a, b] = self.pair;
        self.axis.speed(&motion[a], &motion[b])
    }
    pub fn add_to(&self, r: &mut super::Transmitted) {
        let j = self.impulse;
        if j != 0. {
            r.push = r.push + self.axis.linear * j;
            r.angular[0] = r.angular[0] - self.axis.angular[0] * j;
            r.angular[1] = r.angular[1] + self.axis.angular[1] * j;
        }
    }
    pub fn initial(&self) -> f64 {
        self.before
    }
}
