//! Curved-track screening. Only an interval proven clear can bypass
//! detailed geometry. A candidate window by itself never causes damage.
use super::{ground::Parked, *};
use crate::encounter::sphere_window;

pub(super) const HORIZON: f64 = 64.;

#[derive(Debug, Default, Clone, Copy)]
pub struct EncounterStats {
    pub batches: usize,
    pub candidates: usize,
    pub curved_intervals: usize,
    pub cache_hits: usize,
    pub invalidations: usize,
    pub trials: usize,
    pub casts: usize,
    pub refinements: usize,
    pub warm_starts: usize,
    /// Warp stopped at a safe frontier before its requested endpoint.
    pub limited: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Path {
    Conic(Coast),
    Surface(Parked),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    body: Body,
    path: Path,
    // This envelope contains every rotation and both gear configurations.
    radius: f64,
}

impl Arc {
    /// Until first entry, gravity is bounded by surface gravity. The
    /// moving Lune boundary travels at constant speed in the parent
    /// frame. The same horizon also protects longer quiet steps against
    /// any of the thresholds which would force a warp rate change.
    pub(super) fn horizon(self, hull: f64, warp_floor: f64) -> f64 {
        let speed = self.local.v.len();
        let radius = self.body.radius();
        let floor = match self.body {
            Body::Vale => ATMOSPHERE.max(hull + crate::terrain::MAX_HEIGHT),
            Body::Lune => hull + crate::terrain::MAX_HEIGHT,
        };
        let reach = |gap: f64, v: f64| {
            let distance = (gap - 0.001).max(0.);
            if distance == 0. {
                0.
            } else {
                // v t + (12 m/s²) t²/2 = distance, rationalized.
                2. * distance / (v + (v * v + 24. * distance).sqrt())
            }
        };
        let air_or_ground = reach(self.local.r.len() - radius - floor.max(warp_floor), speed);
        let moon = if self.body == Body::Vale {
            mean_motion() * LUNE_ORBIT
        } else {
            0.
        };
        let patch = reach(self.gap(Shell::Sphere), speed + moon);
        HORIZON.min(air_or_ground).min(patch)
    }
}

impl Key {
    fn new(view: &intercraft::View<'_>, time: f64) -> Option<Self> {
        if view.thrust != 0. {
            return None;
        }
        let path = if let Some(s) = view.stationary {
            Path::Surface(s)
        } else if view.rest {
            return None;
        } else {
            let arc = Arc::new(view.body, time, view.pos, view.vel, view.coast);
            if arc.in_air() {
                return None;
            }
            Path::Conic(view.coast.unwrap_or(Coast {
                initial: arc.local,
                epoch: time,
                mu: view.body.mu(),
            }))
        };
        Some(Self {
            body: view.body,
            path,
            radius: view.hull.radius(view.props.center),
        })
    }

    fn at(self, time: f64) -> Option<Vec3> {
        match self.path {
            Path::Conic(c) => Some(c.at(time)?.r + self.body.center(time).r),
            Path::Surface(p) => Some(p.at(self.body, time).0.r),
        }
    }

