//! Direction markers for the flight deck. Distinguish each pair by shape as well as color.
use super::*;

pub(super) const AXES: [(Hold, Hold, Color); 3] = [
    (Hold::Prograde, Hold::Retrograde, GLOW),
    (Hold::Normal, Hold::AntiNormal, 0xff87e4ff),
    (Hold::RadialOut, Hold::RadialIn, 0x65d9ffff),
];

pub(super) fn name(mode: Hold) -> &'static str {
    match mode {
        Hold::Stability => "STABILITY",
        Hold::Maneuver => "MANEUVER",
        Hold::Prograde => "PROGRADE",
        Hold::Retrograde => "RETROGRADE",
        Hold::Normal => "NORMAL",
        Hold::AntiNormal => "ANTI-NORMAL",
        Hold::RadialOut => "RADIAL OUT",
        Hold::RadialIn => "RADIAL IN",
        Hold::Upright => "LOCAL UP",
        Hold::Inertial => "INERTIAL",
        Hold::Target => "TARGET",
        Hold::AntiTarget => "ANTI-TARGET",
    }
}

pub(super) fn controls(
    g: &mut Canvas,
    x: f32,
    y: f32,
    f: &flight::Flight,
    has_burn: bool,
) -> Option<Command> {
    let live = matches!(f.status, Status::Pad | Status::Flying);
    let mut input = None;
    let left = x - 237.;
    let pair = f.target().map(|_| {
        [
            (Hold::Target, target::VIOLET),
            (Hold::AntiTarget, target::VIOLET),
        ]
    });
    let extra = if pair.is_some() { 34.5 } else { 0. };
    g.rounded(
        rect(left, y - 133. - extra, 77., 241. + extra),
        6.,
        0x1d2429e8,
    );
    let button = |dy| rect(left + 5., y + dy, 67., 28.);
    if key(g, button(-128. - extra), "PILOT  H", f.autopilot) {
        input = Some(Command::Autopilot);
    }
    if key(g, button(-97. - extra), "SAS  T", live && f.sas()) {
        input = Some(Command::Sas);
    }
    let special = [(Hold::Stability, WHITE), (Hold::Maneuver, BLUE)];
    let axes = AXES.map(|(a, b, color)| [(a, color), (b, color)]);
    for (row, pair) in std::iter::once(special).chain(axes).chain(pair).enumerate() {
        for (col, (mode, color)) in pair.into_iter().enumerate() {
            let cx = left + 21.5 + col as f32 * 34.;
            let cy = y - 50. - extra + row as f32 * 34.5;
            let hot = (g.mx - cx).hypot(g.my - cy) <= 16.5;
            let available = mode != Hold::Maneuver || has_burn;
            let on = live && f.hold() == mode;
            let color = if available { color } else { 0x52616aff };
            g.circle(
                cx,
                cy,
                15.5,
                if on {
                    color
                } else if hot && available {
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
                } else if hot && available {
                    0x414c53ff
                } else {
                    0x141a1eff
                },
            );
            symbol(g, cx, cy, 10.5, mode, color, 1.8);
            if hot {
                let label = if available {
                    name(mode)
                } else {
                    "MANEUVER  /  NO BURN"
                };
                let w = if available { 112. } else { 165. };
                let tip = rect(left - w - 5., cy - 13., w, 26.);
                g.rounded(tip, 4., 0x10161df8);
                g.center(
                    tip.cx(),
                    tip.y + 6.,
                    12.,
                    if available { color } else { SILVER },
                    BOLD,
                    label,
                );
                if available && g.i.pressed {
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
        Hold::Target | Hold::AntiTarget => {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    let corner = point(0.76 * x, 0.76 * y);
                    g.line(corner, point(0.76 * x, 0.31 * y), width, color);
                    g.line(corner, point(0.31 * x, 0.76 * y), width, color);
                }
                if mode == Hold::AntiTarget {
                    g.line(point(-0.36 * x, -0.36), point(0.36 * x, 0.36), width, color);
                }
            }
        }
        Hold::Stability => {
            for angle in [0., PI] {
                g.arc(
                    (x, y),
                    r * 0.73,
                    angle + 0.38,
                    angle + PI - 0.38,
                    width,
                    color,
                );
            }
            for side in [-1., 1.] {
                g.line(point(side, 0.), point(side * 0.38, 0.), width, color);
                g.line(point(side * 0.38, 0.), point(0., 0.32), width, color);
            }
        }
        Hold::Maneuver => {
            // Three swept arms around a clear center, also used on the ball.
            for i in 0..3 {
                let a = i as f32 * 2. * PI / 3. - PI * 0.5;
                let tip = radial(x, y, r, a);
                for sign in [-1., 1.] {
                    g.line(tip, radial(x, y, 0.4 * r, a + sign * PI / 3.), width, color);
                }
            }
        }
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
        click(&mut mission, -181.5, -50.);
        assert!(mission.run.sim.autopilot, "no burn direction on the pad");
        click(&mut mission, -215.5, -50.);
        assert_eq!(mission.run.sim.hold(), Hold::Stability);
        for (row, (a, b, _)) in AXES.into_iter().enumerate() {
            for (dx, mode) in [(-215.5, a), (-181.5, b)] {
                let dy = -15.5 + row as f32 * 34.5;
                let output = click(&mut mission, dx, dy);
                let labels = &output.texts[..output.active_labels];
                assert!(labels.iter().any(|l| l.text == name(mode)));
                assert!(labels.iter().any(|l| l.text == "SAS  T" && l.y < 731. + dy));
                assert_eq!(mission.run.sim.hold(), mode);
                assert!(!mission.run.sim.autopilot && mission.run.sim.sas());
            }
        }
        click(&mut mission, -198., -83.);
        assert_eq!(mission.run.sim.hold(), Hold::Inertial);
        assert!(!mission.run.sim.sas());
        click(&mut mission, -198., 89.);
        assert_eq!(mission.run.sim.hold(), Hold::Upright);
        click(&mut mission, -198., -114.);
        assert!(mission.run.sim.autopilot);
    }
}

#[test]
fn maneuver_follows_the_selected_burn_and_falls_back_when_removed() {
    use crate::platform::{Frame, Input, test_input};
    let editor = Editor::default();
    let mut m = Mission::new(&editor).unwrap();
    m.run.sim.orbit_test();
    m.chart.add_node(flight::Maneuver {
        time: 60.,
        normal: 40.,
        ..Default::default()
    });
    let draw = |m: &mut Mission, mut input: Input| {
        input.dt = 0.;
        m.draw(
            &mut Canvas::new(&mut Frame::default(), &input),
            &editor,
            0.,
            &mut None,
            &mut Default::default(),
        );
    };
    let click = |mx, my| Input {
        mx,
        my,
        pressed: true,
        ..test_input()
    };
    let target = |m: &Mission| m.run.sim.hold_direction(Hold::Maneuver).unwrap();
    draw(&mut m, click(488.5, 681.));
    assert_eq!(m.run.sim.hold(), Hold::Maneuver);
    let first = target(&m);
    m.advance(16.);
    assert!(m.run.sim.direction().dot(first) > 0.999);
    assert_eq!(m.run.sim.throttle, 0.);

    m.view = View::Map;
    // Click prograde + while already tracking the normal burn.
    draw(&mut m, click(212., 272.));
    assert!((target(&m) - first).len() > 0.01);
    assert_eq!(target(&m), m.chart.target().unwrap().1.normalized());
    assert_eq!(m.run.sim.hold(), Hold::Maneuver);
    m.chart.add_node(flight::Maneuver {
        time: 120.,
        radial: 5.,
        ..Default::default()
    });
    draw(&mut m, test_input());
    assert!(target(&m).dot(first).abs() < 0.1);
    let mut delete = test_input();
    delete.hits[127] = 1;
    draw(&mut m, delete.clone());
    assert!(target(&m).dot(first) > 0.99);
    assert_eq!(m.run.sim.hold(), Hold::Maneuver);
    m.advance(50.);
    draw(&mut m, test_input());
    assert!(
        target(&m).dot(first) > 0.99,
        "keep the cue through the burn"
    );
    draw(&mut m, delete);
    assert_eq!(m.run.sim.hold(), Hold::Stability);
    assert_eq!(m.run.sim.hold_direction(Hold::Maneuver), None);
    draw(&mut m, click(488.5, 681.));
    assert_eq!(m.run.sim.hold(), Hold::Stability);
}
