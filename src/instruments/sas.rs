//! Direction markers for the flight deck. Distinguish each pair by shape as well as color.
use super::*;

pub(super) const AXES: [(Hold, Hold, Color); 3] = [
    (Hold::Prograde, Hold::Retrograde, GLOW),
    (Hold::Normal, Hold::AntiNormal, 0xff87e4ff),
    (Hold::RadialOut, Hold::RadialIn, 0x65d9ffff),
];

pub(super) fn name(mode: Hold) -> &'static str {
    match mode {
        Hold::Prograde => "PROGRADE",
        Hold::Retrograde => "RETROGRADE",
        Hold::Normal => "NORMAL",
        Hold::AntiNormal => "ANTI-NORMAL",
        Hold::RadialOut => "RADIAL OUT",
        Hold::RadialIn => "RADIAL IN",
        Hold::Upright => "LOCAL UP",
        Hold::Inertial => "INERTIAL",
    }
}

pub(super) fn controls(g: &mut Canvas, x: f32, y: f32, f: &flight::Flight) -> Option<Command> {
    let live = matches!(f.status, Status::Pad | Status::Flying);
    let mut input = None;
    let left = x - 237.;
    g.rounded(rect(left, y - 109., 77., 217.), 6., 0x1d2429e8);
    let button = |dy| rect(left + 5., y + dy, 67., 28.);
    if key(g, button(-104.), "PILOT  H", f.autopilot) {
        input = Some(Command::Autopilot);
    }
    if key(g, button(-73.), "SAS  T", live && f.sas()) {
        input = Some(Command::Sas);
    }
    for (row, (a, b, color)) in AXES.into_iter().enumerate() {
        for (col, mode) in [a, b].into_iter().enumerate() {
            let cx = left + 21.5 + col as f32 * 34.;
            let cy = y - 24. + row as f32 * 35.;
            let hot = (g.mx - cx).hypot(g.my - cy) <= 16.5;
            let on = live && f.hold() == mode;
            g.circle(
                cx,
                cy,
                15.5,
                if on {
                    color
                } else if hot {
                    WHITE
                } else {
                    0x566065ff
                },
            );
            g.circle(
                cx,
                cy,
                if on { 13.5 } else { 14.5 },
                if on {
                    mix(0x142128ff, color, 0.24)
                } else if hot {
                    0x414c53ff
                } else {
                    0x141a1eff
                },
            );
            symbol(g, cx, cy, 10.5, mode, color, 1.8);
            if hot {
                let tip = rect(left - 117., cy - 13., 112., 26.);
                g.rounded(tip, 4., 0x10161df8);
                g.center(tip.cx(), tip.y + 6., 12., color, BOLD, name(mode));
                if g.i.pressed {
                    input = Some(Command::Hold(mode));
                }
            }
        }
    }
    if key(g, button(75.), "UP", live && f.hold() == Hold::Upright) {
        input = Some(Command::Hold(Hold::Upright));
    }
    input
}

pub(super) fn symbol(g: &mut Canvas, x: f32, y: f32, r: f32, mode: Hold, color: Color, width: f32) {
    let point = |dx: f32, dy: f32| (x + r * dx, y + r * dy);
    match mode {
        Hold::Prograde | Hold::Retrograde => {
            let retro = mode == Hold::Retrograde;
            g.ring(x, y, r * 0.57, width, color);
            for side in [-1., 1.] {
                g.line(point(side * 0.55, 0.), point(side, 0.), width, color);
                if retro {
                    g.line(
                        point(-0.37, side * 0.37),
                        point(0.37, -side * 0.37),
                        width,
                        color,
                    );
                }
            }
            let vertical = if retro { 1. } else { -1. };
            g.line(
                point(0., vertical * 0.55),
                point(0., vertical),
                width,
                color,
            );
            if !retro {
                g.circle(x, y, width, color);
            }
        }
        Hold::Normal | Hold::AntiNormal => {
            // Join the three sides at shared vertices for sharp tips even at small UI scales.
            let sign = if mode == Hold::AntiNormal { 1. } else { -1. };
            let triangle = |size: f32| {
                let tip = size * sign;
                [
                    point(0., tip),
                    point(0.866 * size, -tip * 0.5),
                    point(-0.866 * size, -tip * 0.5),
                ]
            };
            let outer = triangle(1.);
            let inner = triangle(0.68);
            for i in 0..3 {
                let j = (i + 1) % 3;
                g.quad([outer[i], outer[j], inner[j], inner[i]], [color; 4]);
            }
            if mode == Hold::AntiNormal {
                // The midpoint of each side is opposite the remaining tip.
                for (a, b) in triangle(-0.42).into_iter().zip(triangle(-0.96)) {
                    g.line(a, b, width, color);
                }
            }
            g.circle(x, y, r * 0.125, color);
        }
        Hold::RadialOut | Hold::RadialIn => {
            let out = mode == Hold::RadialOut;
            let radius = if out { 0.55 } else { 0.83 };
            let tick = if out { 0.69 } else { 0.23 };
            let diag = radius * std::f32::consts::FRAC_1_SQRT_2;
            g.ring(x, y, r * radius, width, color);
            for dx in [-1., 1.] {
                for dy in [-1., 1.] {
                    g.line(
                        point(dx * diag, dy * diag),
                        point(dx * tick, dy * tick),
                        width,
                        color,
                    );
                }
            }
            if out {
                g.circle(x, y, width, color);
            }
        }
        _ => {}
    }
}

#[test]
fn sas_switch_above_the_dial_buttons_works_in_both_views() {
    use crate::platform::{Frame, Input, test_input};
    let mut mission = Mission::new(&Editor::default()).unwrap();
    let click = |m: &mut Mission, dx: f32, dy: f32| {
        let mut frame = Frame::default();
        let input = Input {
            mx: 670. + dx,
            my: 731. + dy,
            pressed: true,
            ..test_input()
        };
        let mut g = Canvas::new(&mut frame, &input);
        m.draw_instruments(&mut g);
        g.f.active_labels = g.text_count;
        frame
    };
    for view in [View::Pilot, View::Map] {
        mission.view = view;
        mission.run.sim.set_autopilot(true);
        for (row, (a, b, _)) in AXES.into_iter().enumerate() {
            for (dx, mode) in [(-215.5, a), (-181.5, b)] {
                let dy = -24. + row as f32 * 35.;
                let output = click(&mut mission, dx, dy);
                let labels = &output.texts[..output.active_labels];
                assert!(labels.iter().any(|l| l.text == name(mode)));
                assert!(labels.iter().any(|l| l.text == "SAS  T" && l.y < 731. + dy));
                assert_eq!(mission.run.sim.hold(), mode);
                assert!(!mission.run.sim.autopilot && mission.run.sim.sas());
            }
        }
        click(&mut mission, -198., -59.);
        assert_eq!(mission.run.sim.hold(), Hold::Inertial);
        assert!(!mission.run.sim.sas());
        click(&mut mission, -198., 89.);
        assert_eq!(mission.run.sim.hold(), Hold::Upright);
        click(&mut mission, -198., -90.);
        assert!(mission.run.sim.autopilot);
    }
}
