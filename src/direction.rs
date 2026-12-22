//! Shared direction symbols for SAS, the navball and the maneuver editor.
use super::*;
use astral_explorers::flight::Hold;
use std::f32::consts::PI;

pub const AXES: [(Hold, Hold, Color); 3] = [
    (Hold::Prograde, Hold::Retrograde, 0xc8ff48ff),
    (Hold::Normal, Hold::AntiNormal, 0xff87e4ff),
    (Hold::RadialOut, Hold::RadialIn, 0x65d9ffff),
];

pub fn radial(x: f32, y: f32, r: f32, ang: f32) -> (f32, f32) {
    let (s, c) = ang.sin_cos();
    (x + r * c, y + r * s)
}

pub fn symbol(g: &mut Canvas, x: f32, y: f32, r: f32, mode: Hold, color: Color, width: f32) {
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
