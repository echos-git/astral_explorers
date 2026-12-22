//! Inertial samples at split epochs. Sampling a conic does not check for
//! intervening forces, impacts or changes of primary.
use super::{Body, Flight, State, Vec3, lune_at_angle, mean_motion, phase};
use crate::epoch::Epoch;

/// Position in metres and velocity in m/s in nonrotating, primary-relative axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitalState {
    pub primary: Body,
    pub epoch: Epoch,
    pub position: Vec3,
    pub velocity: Vec3,
}

impl State {
    fn sample(self, primary: Body, epoch: Epoch) -> Option<OrbitalState> {
        let finite = |p: Vec3| p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
        (finite(self.r) && finite(self.v)).then_some(OrbitalState {
            primary,
            epoch,
            position: self.r,
            velocity: self.v,
        })
    }

    pub(super) fn relative_to(self, origin: Self) -> Self {
        Self {
            r: self.r - origin.r,
            v: self.v - origin.v,
        }
    }

    pub(super) fn translated_by(self, origin: Self) -> Self {
        Self {
            r: self.r + origin.r,
            v: self.v + origin.v,
        }
    }
}

impl OrbitalState {
    fn state(self) -> State {
        State {
            r: self.position,
            v: self.velocity,
        }
    }

    /// Evaluate this two-body orbit from its initial conditions. Query the
    /// original epoch each time to avoid accumulating error from samples.
    pub fn coast_at(self, target: Epoch) -> Option<Self> {
        let span = phase::Pair::from_nanos(target.nanos_since(self.epoch));
        self.state()
            .propagated(self.primary.mu(), span)?
            .sample(self.primary, target)
    }

    /// Change origin and bulk velocity at this instant, keeping inertial axes.
    pub fn in_frame(self, primary: Body) -> Option<Self> {
        let mut state = self.state();
        if primary != self.primary {
            let r = lune_at_angle(phase::lune_angle(self.epoch)?);
            let moon = State {
                r,
                v: r.clockwise() * mean_motion(),
            };
            state = match primary {
                Body::Vale => state.translated_by(moon),
                Body::Lune => state.relative_to(moon),
            };
        }
        state.sample(primary, self.epoch)
    }
}

impl Flight {
    /// Sample the current unforced conic at a mission epoch, without
    /// advancing the flight or enforcing patch boundaries. Preserve the
    /// original cutoff even if it falls between two integer nanoseconds.
    pub fn coast_at_epoch(&self, target: Epoch) -> Option<OrbitalState> {
        let coast = self.coast?;
        let span = phase::Pair::from_nanos(target.nanos_since(Epoch::ZERO)).since(coast.epoch);
        coast
            .initial
            .propagated(coast.mu, span)?
            .sample(self.body, target)
    }
}
