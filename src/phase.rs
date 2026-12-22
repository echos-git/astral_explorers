//! Extra precision for near-zero binding energy and whole-turn reduction.
//! Retain the rounding residual of each operation through the final time
//! subtraction. Even rounding the period once can shift a late periapsis
//! by metres. Ordinary short arcs stay on the single f64 path.
use super::{Coast, TAU, Vec3};

#[derive(Clone, Copy)]
struct Pair(f64, f64);

impl Pair {
    // Error-free sum of two leading components, even under cancellation.
    fn sum(a: f64, b: f64) -> Self {
        let s = a + b;
        let v = s - a;
        Self(s, (a - (s - v)) + (b - v))
    }

    fn plus(self, b: Self) -> Self {
        let Self(s, e) = Self::sum(self.0, b.0);
        Self::sum(s, e + (self.1 + b.1))
    }

    fn times(self, b: Self) -> Self {
        let p = self.0 * b.0;
        let e = self.0.mul_add(b.0, -p);
        Self::sum(p, e + self.0 * b.1 + self.1 * b.0)
    }

    fn over(self, b: Self) -> Self {
        let q = self.0 / b.0;
        let e = (-q).mul_add(b.0, self.0);
        Self::sum(q, (e + self.1 - q * b.1) / b.0)
    }

    fn sqrt(self) -> Self {
        let x = self.0.sqrt();
        Self::sum(x, ((-x).mul_add(x, self.0) + self.1) / (2. * x))
    }

    fn squared_norm(v: Vec3) -> Self {
        let square = |x: f64| Self(x * x, x.mul_add(x, -(x * x)));
        square(v.x).plus(square(v.y)).plus(square(v.z))
    }
}

impl Coast {
    pub(super) fn refined_phase(self, time: f64) -> Option<(f64, f64)> {
        let Pair(dt, tail) = Pair::sum(time, -self.epoch);
        // b = μ/a, computed from the original vectors before cancellation.
        let radius = Pair::squared_norm(self.initial.r).sqrt();
        let speed2 = Pair::squared_norm(self.initial.v);
        let b = Pair(2. * self.mu, 0.)
            .over(radius)
            .plus(Pair(-speed2.0, -speed2.1));
        let alpha = b.0 / self.mu;
        if alpha <= 0. {
            return Some((alpha, dt));
        }
        // T = 2πμ / b^(3/2). Keep the tail of 2π as well.
        let tau = Pair(TAU, 2.449_293_598_294_706_4e-16);
        let period = tau.times(Pair(self.mu, 0.)).over(b.times(b.sqrt()));
        let turns = (dt / period.0).round();
        // Above this count even a half turn need not be representable.
        if !turns.is_finite() || turns.abs() >= (1_u64 << 52) as f64 {
            return None;
        }
        let remaining = (-turns).mul_add(period.0, dt) + (tail - turns * period.1);
        Some((alpha, remaining))
    }
}
