//! The same pair of opposing markers represents an unbonded tank span
//! in the ignition preview and the live joint graph.
use super::*;
use astral_explorers::flight::{WallBand, WallLoad};

const PRESS: Color = 0xffb844ff;

pub fn marker(g: &mut Canvas, (x, y): (f32, f32), wall: WallLoad) {
    let engaged = wall.newtons() > 0.;
    let inner = if engaged { 0. } else { 2.5 };
    let hue = if engaged { PRESS } else { BLUE };
    g.circle(x, y, 9., INK);
    for side in [-1., 1.] {
        let point = (x + side * inner, y);
        let outer = x + side * (inner + 4.);
        g.line((outer, y - 4.), point, 2., hue);
        g.line((outer, y + 4.), point, 2., hue);
    }
}

pub fn readout(g: &mut Canvas, r: Rect, wall: WallLoad) {
    let pitch = r.h / 3.;
    let size = (pitch * 0.6).clamp(12., 14.);
    for (i, band) in wall.bands.into_iter().enumerate() {
        let y = r.y + i as f32 * pitch;
        let (state, distance, hue) = match band {
            WallBand::Gap(gap) => ("Gap", gap, BLUE),
            WallBand::Bearing { compression, .. } => ("Squeeze", compression, PRESS),
        };
        g.txt(
            r.x,
            y,
            size,
            WHITE,
            NORMAL,
            if i == 0 { "Base" } else { "Tip" },
        );
        g.txt(r.x + 52., y, size, hue, NORMAL, state);
        g.right(
            r.right(),
            y,
            size,
            hue,
            MONO,
            format_args!("{:.3} mm", distance * 1000.),
        );
    }
    let y = r.y + 2. * pitch;
    g.txt(r.x, y, size, MUTED, BOLD, "NORMAL FORCE");
    g.right(
        r.right(),
        y,
        size,
        WHITE,
        MONO,
        format_args!("{:.2} kN", wall.newtons() * 0.001),
    );
}
