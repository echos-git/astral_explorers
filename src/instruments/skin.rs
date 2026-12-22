//! Metalwork for the flight deck. Positions and interaction stay in instruments.
use super::{AMBER, LAMP, METAL, NIGHT, SILVER, radial};
use crate::draw::*;
use std::f32::consts::{PI, TAU};

const EDGE: Color = 0x070d13ff;
const BRASS: Color = 0xe2b66eff;

pub(super) fn panel(g: &mut Canvas, r: Rect) {
    let k = (r.h * 0.2).min(10.);
    let shadow = rect(r.x + 1., r.y + 3., r.w, r.h);
    bevel(g, shadow, k, 0x00000070, 0x00000070);
    bevel(g, r, k, EDGE, EDGE);
    bevel(g, r.inset(1.), k - 0.5, 0xc9d3d9ff, 0x57636bff);
    bevel(g, r.inset(2.), k - 1., 0x798894ff, 0x101b22ff);
    bevel(g, r.inset(4.), k - 2., 0x43515fff, 0x1a2530ff);
}

pub(super) fn well(g: &mut Canvas, r: Rect) {
    bevel(g, r, 4., 0x020507ff, 0x92a1aaff);
    bevel(g, r.inset(1.5), 3., EDGE, 0x050d10ff);
    bevel(g, r.inset(3.), 2., 0x0a171cff, 0x142d2cff);
    g.gradient(
        rect(r.x + 5., r.y + 3., r.w - 10., r.h * 0.34),
        0xb3e9f21c,
        0xb3e9f205,
    );
}

pub(super) fn screw(g: &mut Canvas, x: f32, y: f32) {
    g.circle(x, y + 1., 4.4, 0x788790ff);
    g.circle(x, y, 4.5, EDGE);
    g.circle(x, y, 3.3, 0x8a5d2eff);
    g.circle(x, y - 0.7, 2.8, BRASS);
    g.line((x - 1.8, y + 1.), (x + 1.8, y - 1.6), 1.3, 0x342311ff);
}

pub(super) fn lamp(g: &mut Canvas, x: f32, y: f32, c: Color) {
    g.circle(x, y + 0.6, 6., METAL);
    g.circle(x, y, 5.8, EDGE);
    if c != METAL {
        g.circle(x, y, 8., alpha(c, 29));
        g.circle(x, y, 5., alpha(c, 68));
    }
    g.circle(x, y, 3.8, c);
    g.circle(x - 1., y - 1.2, 1.5, mix(c, WHITE, 0.78));
}

pub(super) fn key(g: &mut Canvas, r: Rect, title: &str, active: bool) -> bool {
    let hot = g.over(r);
    let (edge, top, base, label) = if active {
        (0xffe5acff, 0xffcf69ff, 0xef9425ff, EDGE)
    } else if hot {
        (AMBER, 0x637686ff, 0x384e5eff, WHITE)
    } else {
        (0x90a3b0ff, 0x526473ff, 0x263541ff, WHITE)
    };
    bevel(g, r, 5., EDGE, 0x080e14ff);
    bevel(
        g,
        r.inset(1.5),
        4.,
        edge,
        if active { 0x885021ff } else { NIGHT },
    );
    let cap = r.inset(3.);
    bevel(g, cap, 3., if hot && active { WHITE } else { top }, base);
    g.fill(rect(cap.x + 3., cap.y, cap.w - 6., 1.), 0xffffff54);
    g.center(r.cx(), r.cy() - 7.5, 12., label, BOLD, title);
    g.clicked(r)
}

/// A flush bezel. Adjacent strips share vertices so the curved silhouette
/// stays closed even on the thick shoulders of the throttle quadrant.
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
    // The quadrant mounts start just outside the clear aperture of the ball.
    for side in [-1., 1.] {
        let cx = x + side * 125.;
        bevel(g, rect(cx - 33., y - 98., 66., 196.), 7., EDGE, EDGE);
        bevel(g, rect(cx - 31., y - 96., 62., 192.), 6., METAL, NIGHT);
        for sign in [-1., 1.] {
            screw(g, x + side * 139., y + sign * 65.);
        }
    }
    // Only the rim is opaque. The Metal attitude sphere is underneath.
    bezel(
        g,
        (x, y),
        0.,
        TAU,
        [
            (86., 0x040e1a00, 0x040e1a00),
            (90., 0x040e1a55, 0x040e1aaf),
            (91., EDGE, EDGE),
            (93., BRASS, 0x573412ff),
            (94., 0x78522dff, 0xffde91ff),
            (95., EDGE, NIGHT),
            (107., 0x293441ff, 0x3f515eff),
            (108., EDGE, EDGE),
            (109., 0xa47741ff, 0xffdda1ff),
            (110., 0x48545aff, 0x8896a0ff),
            (112., 0x384047ff, 0xe2eaefff),
            (114., EDGE, 0x26323bff),
            (115., EDGE, EDGE),
        ],
    );
    for i in 0..72 {
        let theta = TAU * i as f32 / 72.;
        let major = i % 6 == 0;
        let len = if major {
            106.
        } else if i % 3 == 0 {
            103.
        } else {
            100.
        };
        g.line(
            radial(x, y, 96., theta),
            radial(x, y, len, theta),
            if major { 2.2 } else { 1. },
            if major { WHITE } else { SILVER },
        );
    }
    for i in [-1., 1.] {
        for j in [-1., 1.] {
            screw(g, x + i * 72., y + j * 72.);
        }
    }
}

pub(super) fn dial(g: &mut Canvas, x: f32, y: f32) {
    bezel(
        g,
        (x, y),
        0.,
        TAU,
        [
            (0., NIGHT, NIGHT),
            (26., 0x212d34ff, 0x2d414aff),
            (32., 0x0b1217ff, 0x101b20ff),
            (33., SILVER, NIGHT),
            (35., 0x956232ff, 0xffdd9bff),
            (36., 0x3c291aff, BRASS),
            (37., EDGE, EDGE),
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
            (112., EDGE, EDGE),
            (114., 0x364049ff, SILVER),
            (118., 0x293239ff, METAL),
            (120., EDGE, EDGE),
            (132., NIGHT, NIGHT),
            (134., 0x546069ff, 0x88959aff),
            (139., 0x24343fff, METAL),
            (141., 0x42515dff, 0xd8e0deff),
            (143., EDGE, EDGE),
        ],
    );
    let angle = |t| mid + side * (1. - 2. * t) * span;
    for i in 0..28 {
        let t = i as f32 / 28.;
        let a = angle(t);
        let b = angle(t + 0.82 / 28.);
        let c = if side < 0. {
            AMBER
        } else if t >= 0.78 {
            RED
        } else {
            LAMP
        };
        let (inner, outer) = if t < amount {
            (mix(c, WHITE, 0.46), c)
        } else {
            (mix(NIGHT, c, 0.20), mix(NIGHT, c, 0.08))
        };
        g.quad(
            [
                radial(x, y, 121., a),
                radial(x, y, 121., b),
                radial(x, y, 131., b),
                radial(x, y, 131., a),
            ],
            [inner, inner, outer, outer],
        );
        if i % 2 == 0 {
            let end = if i % 4 == 0 { 139. } else { 137. };
            g.line(radial(x, y, 134., a), radial(x, y, end, a), 1., WHITE);
        }
    }
    let a = angle(amount);
    for (color, width) in [(EDGE, 5.), (WHITE, 2.5)] {
        g.line(radial(x, y, 116., a), radial(x, y, 141., a), width, color);
    }
}
