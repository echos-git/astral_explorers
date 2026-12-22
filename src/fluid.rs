//! Still water over a locally planar bottom. The water, the velocity
//! field and the displacing cell share axes and a working origin.
use super::{Cell, PI, Plane, Section, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Water {
    surface: Plane,
    bottom: Option<Plane>,
    density: f64,
}
#[derive(Clone, Copy)]
pub struct Flow {
    pub center: Vec3,
    /// Velocity at center relative to water, in m/s.
    pub velocity: Vec3,
    /// Relative angular velocity, in rad/s.
    pub spin: Vec3,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Load {
    pub volume: f64,
    pub fraction: f64,
    pub force: Vec3,
    /// Moment about the supplied center.
    pub torque: Vec3,
    pub drag_force: Vec3,
    pub drag_torque: Vec3,
    linear: f64,
    angular: f64,
}

impl Load {
    /// Bound the fastest damping rate. A short step prevents an explicit
    /// drag update reversing a lightly loaded craft on fast entry.
    pub fn rate(&self, inverse_mass: f64, inverse_inertia_norm: f64) -> f64 {
        self.linear * inverse_mass + self.angular * inverse_inertia_norm
    }
}

impl Water {
    pub fn new(surface: Plane, bottom: Option<Plane>, density: f64) -> Self {
        assert!(density > 0. && density.is_finite());
        if let Some(b) = bottom {
            assert!(surface.n.dot(b.n) > 0.);
        }
        Self {
            surface,
            bottom,
            density,
        }
    }
    /// Convert both clipping planes into the same body frame. dot(n,p)
    /// is invariant when n and p are transformed by the same rotation.
    pub fn local(self, origin: Vec3, turn: impl Fn(Vec3) -> Vec3) -> Self {
        let map = |p: Plane| Plane {
            n: turn(p.n),
            h: -p.distance(origin),
        };
        Self {
            surface: map(self.surface),
            bottom: self.bottom.map(map),
            ..self
        }
    }
    /// Times are for prescribed straight motion before any feedback.
    /// The solid is allowed to touch at the same time as the surface.
    pub fn entry(self, position: Vec3, velocity: Vec3) -> Option<f64> {
        let t = self.surface.crossing(position, velocity)?;
        if self.surface.n.dot(velocity) >= 0. {
            return None;
        }
        self.bottom
            .is_none_or(|b| b.distance(position + velocity * t) >= 0.)
            .then_some(t)
    }

    pub fn load(self, cell: &Cell, flow: Flow, gravity: f64) -> Load {
        let wet = cell.submerged(self.surface, self.bottom);
        if wet.volume <= 1e-12 * cell.volume {
            return Load::default();
        }
        let arm = wet.moment * wet.volume.recip() - flow.center;
        let speed = flow.velocity + flow.spin.cross(arm);
        let displaced = self.density * wet.volume;
        let buoyancy = self.surface.n * (gravity * displaced);
        let fraction = (wet.volume / cell.volume).min(1.);
        // Gameplay drag. The projected area term is quadratic in speed,
        // scaled by immersed fraction so it grows continuously at entry.
        // Linear damping acts on the entrained fluid at very low speed.
        let k = 0.5 * self.density * 0.82 * fraction * cell.flux(speed) + displaced * 1.15;
        let spin = flow.spin.len();
        let c = displaced * cell.radius.powi(2) * (0.13 + 0.09 * spin);
        let drag_force = speed * -k;
        let drag_torque = arm.cross(drag_force) - flow.spin * c;
        Load {
            volume: wet.volume,
            fraction,
            force: buoyancy + drag_force,
            torque: arm.cross(buoyancy) + drag_torque,
            drag_force,
            drag_torque,
            linear: k,
            angular: k * arm.dot(arm) + c,
        }
    }
}

impl Plane {
    /// First future crossing in either direction. Starting on the plane
    /// counts once for a transverse path. A parallel path never crosses.
    pub fn crossing(self, position: Vec3, velocity: Vec3) -> Option<f64> {
        let rate = self.n.dot(velocity);
        if rate == 0. {
            return None;
        }
        let time = -self.distance(position) / rate;
        (time >= 0. && time.is_finite()).then_some(time)
    }
}

impl Cell {
    /// Area normal to the flow times speed, without normalizing a
    /// nearly zero vector. Round ends use the larger projected cap.
    fn flux(&self, v: Vec3) -> f64 {
        let along = v.dot(self.axial);
        match self.section {
            Section::Rect { u, v: w } => {
                let side = u.cross(w);
                4. * (v.dot(side).abs()
                    + self.half
                        * (v.dot(w.cross(self.axial)).abs() + v.dot(self.axial.cross(u)).abs()))
            }
            Section::Round { base, top, .. } => {
                let cross = (v - self.axial * along).len();
                PI * base.max(top).powi(2) * along.abs() + 2. * self.half * (base + top) * cross
            }
        }
    }
}
