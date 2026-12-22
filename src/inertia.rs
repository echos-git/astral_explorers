//! Symmetric body-frame mass tensors. Store the six independent entries.
//! The same inertia must be used for a cut, contact and free rotation.
use crate::flight::Vec3;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Tensor {
    pub diag: Vec3,
    // Matrix entries Iyz, Izx, Ixy (including the parallel-axis minus sign).
    off: Vec3,
}

impl Tensor {
    /// Sample a known symmetric linear map on an orthonormal basis.
    pub fn symmetric(apply: impl Fn(Vec3) -> Vec3) -> Self {
        let x = apply(Vec3::X);
        let y = apply(Vec3::Y);
        let z = apply(Vec3::Z);
        Self {
            diag: Vec3::new(x.x, y.y, z.z),
            off: Vec3::new(y.z, z.x, x.y),
        }
    }

    /// Inertia of a unit point mass translated by r.
    pub fn shift(Vec3 { x, y, z }: Vec3) -> Self {
        Self {
            diag: Vec3::new(y * y + z * z, x * x + z * z, x * x + y * y),
            off: Vec3::new(-y * z, -z * x, -x * y),
        }
    }

    /// Solid cylinder about its own center, per unit mass. Decompose
    /// into the axial moment and a correction perpendicular to the axis.
    pub fn cylinder(axis: Vec3, radius: f64, height: f64) -> Self {
        let axial = radius * radius * 0.5;
        let transverse = radius * radius * 0.25 + height * height / 12.;
        let mut tensor = Self {
            diag: Vec3::new(axial, axial, axial),
            off: Vec3::ZERO,
        };
        tensor.accumulate(Self::shift(axis), transverse - axial);
        tensor
    }

    pub fn accumulate(&mut self, other: Self, scale: f64) {
        self.diag = self.diag + other.diag * scale;
        self.off = self.off + other.off * scale;
    }

    pub fn apply(self, v: Vec3) -> Vec3 {
        let Vec3 { x, y, z } = self.diag;
        let Vec3 { x: a, y: b, z: c } = self.off;
        Vec3::new(
            x * v.x + c * v.y + b * v.z,
            c * v.x + y * v.y + a * v.z,
            b * v.x + a * v.y + z * v.z,
        )
    }

    pub fn inverse(self) -> Self {
        let Vec3 { x, y, z } = self.diag;
        let Vec3 { x: a, y: b, z: c } = self.off;
        let diag = Vec3::new(y * z - a * a, z * x - b * b, x * y - c * c);
        let off = Vec3::new(b * c - x * a, a * c - y * b, a * b - z * c);
        let det = x * diag.x + c * off.z + b * off.y;
        debug_assert!(det > 0.);
        let inv = det.recip();
        Self {
            diag: diag * inv,
            off: off * inv,
        }
    }

    /// Exact symmetry about the vehicle's longitudinal axis. Even a
    /// small imbalance can accumulate phase error over a long coast.
    pub fn axially_symmetric(self) -> bool {
        self.diag.x == self.diag.z && self.off == Vec3::ZERO
    }

    pub fn trace(self) -> f64 {
        self.diag.x + self.diag.y + self.diag.z
    }

    /// A symmetric matrix's spectral norm is at most its maximum
    /// absolute row sum. Use on I^-1 to bound angular acceleration.
    pub fn norm_bound(self) -> f64 {
        let Vec3 { x, y, z } = self.diag;
        let Vec3 { x: a, y: b, z: c } = self.off;
        (x.abs() + b.abs() + c.abs())
            .max(y.abs() + a.abs() + c.abs())
            .max(z.abs() + a.abs() + b.abs())
    }
}

/// Invert once when mass or geometry changes, never inside the attitude
/// substeps or a contact iteration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Inertia {
    pub body: Tensor,
    pub inverse: Tensor,
}

impl Inertia {
    pub fn new(body: Tensor) -> Self {
        Self {
            body,
            inverse: body.inverse(),
        }
    }
}
