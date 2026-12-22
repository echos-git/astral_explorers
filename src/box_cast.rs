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

/// Clip the incident rectangle against the actual side planes of the
/// reference face. Keep only well aligned faces, since a tilted edge
/// must first roll onto the face under its single true contact.
pub(super) fn patch(
    a: super::Path,
    b: super::Path,
    hit: super::Touch,
) -> Option<([super::Touch; 4], usize)> {
    use super::{Form, Path};
    let delta = b.center - a.center + (b.velocity - a.velocity) * hit.time;
    let face = |path: Path, out: Vec3| {
        let p = path.piece.rotated(path.spin, hit.time);
        let Form::Box { axes, half } = p.form else {
            return None;
        };
        let w = [half.x, half.y, half.z];
        let k = axes.iter().position(|n| n.dot(out).abs() > 1. - 1e-6)?;
        let n = axes[k] * 1_f64.copysign(axes[k].dot(out));
        let c = p.offset + n * w[k];
        Some((c, n, [(k + 1) % 3, (k + 2) % 3].map(|i| (axes[i], w[i]))))
    };
    let (center, n, sides) = face(a, hit.normal)?;
    let (other, m, [(u, du), (v, dv)]) = face(b, hit.normal * -1.)?;
    let offset = delta + other - center;
    if (n + m).len() * (du + dv) > 0.00018 || offset.dot(n) > 0.00018 {
        return None;
    }
    let x = u * du;
    let y = v * dv;
    // At most one new corner per clipping plane.
    let mut vertices = [Vec3::ZERO; 8];
    let mut clipped = vertices;
    vertices[..4].copy_from_slice(&[
        offset - x - y,
        offset + x - y,
        offset + x + y,
        offset - x + y,
    ]);
    let mut size = 4;
    for (axis, w) in sides {
        for dir in [axis, axis * -1.] {
            let mut count = 0;
            let mut p = vertices[size - 1];
            let mut d = dir.dot(p) - w;
            for &q in &vertices[..size] {
                let e = dir.dot(q) - w;
                if (d < 0. && e > 0.) || (d > 0. && e < 0.) {
                    *clipped.get_mut(count)? = p + (q - p) * (d / (d - e));
                    count += 1;
                }
                if e <= 0. {
                    *clipped.get_mut(count)? = q;
                    count += 1;
                }
                p = q;
                d = e;
            }
            if count < 3 {
                return None;
            }
            std::mem::swap(&mut vertices, &mut clipped);
            size = count;
        }
    }
    // Remove the least-area ear first. The retained polygon remains
    // convex and contained in both original faces.
    while size > 4 {
        let area = |i: usize| {
            let p = vertices[i];
            (vertices[(i + 1) % size] - p)
                .cross(vertices[(i + size - 1) % size] - p)
                .dot(n)
                .abs()
        };
        let mut least = 0;
        for i in 1..size {
            if area(i) < area(least) {
                least = i;
            }
        }
        vertices.copy_within(least + 1..size, least);
        size -= 1;
    }
    let mut patch = [hit; 4];
    let mut area = 0.;
    for i in 0..size {
        let r = vertices[i];
        area += r.cross(vertices[(i + 1) % size]).dot(n);
        let gap = r.dot(n);
        if gap > 0.00018 {
            return None;
        }
        let point = center + r - n * (gap * 0.5);
        patch[i] = super::Touch {
            arm_a: point,
            arm_b: point - delta,
            penetration: (-gap).max(0.),
            ..hit
        };
    }
    (area.abs() > 1e-10).then_some((patch, size))
}
