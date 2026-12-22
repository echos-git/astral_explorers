//! Subdivide only where the projected motion departs visibly from its chord.
//! Positions and derivatives stay in camera space until the final clip.
use super::*;

#[derive(Clone, Copy)]
pub struct CurvePoint {
    pub p: Vec3,
    pub v: Vec3,
    pub t: f64,
}

impl Projection {
    pub fn trace(
        &self,
        viewport: Rect,
        ends: [CurvePoint; 2],
        at: impl Fn(f64) -> Option<CurvePoint>,
        mut emit: impl FnMut(CurvePoint, CurvePoint),
    ) {
        self.subdivide(viewport, ends, &at, &mut emit, 0);
    }

    fn subdivide(
        &self,
        viewport: Rect,
        [a, b]: [CurvePoint; 2],
        at: &impl Fn(f64) -> Option<CurvePoint>,
        emit: &mut impl FnMut(CurvePoint, CurvePoint),
        depth: u8,
    ) {
        let dt = b.t - a.t;
        let chord = b.p - a.p;
        let da = a.v * dt - chord;
        let db = chord - b.v * dt;
        // The cubic Hermite deviation from a constant-speed chord is
        // u(1-u)((1-u)da + u db). Bound it before doing a Kepler solve.
        // Also constrain error along the chord for time-of-flight picking.
        let error2 = da.dot(da).max(db.dot(db)) / 16.;
        let z = a.p.z.min(b.p.z);
        let tolerance = 0.045 * z / self.focal;
        if depth >= 9 || (z >= self.near && error2 <= tolerance * tolerance) {
            emit(a, b);
            return;
        }
        // Cull an expanded chord against the view frustum before refining.
        // This also bounds work for a large orbit passing behind the eye.
        let margin = 1.1 * error2.sqrt();
        let (cx, cy) = self.center;
        let outside = |x: f64, y: f64, edge: f32| {
            let slope = f64::from(edge + 16.) / self.focal;
            (x - slope * a.p.z).min(y - slope * b.p.z) > margin * (1. + slope.abs())
        };
        if a.p.z.max(b.p.z) + margin < self.near
            || outside(-a.p.x, -b.p.x, cx)
            || outside(a.p.x, b.p.x, viewport.w - cx)
            || outside(a.p.y, b.p.y, cy)
            || outside(-a.p.y, -b.p.y, viewport.h - cy)
        {
            return;
        }
        let t = a.t + dt * 0.5;
        if t == a.t || t == b.t {
            emit(a, b);
            return;
        }
        // Vacuum and circular paths supply exact intermediate states. For
        // measured history and drag use the position and velocity at both ends.
        let mid = at(t).unwrap_or_else(|| CurvePoint {
            t,
            p: (a.p + b.p) * 0.5 + (da + db) * 0.125,
            v: (chord + (db - da) * 0.25) * dt.recip(),
        });
        self.subdivide(viewport, [a, mid], at, emit, depth + 1);
        self.subdivide(viewport, [mid, b], at, emit, depth + 1);
    }
}