    fn accel(self) -> f64 {
        // Includes centripetal acceleration of a moving primary.
        let primary = if self.body == Body::Lune {
            VALE_MU / LUNE_ORBIT.powi(2)
        } else {
            0.
        };
        let local = match self.path {
            Path::Conic(_) => self.body.mu() / self.body.radius().powi(2),
            Path::Surface(_) => {
                self.body.angular_speed().powi(2)
                    * (self.body.radius() + crate::terrain::MAX_HEIGHT + 10_000.)
            }
        };
        primary + local + 1e-6
    }
}

#[derive(Debug, Clone, Copy)]
struct End {
    time: f64,
    delta: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Span {
    Clear,
    Possible(f64),
    Exhausted(f64),
}

/// Depth-first traversal ordered by epoch. Subcalls share the midpoint
/// sample. On budget exhaustion the left boundary of the first unvisited
/// interval is the earliest instant still requiring examination.
fn first(
    a: End,
    b: End,
    accel: f64,
    radius: f64,
    sample: &impl Fn(f64) -> Option<Vec3>,
    budget: &mut usize,
) -> Span {
    if *budget == 0 {
        return Span::Exhausted(a.time);
    }
    *budget -= 1;
    let h = b.time - a.time;
    let guard = 2e-8 + 4. * f64::EPSILON * (a.delta.len() + b.delta.len() + radius);
    let r = radius + guard;
    if a.delta.dot(a.delta) <= r * r {
        return Span::Possible(a.time);
    }
    if h <= 0. {
        return Span::Clear;
    }
    // For each projection onto a unit direction, the interpolation
    // remainder is at most A*h²/8. The same holds for the norm by taking
    // the projection along the error. Enlarge all sides before rejecting.
    let sag = accel * h * h * 0.125;
    let v = (b.delta - a.delta) * h.recip();
    let Some([lo, _]) = sphere_window(a.delta, v, r + sag, h) else {
        return Span::Clear;
    };
    // If the inner chord enters the contracted sphere, the actual
    // curve is inside there. Bracket first entry in time AND distance.
    if sag < r
        && let Some([hi, _]) = sphere_window(a.delta, v, r - sag, h)
        && (hi - lo) <= 1e-6
        && (hi - lo) * v.len() + 2. * sag <= 0.0005
    {
        return Span::Possible(a.time + lo);
    }
    // A tangent need not have an interior interval. Keep it eligible.
    let t = a.time + h * 0.5;
    if h <= 0.25e-6 && v.len() * h + 2. * sag <= 0.0005 || t == a.time || t == b.time {
        return Span::Possible(a.time + lo);
    }
    let Some(delta) = sample(t) else {
        return Span::Exhausted(a.time);
    };
    let mid = End { time: t, delta };
    match first(a, mid, accel, radius, sample, budget) {
        Span::Clear => first(mid, b, accel, radius, sample, budget),
        other => other,
    }
}

// Separate tight sweep keys from the conic and ephemeris records. The
// ordering is deterministic even for several bodies sharing a location.
struct Extent {
    id: usize,
    lo: f64,
    hi: f64,
    a: Vec3,
    b: Vec3,
}

#[derive(Default)]
pub(super) struct Index {
    from: f64,
    through: f64,
    certified: Vec<Key>,
    keys: Vec<Key>,
    extents: Vec<Extent>,
}

pub(super) enum Screen {
    ClearTo(f64),
    Local,
    Limit(f64),
}

impl Index {
    pub fn invalidate(&mut self) {
        self.through = f64::NEG_INFINITY;
    }

