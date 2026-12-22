//! Condense each free assembly to the normal velocities at the contact
//! points. Each side stays in its own axes and keeps its own slot indices.
//! Only the forces in newtons are shared. Recompute after a cut or a
//! change in the contact Jacobian, time interval or material tangent.
use super::{Deflection, Loads, MAX_PARTS, Normal, Step, Vec3};

/// Load direction in this assembly's axes. At the same physical point
/// the other assembly uses the opposite direction in its own axes.
#[derive(Clone, Copy)]
pub(crate) struct Port {
    pub slot: usize,
    pub arm: Vec3,
    pub axis: Vec3,
}

impl Port {
    fn read(self, field: &[Deflection]) -> f64 {
        field[self.slot].at(self.arm).dot(self.axis)
    }

    pub(crate) fn load(self, weight: f64) -> Loads {
        let force = self.axis * weight;
        Loads {
            force,
            torque: self.arm.cross(force),
        }
    }
}

/// End-gap increments at zero load and their derivatives with respect
/// to the N mean forces. Each port contributes positively to opening.
#[derive(Clone, Copy)]
pub(crate) struct Mobility<const N: usize> {
    free: [f64; N],
    per_newton: [[f64; N]; N],
}

impl Step<'_> {
    /// Condense the linearized midpoint equation D a = f + Jᵀ F.
    /// Here D includes inertia, damping and all bonded members. Internal
    /// unilateral constraints require a fresh tangent if a wall changes
    /// state. Keep them on the general nonlinear path for now.
    pub(in super::super) fn mobility<const N: usize>(
        &self,
        h: f64,
        ports: [Port; N],
        x: &[Deflection],
        v: &[Deflection],
        loads: &[Loads],
    ) -> Option<Mobility<N>> {
        if !self.patch.is_empty() {
            return None;
        }
        let n = self.masses.len();
        let mut a = [Deflection::default(); MAX_PARTS];
        if !self.acceleration(h, x, v, loads, &mut a, &mut []) {
            return None;
        }
        let half = h * 0.5;
        let free = ports.map(|p| h * (p.read(v) + half * p.read(&a)));
        let mut per_newton = [[0.; N]; N];
        let mut rhs = [Loads::default(); MAX_PARTS];
        for (j, p) in ports.iter().enumerate() {
            rhs[..n].fill(Loads::default());
            rhs[p.slot] = p.load(1.);
            if !self.solve(half, &[], &mut rhs[..n], &mut a) {
                return None;
            }
            for (i, row) in per_newton.iter_mut().enumerate() {
                row[j] = half * h * ports[i].read(&a);
            }
        }
        Some(Mobility { free, per_newton })
    }
}

impl<const N: usize> Mobility<N> {
    /// Solve F = pressure(g0, g_free + W F), W = ½h² Σ J D⁻¹ Jᵀ.
    /// Each row uses its exact diagonal derivative and the latest other
    /// forces. Check every residual with the same complete force vector
    /// before accepting. A failed solve leaves both frames untouched.
    pub(crate) fn couple(
        self,
        other: Self,
        gap: [f64; N],
        stiffness: [f64; N],
    ) -> Option<[f64; N]> {
        let mut force = [0.; N];
        let delta = |i: usize, j: usize| self.per_newton[i][j] + other.per_newton[i][j];
        let law = |i: usize, force: &[f64; N]| {
            let mut end = gap[i] + self.free[i] + other.free[i];
            for (j, f) in force.iter().enumerate() {
                end += delta(i, j) * f;
            }
            Normal::mean_pressure(stiffness[i], gap[i], end)
        };
        for _ in 0..12 {
            for i in 0..N {
                let (load, tangent) = law(i, &force);
                let slope = 1. + 0.5 * tangent * delta(i, i);
                let next = force[i] + (load - force[i]) / slope;
                if !(slope >= 1. && next.is_finite()) {
                    return None;
                }
                force[i] = next.max(0.);
            }
            if (0..N).all(|i| (law(i, &force).0 - force[i]).abs() <= 1e-13 * stiffness[i]) {
                return Some(force);
            }
        }
        None
    }
}
