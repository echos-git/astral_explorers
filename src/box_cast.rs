//! Exact linear casts for guide rails, rectangular panels and fins.
//! With constant axes each separating projection has a single overlap
//! interval. Intersect the intervals in time before finding the witness.
use super::{Gap, Pair, Sweep, Vec3};

#[derive(Clone, Copy)]
pub(super) struct BoxFrame {
    pub axes: [Vec3; 3],
    pub half: Vec3,
}

impl BoxFrame {
    fn reach(self, n: Vec3) -> f64 {
        self.axes[0].dot(n).abs() * self.half.x
            + self.axes[1].dot(n).abs() * self.half.y
            + self.axes[2].dot(n).abs() * self.half.z
    }
    fn widths(self) -> [f64; 3] {
        [self.half.x, self.half.y, self.half.z]
    }
}

struct Interval {
    first: f64,
    last: f64,
    normal: Vec3,
    gap: f64,
}

impl Interval {
    #[inline]
    fn clip(&mut self, n: Vec3, half: f64, d: Vec3, v: Vec3) -> bool {
        let pos = d.dot(n);
        let speed = v.dot(n);
        let gap = pos.abs() - half;
        if speed == 0. {
            if gap > 0. {
                return false;
            }
        } else {
            let near = (-half - pos) / speed;
            let far = (half - pos) / speed;
            self.last = self.last.min(near.max(far));
            let enter = near.min(far);
            if enter > self.first {
                self.first = enter;
                self.normal = n * -1_f64.copysign(speed);
                self.gap = 0.;
            }
            if self.first > self.last {
                return false;
            }
        }
        if self.first == 0. && gap > self.gap {
            self.gap = gap;
            self.normal = n * 1_f64.copysign(pos);
        }
        true
    }
}

pub(super) fn boxes(pair: Pair, a: BoxFrame, b: BoxFrame, v: Vec3, duration: f64) -> Sweep {
    let d = pair.delta + (pair.b.offset - pair.a.offset);
    let mut span = Interval {
        first: 0.,
        last: duration,
        normal: Vec3::ZERO,
        gap: f64::NEG_INFINITY,
    };
    let aligned = a.axes == b.axes;
    if aligned {
        for ((n, x), y) in a.axes.into_iter().zip(a.widths()).zip(b.widths()) {
            if !span.clip(n, x + y, d, v) {
                return Sweep::Clear;
            }
        }
    } else {
        for (first, second) in [(a, b), (b, a)] {
            for (n, w) in first.axes.into_iter().zip(first.widths()) {
                if !span.clip(n, w + second.reach(n), d, v) {
                    return Sweep::Clear;
                }
            }
        }
        for s in a.axes {
            for t in b.axes {
                let n = s.cross(t);
                let norm2 = n.dot(n);
                if norm2 < 1e-26 {
                    continue;
                }
                let n = n * norm2.sqrt().recip();
                if !span.clip(n, a.reach(n) + b.reach(n), d, v) {
                    return Sweep::Clear;
                }
            }
        }
    }
    let delta = pair.delta + v * span.first;
    let point = if aligned {
        let d = d + v * span.first;
        let mut point = pair.a.offset;
        for ((n, x), y) in a.axes.into_iter().zip(a.widths()).zip(b.widths()) {
            let z = n.dot(d);
            point = point + n * (0.5 * ((-x).max(z - y) + x.min(z + y)));
        }
        point
    } else {
        // Use GJK once to recover the common edge or corner. The full
        // SAT interval already determines contact time and normal.
        Pair { delta, ..pair }.gap(Some(span.normal)).point
    };
    Gap {
        upper: span.gap,
        lower: span.gap,
        normal: span.normal,
        point,
    }
    .hit(span.first, delta)
}
