//! Six-axis small-displacement flexibility in the transported craft frame.
//! Baked once for each half-member and fitting. SI throughout.
use super::{Loads, Tensor, Vec3};
use std::ops::{Add, Mul, Sub};

/// Displacement of a member center and infinitesimal rotation about that
/// center. The bulk translation and attitude live in Flight.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Deflection {
    pub translation: Vec3,
    pub rotation: Vec3,
}

impl Deflection {
    /// Evaluate this twist at a point offset by arm.
    pub fn at(self, arm: Vec3) -> Vec3 {
        self.translation + self.rotation.cross(arm)
    }
    pub(super) fn shifted(self, arm: Vec3) -> Self {
        Self {
            translation: self.at(arm),
            ..self
        }
    }
    pub(super) fn work(self, wrench: Loads) -> f64 {
        self.translation.dot(wrench.force) + self.rotation.dot(wrench.torque)
    }
}

impl Add for Deflection {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self {
            translation: self.translation + rhs.translation,
            rotation: self.rotation + rhs.rotation,
        }
    }
}

impl Sub for Deflection {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self {
            translation: self.translation - rhs.translation,
            rotation: self.rotation - rhs.rotation,
        }
    }
}

impl Mul<f64> for Deflection {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self {
            translation: self.translation * k,
            rotation: self.rotation * k,
        }
    }
}

/// Thin shell section rigidities EA, kGA, EI, GJ. These effective values
/// cover lightweight walls and internal bracing in a gameplay model.
#[derive(Clone, Copy)]
pub(super) struct Section {
    pub axial: f64,
    pub shear: f64,
    pub bend: f64,
    pub twist: f64,
}

impl Section {
    pub fn shell(radius: f64) -> Self {
        let axial = 1.65e9 * radius;
        Self {
            axial,
            shear: 0.31 * axial,
            bend: 0.5 * axial * radius * radius,
            twist: 0.38 * axial * radius * radius,
        }
    }
}

/// Symmetric 6 by 6 compliance at a socket. The off-diagonal blocks
/// are a skew cross product and its transpose. Store only three entries
/// for this force/rotation coupling, keeping the hot solve matrix-free.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Compliance {
    linear: Tensor,
    angular: Tensor,
    coupling: Vec3,
}

// n n^T times axial, plus the orthogonal projector times transverse.
fn directional(n: Vec3, axial: f64, transverse: f64) -> Tensor {
    let mut m = Tensor::default();
    m.diag = Vec3::new(axial, axial, axial);
    m.accumulate(Tensor::shift(n), transverse - axial);
    m
}

impl Compliance {
    /// Integrate the section curvature along a straight cantilever from
    /// the member center to the fitting. Force is constant along it and
    /// bending moment varies linearly with distance from the fitting.
    pub fn beam(arm: Vec3, section: Section) -> Self {
        let l = arm.len();
        if l < 1e-9 {
            return Self::default();
        }
        let n = arm * l.recip();
        let bend = l / section.bend;
        Self {
            linear: directional(n, l / section.axial, l / section.shear + l * l * bend / 3.),
            angular: directional(n, l / section.twist, bend),
            coupling: arm * (0.5 * bend),
        }
    }
    /// A socket itself has independent translation and rotation limits.
    pub fn socket(normal: Vec3, radius: f64) -> Self {
        let x = (1.8e9 * radius).recip();
        let turn = x / (radius * radius);
        Self {
            linear: directional(normal, x, 2.6 * x),
            angular: directional(normal, 2.8 * turn, 2. * turn),
            coupling: Vec3::ZERO,
        }
    }
    pub fn displacement(self, w: Loads) -> Deflection {
        Deflection {
            translation: self.linear.apply(w.force) + w.torque.cross(self.coupling),
            rotation: self.angular.apply(w.torque) + self.coupling.cross(w.force),
        }
    }
}

impl Add for Compliance {
    type Output = Self;
    fn add(mut self, rhs: Self) -> Self {
        self.linear.accumulate(rhs.linear, 1.);
        self.angular.accumulate(rhs.angular, 1.);
        self.coupling = self.coupling + rhs.coupling;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cantilever_displacement_slope_energy_and_reciprocity() {
        let section = Section {
            axial: 1e6,
            shear: f64::INFINITY,
            bend: 2000.,
            twist: 600.,
        };
        let span = Vec3::X * 2.;
        let beam = Compliance::beam(span, section);
        let a = Loads {
            force: Vec3::Y * 15.,
            torque: Vec3::ZERO,
        };
        let b = Loads {
            force: Vec3::ZERO,
            torque: Vec3::Z * 12.,
        };
        let tip = beam.displacement(a);
        assert!((tip.translation - Vec3::Y * 0.02).len() < 1e-12);
        assert!((tip.rotation - Vec3::Z * 0.015).len() < 1e-12);
        assert!((span.cross(a.force).z - 30.).abs() < 1e-12);
        assert!((0.5 * tip.work(a) - 0.15).abs() < 1e-12);
        assert!((tip.work(b) - beam.displacement(b).work(a)).abs() < 1e-12);
        assert_eq!(beam.displacement(Loads::default()), Deflection::default());
    }
}