    pub fn screen(
        &mut self,
        f: &Flight,
        target: f64,
        stats: &mut EncounterStats,
        budget: &mut usize,
    ) -> Screen {
        let start = f.time;
        if f.autopilot || f.under_thrust() {
            return Screen::Local;
        }
        let mut dt = HORIZON;
        self.keys.clear();
        for id in 0..=f.debris.len() {
            let view = f.collider(id);
            let Some(key) = Key::new(&view, start) else {
                return Screen::Local;
            };
            if let Path::Conic(_) = key.path {
                let arc = Arc::new(view.body, start, view.pos, view.vel, view.coast);
                dt = dt.min(arc.horizon(key.radius, 0.));
            }
            self.keys.push(key);
        }
        if start >= self.from && start < self.through {
            if self.keys == self.certified {
                stats.cache_hits += 1;
                return Screen::ClearTo(target.min(self.through));
            }
            stats.invalidations += 1;
            self.through = start;
        }
        if dt <= CONTROL_DT {
            return Screen::Local;
        }
        let end = start + dt;
        self.extents.clear();
        for (id, &key) in self.keys.iter().enumerate() {
            let v = f.collider(id);
            let a = v.pos;
            let Some(b) = key.at(end) else {
                return Screen::Local;
            };
            let inflate = key.radius + key.accel() * dt * dt * 0.125 + 1e-5;
            self.extents.push(Extent {
                id,
                lo: a.x.min(b.x) - inflate,
                hi: a.x.max(b.x) + inflate,
                a,
                b,
            });
        }
        stats.batches += 1;
        self.extents
            .sort_unstable_by(|a, b| a.lo.total_cmp(&b.lo).then(a.id.cmp(&b.id)));
        let mut frontier = end;
        for (i, x) in self.extents.iter().enumerate() {
            let a = self.keys[x.id];
            for y in &self.extents[i + 1..] {
                if y.lo > x.hi {
                    break;
                }
                let b = self.keys[y.id];
                if a.body == b.body
                    && matches!((a.path, b.path), (Path::Surface(_), Path::Surface(_)))
                {
                    continue;
                }
                stats.candidates += 1;
                let before = *budget;
                let result = first(
                    End {
                        time: start,
                        delta: y.a - x.a,
                    },
                    End {
                        time: end,
                        delta: y.b - x.b,
                    },
                    a.accel() + b.accel(),
                    a.radius + b.radius + 1e-5,
                    &|t| Some(b.at(t)? - a.at(t)?),
                    budget,
                );
                stats.curved_intervals += before - *budget;
                match result {
                    Span::Clear => {}
                    Span::Possible(t) => {
                        frontier = frontier.min(t);
                        if frontier <= start + CONTROL_DT {
                            return Screen::Local;
                        }
                    }
                    Span::Exhausted(t) => {
                        // Unvisited pairs might meet earlier still. Only
                        // use a partial prefix after all pairs were seen.
                        let last = i + 2 == self.extents.len();
                        return Screen::Limit(if last { frontier.min(t) } else { start });
                    }
                }
            }
        }
        self.from = start;
        self.through = frontier;
        self.certified.clone_from(&self.keys);
        Screen::ClearTo(frontier.min(target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curved_mid_arc_graze_and_budget_frontier() {
        const R: f64 = 7_000_000.;
        const MU: f64 = 3.986004418e14;
        let omega = (MU / R.powi(3)).sqrt();
        let acceleration = MU / (R * R);
        let pass = |inward: f64, reverse: bool, mut budget: usize| {
            // Direct circular solution, independent of the Kepler evaluator.
            let sample = |t: f64| {
                let t = if reverse { 60. - t } else { t };
                let (s, c) = ((t - 30.) * omega).sin_cos();
                Some(Vec3::new(R * (c - 1.) + inward, R * s, 0.))
            };
            let end = |time| End {
                time,
                delta: sample(time).unwrap(),
            };
            let (a, b) = (end(0.), end(60.));
            if inward == 0. {
                assert!((a.delta.x + 3660.297263).abs() < 1e-6);
                assert!(
                    sphere_window(a.delta, (b.delta - a.delta) * (1. / 60.), 500., 60.).is_none()
                );
            }
            first(a, b, acceleration, 500., &sample, &mut budget)
        };
        for (offset, entry) in [(0., 29.933740197573), (500., 30.)] {
            let Span::Possible(a) = pass(offset, false, 128) else {
                panic!("missed the approach")
            };
            let Span::Possible(b) = pass(offset, true, 128) else {
                panic!("missed the exit")
            };
            assert!(
                (a - entry).abs() < 1e-6 && (b - entry).abs() < 1e-6,
                "{a} {b}"
            );
            assert!((a - entry).abs() * R * omega < 0.001 || offset == 500.);
        }
        for miss in [-501., 501., 500.001] {
            assert_eq!(pass(miss, false, 128), Span::Clear);
        }
        assert!(matches!(pass(499.999,false,128),Span::Possible(t) if t<30.));
        assert_eq!(pass(0., false, 1), Span::Exhausted(0.));
        assert!(matches!(pass(0.,false,6),Span::Exhausted(t) if t>0. && t<29.933741));
    }
}
