//! Flight instrument faces and rims. Positions and interaction stay in instruments.
use super::{AMBER, LAMP, NIGHT, SILVER, radial};
use crate::draw::*;
use std::f32::consts::{PI, TAU};

const EDGE: Color = 0x101517ff;
const SHELL: Color = 0x252a2eff;
const HIGHLIGHT: Color = 0x444c50ff;

pub(super) use crate::draw::{key, lamp, panel, screw, well};

/// Adjacent strips share vertices so the curved silhouette stays closed.
fn bezel<const N: usize>(
    g: &mut Canvas,
    center: (f32, f32),
    start: f32,
    sweep: f32,
    stops: [(f32, Color, Color); N],
) {
    let vertex = |angle: f32| {
        let (s, c) = angle.sin_cos();
        let light = 0.5 - 0.4 * s - 0.3 * c;
        stops.map(|(r, shade, shine)| {
            let p = (center.0 + r * c, center.1 + r * s);
            (p, mix(shade, shine, light))
        })
    };
    let steps = (sweep.abs() * stops[N - 1].0.sqrt() * 1.8).ceil() as usize;
    let mut prev = vertex(start);
    for i in 1..=steps {
        let next = vertex(start + sweep * i as f32 / steps as f32);
        for j in 1..N {
            let (a, b, c, d) = (prev[j - 1], prev[j], next[j], next[j - 1]);
            g.quad([a.0, b.0, c.0, d.0], [a.1, b.1, c.1, d.1]);
        }
        prev = next;
    }
}

pub(super) fn ball_rim(g: &mut Canvas, x: f32, y: f32) {
    // Side plates stop at the edge of the 92-point Metal attitude sphere.
    for side in [-1., 1.] {
        let cx = x + side * 125.;
        g.gradient(rect(cx - 33., y - 88., 66., 176.), HIGHLIGHT, SHELL);
    }
    bezel(
        g,
        (x, y),
        0.,
        TAU,
        [
            (88., alpha(EDGE, 0), alpha(EDGE, 0)),
            (91., EDGE, EDGE),
            (92., SHELL, HIGHLIGHT),
            (102., SHELL, HIGHLIGHT),
            (103., 0x394146ff, 0x70797dff),
            (104., EDGE, SHELL),
        ],
    );
    for i in 0..24 {
        let theta = TAU * i as f32 / 24.;
        let major = i % 2 == 0;
        g.line(
            radial(x, y, 94., theta),
            radial(x, y, if major { 100. } else { 97. }, theta),
            if major { 1.6 } else { 1. },
            if major { SILVER } else { alpha(SILVER, 146) },
        );
    }
}

pub(super) fn dial(g: &mut Canvas, x: f32, y: f32) {
    bezel(
        g,
        (x, y),
        0.,
        TAU,
        [
            (0., 0x1b2023ff, 0x1b2023ff),
            (32., EDGE, NIGHT),
            (33., SHELL, HIGHLIGHT),
            (34., 0x394146ff, 0x70797dff),
            (35., EDGE, SHELL),
        ],
    );
}

pub(super) fn quadrant(g: &mut Canvas, x: f32, y: f32, side: f32, amount: f32) {
    let mid = if side < 0. { PI } else { 0. };
    let span = 0.63;
    bezel(
        g,
        (x, y),
        mid - span,
        2. * span,
        [
            (104., SHELL, HIGHLIGHT),
            (120., SHELL, HIGHLIGHT),
            (121., NIGHT, NIGHT),
            (131., NIGHT, NIGHT),
            (132., SHELL, HIGHLIGHT),
            (143., SHELL, HIGHLIGHT),
        ],
    );
    // Keep the centre of the strip on the 126-point throttle drag radius.
    let angle = |t| mid + side * (1. - 2. * t) * span;
    let mut fill = |lo: f32, hi: f32, color| {
        if hi > lo {
            let inner = mix(color, WHITE, 0.2);
            bezel(
                g,
                (x, y),
                angle(lo),
                angle(hi) - angle(lo),
                [(122., inner, inner), (130., color, color)],
            );
        }
    };
    let throttle = side < 0.;
    let limit = astral_explorers::flight::SAFE_G as f32 / 7.;
    if throttle {
        fill(0., amount, AMBER);
    } else {
        fill(0., amount.min(limit), LAMP);
        fill(limit, amount, RED);
    }
    let divisions = if throttle { 10 } else { 14 };
    for i in 0..=divisions {
        let t = i as f32 / divisions as f32;
        let a = angle(t);
        let major = i % 2 == 0;
        let color = if !throttle && t >= limit { RED } else { SILVER };
        g.line(
            radial(x, y, 133., a),
            radial(x, y, if major { 139. } else { 136. }, a),
            1.,
            if major { color } else { alpha(color, 136) },
        );
    }
    let a = angle(amount);
    for (color, width) in [(EDGE, 3.5), (WHITE, 2.)] {
        g.line(radial(x, y, 118., a), radial(x, y, 134., a), width, color);
    }
}
