//! The four feet sweep arcs about fixed hinges. A parallelogram
//! keeps each sole parallel to the mounting ring. The renderer and
//! the two collision paths consume the same linkage coordinates.

/// Physical position, including a stalled actuator between end stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gear {
    Missing,
    Stowed,
    Deployed,
    Travel(Stroke),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    phase: f64,
    drive: Drive,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drive {
    Extend,
    Retract,
    Jammed,
}

/// Dimensions are relative to the top face of a gear ring. Depth
/// increases down the stack. The hinge depth makes both endpoints
/// equidistant from the bearing, at (1.57, -2.82) and (2.95, 2.85).
pub const HINGE_RADIUS: f64 = 1.47;
pub const HINGE_DEPTH: f64 = 0.20727513227513245;
pub const FOLDED_RADIUS: f64 = 1.57;
pub const FOLDED_DEPTH: f64 = -2.82;
pub(super) const ARC: f64 = 2.5980619943843464;
const SECONDS: f64 = 2.4;

/// Axial and radial motion of the ankle pin. All four feet on a ring
/// have the same position and speed in their own hinge plane.
#[derive(Clone, Copy, Debug)]
pub struct LegPose {
    pub radius: f64,
    pub depth: f64,
    pub sin: f64,
    pub cos: f64,
    pub(super) radial_speed: f64,
    pub(super) descent: f64,
    pub(super) rate: f64,
}

impl Gear {
    pub fn moving(self) -> bool {
        matches!(self,Self::Travel(s) if s.drive!=Drive::Jammed)
    }

    pub fn extending(self) -> bool {
        matches!(
            self,
            Self::Deployed
                | Self::Travel(Stroke {
                    drive: Drive::Extend,
                    ..
                })
        )
    }

    pub fn fraction(self) -> f64 {
        match self {
            Self::Missing | Self::Stowed => 0.,
            Self::Deployed => 1.,
            Self::Travel(s) => s.phase * s.phase * (3. - 2. * s.phase),
        }
    }

    pub(super) fn reverse(self) -> Self {
        let (phase, drive) = match self {
            Self::Missing => return self,
            Self::Stowed => (0., Drive::Extend),
            Self::Deployed => (1., Drive::Retract),
            Self::Travel(s) => match s.drive {
                Drive::Extend => (s.phase, Drive::Retract),
                Drive::Retract => (s.phase, Drive::Extend),
                Drive::Jammed => return self,
            },
        };
        Self::Travel(Stroke { phase, drive }).after(0.)
    }

    pub(super) fn jam(&mut self) {
        if let Self::Travel(s) = self {
            s.drive = Drive::Jammed;
        }
    }

    pub(super) fn after(self, dt: f64) -> Self {
        let Self::Travel(mut s) = self else {
            return self;
        };
        match s.drive {
            Drive::Extend => {
                s.phase += dt / SECONDS;
                if s.phase >= 1. - 1e-12 {
                    return Self::Deployed;
                }
            }
            Drive::Retract => {
                s.phase -= dt / SECONDS;
                if s.phase <= 1e-12 {
                    return Self::Stowed;
                }
            }
            Drive::Jammed => {}
        }
        Self::Travel(s)
    }

    pub fn pose(self) -> LegPose {
        let (sin, cos, rate) = match self {
            Self::Missing | Self::Stowed => (0., 1., 0.),
            Self::Deployed => (0.5171610579212764, -0.8558881002617961, 0.),
            Self::Travel(s) => {
                let (sn, cs) = (self.fraction() * ARC).sin_cos();
                let speed = 6. * s.phase * (1. - s.phase) * ARC / SECONDS;
                let rate = match s.drive {
                    Drive::Extend => speed,
                    Drive::Retract => -speed,
                    Drive::Jammed => 0.,
                };
                (sn, cs, rate)
            }
        };
        let x = FOLDED_RADIUS - HINGE_RADIUS;
        let y = HINGE_DEPTH - FOLDED_DEPTH;
        let radial = x * cos + y * sin;
        let up = y * cos - x * sin;
        LegPose {
            radius: HINGE_RADIUS + radial,
            depth: HINGE_DEPTH - up,
            radial_speed: rate * up,
            descent: rate * radial,
            rate,
            sin,
            cos,
        }
    }
}
