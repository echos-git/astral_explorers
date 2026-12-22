//! Rigid velocity rows in a single working frame. Terrain uses vehicle
//! axes. Encounters rotate each body's inverse tensor into the shared
//! contact axes once, outside the repeated impulse projections.
use super::Vec3;
use crate::inertia::Tensor;

#[derive(Clone, Copy)]
pub(super) struct Motion {
    pub vel: Vec3,
    pub spin: Vec3,
    pub inv_mass: f64,
    pub inv_i: Tensor,
}

/// Bound the speed correction of one projection in m/s. Require every
/// normal and tangent row in a full pass to meet it before stopping.
#[inline]
pub(super) fn settled(push: f64, slide: Vec3, normal_mass: f64, tangent_mass: f64) -> bool {
    const EPS: f64 = 1e-10;
    push.abs() <= EPS * normal_mass && slide.dot(slide) <= (EPS * tangent_mass).powi(2)
}

impl Motion {
    #[inline]
    pub fn at(&self, arm: Vec3) -> Vec3 {
        self.vel + self.spin.cross(arm)
    }

    #[inline]
    pub fn apply(&mut self, arm: Vec3, impulse: Vec3) {
        self.vel = self.vel + impulse * self.inv_mass;
        self.spin = self.spin + self.inv_i.apply(arm.cross(impulse));
    }

    /// Exact inverse mass along the contact normal. Bound both
    /// eigenvalues of the rotation term on the tangent plane by their
    /// sum so a friction step remains dissipative on asymmetric hulls.
    pub fn compliance(&self, arm: Vec3, normal: Vec3) -> (f64, f64) {
        let axis = arm.cross(normal);
        let turn = axis.dot(self.inv_i.apply(axis));
        let trace = arm.dot(arm) * self.inv_i.trace() - arm.dot(self.inv_i.apply(arm));
        (self.inv_mass + turn, self.inv_mass + (trace - turn).max(0.))
    }
}

/// Project the accumulated tangent impulse onto the Coulomb disk.
/// Reuse this for pairs and for the one-sided terrain constraint.
#[inline]
pub(super) fn friction(
    previous: Vec3,
    velocity: Vec3,
    normal: Vec3,
    mass: f64,
    limit: f64,
) -> Vec3 {
    let slip = velocity - normal * velocity.dot(normal);
    let next = previous - slip * mass;
    let squared = next.dot(next);
    if squared > limit * limit {
        next * (limit / squared.sqrt())
    } else {
        next
    }
}

/// All simultaneous contacts sharing moving bodies have one finite work
/// budget. A row can return energy along another contact. Clipping that
/// negative term before summing would let the group spend too much.
#[derive(Default, Clone, Copy)]
pub(super) struct Loss {
    net: f64,
    removed: f64,
}

impl Loss {
    pub fn add(&mut self, signed: f64) {
        self.net += signed;
        self.removed += signed.max(0.);
    }

    pub fn scale(self) -> f64 {
        if self.net >= self.removed {
            1.
        } else {
            self.net.max(0.) / self.removed
        }
    }
}
