//! Relative readings use the same two mass centres as target steering.
use super::*;

pub(super) const VIOLET: Color = 0xe2a4ffff;

pub(super) fn draw(g: &mut Canvas, f: &flight::Flight) {
    let Some(motion) = f.relative_motion() else {
        return;
    };
    if f.status != Status::Flying || f.grounded() {
        return;
    }
    let x = g.w * 0.5 - 169.;
    let y = if f.immersion().is_some() || f.air_data().is_some() {
        112.
    } else {
        85.
    };
    panel(g, rect(x, y, 338., 54.));
    well(g, rect(x + 6., y + 5., 326., 44.));
    let radial = if motion.closing < -0.005 {
        "OPENING"
    } else {
        "CLOSING"
    };
    for (i, (label, value, unit, ink)) in [
        ("RANGE", motion.range, "m", VIOLET),
        (radial, motion.closing.abs(), "m/s", MINT),
        ("DRIFT", motion.drift, "m/s", MINT),
    ]
    .into_iter()
    .enumerate()
    {
        let cx = x + 61. + 108. * i as f32;
        if i > 0 {
            g.fill(rect(cx - 54., y + 10., 1., 34.), METAL);
        }
        g.center(cx, y + 10., 10., SILVER, BOLD, label);
        let (v, prefix) = if value >= 1e6 {
            (value * 1e-6, "M")
        } else if value >= 1000. {
            (value * 1e-3, "k")
        } else {
            (value, "")
        };
        let decimals = if v < 100. { 2 } else { 1 };
        g.center(
            cx,
            y + 24.,
            14.,
            ink,
            MONO,
            format_args!("{v:.decimals$} {prefix}{unit}"),
        );
    }
}
