//! Compact flight deck. The ball and all steering cues share one attitude basis.
use super::{Action, Mission, View, WARP, Warp};
use crate::{draw::*, editor::Editor};
use klone::flight::{self, Body, Gear, Hold, Reference, Status};
use std::f32::consts::PI;
#[path = "instruments/skin.rs"]
mod skin;
use skin::{key, lamp, panel, screw, well};

const MINT: Color = 0xa8ffd0ff;
const LAMP: Color = 0x58ed9cff;
const AMBER: Color = 0xffb844ff;
const METAL: Color = 0x54697bff;
const NIGHT: Color = 0x0c141bff;
const GLOW: Color = 0xc8ff48ff;
const SILVER: Color = 0xd1dee7ff;
const SLATE: Color = 0x233441ff;
pub(super) const HELP: Rect = rect(14., 118., 302., 440.);

#[derive(Default)]
pub(super) struct Instruments {
    pub(super) help: bool,
    dragging: bool,
}
fn radial(x: f32, y: f32, r: f32, ang: f32) -> (f32, f32) {
    let (s, c) = ang.sin_cos();
    (x + r * c, y + r * s)
}

fn maneuver_marker(g: &mut Canvas, center: (f32, f32), r: f32, direction: flight::Vec3) {
    let (x, y) = center;
    let (dx, dy) = (direction.x as f32, -direction.y as f32);
    let length = dx.hypot(dy);
    // A rear-hemisphere target would ordinarily fold back across the ball.
    // Keep an outward arrow on the rim until the vector comes into view.
    if direction.z < 0. {
        let a = if length < 1e-6 { 0. } else { dy.atan2(dx) };
        let p = radial(x, y, r - 7., a);
        for (c, w) in [(NIGHT, 5.), (BLUE, 2.5)] {
            for side in [-1., 1.] {
                g.line(p, radial(x, y, r - 18., a + side * 0.104), w, c);
            }
        }
    } else {
        let k = (r - 12.).min(r * length) / length.max(1e-6);
        let (x, y) = (x + k * dx, y + k * dy);
        for (c, w) in [(NIGHT, 4.8), (BLUE, 2.2)] {
            for side in [-1., 1.] {
                for end in [-1., 1.] {
                    g.line((x + 11. * side, y), (x, y + 11. * end), w, c);
                }
            }
        }
    }
}

pub(super) fn camera_key(width: f32) -> Rect {
    rect(width - 161., 59., 151., 30.)
}

impl Mission {
    fn camera_panel(&self, g: &mut Canvas) {
        use crate::spatial::Follow;
        let r = camera_key(g.w);
        let camera = &self.camera;
        panel(g, rect(g.w - 264., 51., 272., 47.));
        let d = camera.distance;
        let (distance, unit) = if d < 1000. {
            (d, "m")
        } else if d < 1_000_000. {
            (d / 1000., "km")
        } else {
            (d / 1e6, "Mm")
        };
        well(g, rect(r.x - 93., r.y, 89., r.h));
        g.right(
            r.x - 12.,
            r.y + 7.,
            13.,
            MINT,
            MONO,
            format_args!("{distance:.1} {unit}"),
        );
        let active = camera.active();
        if camera.mode == Follow::Auto {
            key(g, r, format_args!("V   AUTO / {}", active.label()), false);
        } else {
            key(g, r, format_args!("V   {}", active.label()), false);
        }
        if g.over(r) {
            let hint = match camera.mode {
                Follow::Auto => "Auto switches with periapsis",
                Follow::Free => "Level with the local horizon",
                Follow::Orbital => "Fixed in space, north up",
                Follow::Chase => "Follow surface heading",
                Follow::Locked => "Follow craft pitch, yaw and roll",
            };
            g.rounded(rect(r.right() - 244., 100., 244., 24.), 5., NIGHT);
            g.right(r.right() - 10., 104., 13., WHITE, NORMAL, hint);
        }
    }
    fn clock(&mut self, g: &mut Canvas) {
        panel(g, rect(-7., -10., 267., 92.));
        let secs = self.sim.time as u64;
        well(g, rect(10., 7., 165., 29.));
        g.txt(21., 14., 11., AMBER, MONO, "MET");
        g.right(
            166.,
            10.,
            18.,
            MINT,
            MONO,
            format_args!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60),
        );
        let index = self.warp.index();
        let rate = if self.paused() {
            0.
        } else {
            WARP[index].min(self.sim.max_warp())
        };
        well(g, rect(179., 7., 70., 29.));
        g.center(
            214.,
            12.,
            15.,
            if rate < WARP[index] { AMBER } else { MINT },
            MONO,
            format_args!("{rate:.0}x"),
        );
        g.txt(13., 50., 11., SILVER, BOLD, "WARP");
        bevel(g, rect(56., 39., 194., 36.), 5., NIGHT, 0x14202aff);
        let mut hovered = None;
        for (i, &speed) in WARP.iter().enumerate() {
            let x = 57. + i as f32 * 32.;
            let r = rect(x, 39., 32., 37.);
            let c = if g.over(r) {
                hovered = Some(speed);
                WHITE
            } else if i <= index {
                if speed <= rate { LAMP } else { AMBER }
            } else {
                0x8296a6ff
            };
            let y = 42.;
            let a = (x + 6., y);
            let b = (x + 25., y + 9.);
            let d = (x + 6., y + 18.);
            let apex = (x + 12., y + 9.);
            g.triangle(a, b, apex, mix(c, WHITE, 0.32));
            g.triangle(b, d, apex, mix(c, NIGHT, 0.34));
            g.triangle(d, a, apex, c);
            g.center(x + 15., 60., 10., c, MONO, format_args!("{speed}"));
            if g.clicked(r) {
                self.warp = Warp::Manual(i);
            }
        }
        if let Some(speed) = hovered {
            g.rounded(rect(9., 82., 244., 19.), 4., 0x101719ed);
            g.center(
                131.,
                84.,
                12.,
                WHITE,
                NORMAL,
                format_args!("Select {speed}x   /   Auto-limit near ground"),
            );
        }
    }
    fn altimeter(&self, g: &mut Canvas) {
        let f = &self.sim;
        let x = g.w * 0.5 - 169.;
        panel(g, rect(x, -14., 338., 94.));
        for dx in [11., 326.] {
            screw(g, x + dx, 11.);
            screw(g, x + dx, 63.);
        }
        let h = f.altitude();
        let moon = f.body == Body::Lune;
        let is_km = h >= 99_999_999.5;
        let mut digits = (if is_km { h / 1000. } else { h }).round() as u64;
        g.txt(
            x + 22.,
            5.,
            11.,
            SILVER,
            BOLD,
            if moon {
                "LUNE   /   ALT"
            } else {
                "VALE   /   ALT"
            },
        );
        g.right(
            x + 213.,
            4.,
            11.,
            if f.vertical_speed() < -6. && h < 100. {
                RED
            } else {
                MINT
            },
            MONO,
            format_args!("{:+.1} m/s", f.vertical_speed()),
        );
        well(g, rect(x + 20., 20., 198., 35.));
        for i in (0..8).rev() {
            let a = x + 23. + i as f32 * 21.;
            g.gradient(rect(a, 23., 19.5, 14.), 0x0b161cff, 0x354650ff);
            g.gradient(rect(a, 38., 19.5, 14.), 0x253640ff, 0x0b141cff);
            g.center(
                a + 9.75,
                23.,
                23.,
                if i == 7 { AMBER } else { WHITE },
                MONO,
                digits % 10,
            );
            digits /= 10;
        }
        g.center(
            x + 204.,
            29.,
            13.,
            WHITE,
            BOLD,
            if is_km { "km" } else { "m" },
        );
        g.txt(x + 23., 56., 10., SILVER, MONO, "ATM");
        let fill = if moon {
            0.
        } else {
            (1. - h / flight::ATMOSPHERE).clamp(0., 1.) as f32
        };
        bevel(g, rect(x + 47., 57., 169., 13.), 3., NIGHT, 0x526371ff);
        g.fill(rect(x + 49., 59., 165., 9.), NIGHT);
        for j in 0..24 {
            g.fill(
                rect(x + 50. + j as f32 * 6.8, 60., 5.8, 7.),
                if (j as f32) < fill * 24. {
                    mix(0x429adeff, WHITE, j as f32 / 32.)
                } else {
                    SLATE
                },
            );
        }
        let (cx, cy) = (x + 272., 37.);
        skin::dial(g, cx, cy);
        for i in -10..=10 {
            let theta = PI + i as f32 * 0.203;
            g.line(
                radial(cx, cy, 31., theta),
                radial(cx, cy, if i % 5 == 0 { 24. } else { 28. }, theta),
                1.45,
                if i < -6 { RED } else { SILVER },
            );
        }
        g.txt(cx + 10., cy - 20., 9., LAMP, BOLD, "UP");
        g.txt(cx + 10., cy + 10., 9., AMBER, BOLD, "DN");
        let angle = PI + 1.33 * (f.vertical_speed() as f32 / 22.).atan();
        let tip = radial(cx, cy, 29., angle);
        let right = radial(cx, cy, 3., angle - PI / 2.);
        let left = radial(cx, cy, 3., angle + PI / 2.);
        g.triangle(right, tip, left, AMBER);
        g.triangle(right, tip, (cx, cy), 0xffe09bff);
        g.line(radial(cx, cy, -6., angle), (cx, cy), 3., AMBER);
        screw(g, cx, cy);
    }
    fn toolbar(&mut self, g: &mut Canvas) -> Action {
        let x = g.w - 264.;
        panel(g, rect(x, -9., 272., 61.));
        if key(
            g,
            rect(x + 10., 8., 82., 34.),
            if self.view == View::Map {
                "FLIGHT  M"
            } else {
                "MAP  M"
            },
            self.view == View::Map,
        ) {
            self.view = if self.view == View::Map {
                View::Pilot
            } else {
                View::Map
            };
        }
        if key(g, rect(x + 96., 8., 56., 34.), "VAB", false) {
            return Action::Revert;
        }
        if key(g, rect(x + 156., 8., 35., 34.), "?", self.hud.help) {
            self.hud.help = !self.hud.help;
        }
        if key(
            g,
            rect(x + 195., 8., 59., 34.),
            if self.paused() { "PLAY" } else { "PAUSE" },
            self.paused(),
        ) {
            self.toggle_pause();
        }
        Action::Stay
    }

    fn navball(&mut self, g: &mut Canvas, enabled: bool) {
        let f = &mut self.sim;
        let (x, y, r) = (g.w * 0.5, g.h - 119., 91.);
        let forward = f.direction();
        let right = f.right();
        let top = right.cross(forward);
        let east = f.east();
        let zenith = f.up();
        let north = zenith.cross(east);
        // The spherical dial is painted in east, up, north coordinates.
        // Reflection of the south axis turns right × top into the nose.
        for (slot, axis) in [(74, right), (77, top)] {
            g.f.scene[slot..slot + 3].copy_from_slice(&[
                axis.dot(east) as f32,
                axis.dot(zenith) as f32,
                axis.dot(north) as f32,
            ]);
        }
        g.f.scene[80..83].copy_from_slice(&[x, y, r + 1.]);
        skin::ball_rim(g, x, y);
        let velocity = f.reference_velocity();
        if velocity.len() > 0.1 {
            let v = velocity.normalized();
            let retro = v.dot(forward) < 0.;
            let v = if retro { v * -1. } else { v };
            let (vx, vy) = (v.dot(right) as f32, v.dot(top) as f32);
            let k = (r + 1.).min((r - 8.) / vx.hypot(vy));
            let mx = x + vx * k;
            let my = y - vy * k;
            for (color, width) in [(0x16210fff, 4.), (GLOW, 2.)] {
                g.ring(mx, my, 7.5, width, color);
                for theta in [0., PI, if retro { PI * 0.5 } else { -PI * 0.5 }] {
                    g.line(
                        radial(mx, my, 7., theta),
                        radial(mx, my, 13., theta),
                        width,
                        color,
                    );
                }
                if retro {
                    for sign in [-1., 1.] {
                        g.line(
                            (mx - 5., my + sign * 5.),
                            (mx + 5., my - sign * 5.),
                            width,
                            color,
                        );
                    }
                } else {
                    g.circle(mx, my, width * 0.85, color);
                }
            }
        }
        if let Some((time, dv)) = self.chart.target()
            && f.status == Status::Flying
        {
            if dv.len() > 1e-6 {
                let v = dv.normalized();
                maneuver_marker(
                    g,
                    (x, y),
                    r,
                    flight::Vec3::new(v.dot(right), v.dot(top), v.dot(forward)),
                );
            }
            if self.view == View::Pilot {
                let t = (time - f.time).abs().ceil() as u64;
                let sign = if time >= f.time { '-' } else { '+' };
                let n = rect(x + 242., y - 76., 166., 84.);
                panel(g, n);
                lamp(g, n.x + 16., n.y + 15., BLUE);
                g.txt(n.x + 29., n.y + 8., 11., WHITE, BOLD, "MANEUVER");
                well(g, rect(n.x + 8., n.y + 27., n.w - 16., 49.));
                g.right(
                    n.right() - 16.,
                    n.y + 30.,
                    15.,
                    BLUE,
                    MONO,
                    format_args!("T{sign} {:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                );
                g.right(
                    n.right() - 16.,
                    n.y + 52.,
                    15.,
                    WHITE,
                    MONO,
                    format_args!("{:.1} m/s", dv.len()),
                );
            }
        }
        // Fixed boresight.
        for (color, w) in [(NIGHT, 5.), (AMBER, 2.7)] {
            for d in [-1., 1.] {
                g.line((x + d * 30., y), (x + d * 13., y), w, color);
                g.line((x + d * 13., y), (x + d * 6., y + 7.), w, color);
            }
            g.circle(x, y, w * 0.72, color);
        }
        let speed = rect(x - 89., y - 132., 178., 34.);
        panel(g, speed.inset(-2.));
        well(g, speed.inset(4.));
        let label = if f.orbital_reference() {
            "ORBIT"
        } else {
            "SURFACE"
        };
        if f.reference == Reference::Auto {
            lamp(g, speed.x + 15., speed.cy(), LAMP);
        }
        g.txt(
            speed.x + 24.,
            speed.y + 10.,
            11.,
            if g.over(speed) { AMBER } else { SILVER },
            BOLD,
            label,
        );
        g.right(
            speed.right() - 12.,
            speed.y + 7.,
            15.,
            MINT,
            MONO,
            format_args!("{:.1} m/s", velocity.len()),
        );
        if g.clicked(speed) {
            f.reference = match f.reference {
                Reference::Auto => Reference::Orbit,
                Reference::Orbit => Reference::Surface,
                Reference::Surface => Reference::Auto,
            };
        }
        let hdg = rect(x - 62., y + 88., 124., 31.);
        panel(g, hdg.inset(-1.));
        well(g, hdg.inset(4.));
        g.txt(x - 49., y + 97., 11., SILVER, BOLD, "HDG");
        let a = forward.dot(east);
        let b = forward.dot(north);
        if a.hypot(b) < 0.001 {
            g.right(x + 44., y + 94., 16., MINT, MONO, "---");
        } else {
            g.right(
                x + 44.,
                y + 94.,
                16.,
                MINT,
                MONO,
                format_args!(
                    "{:03}",
                    (a.atan2(b).to_degrees().round() as i32).rem_euclid(360)
                ),
            );
        }
        // The flanking analog scales follow the navball housing.
        for (side, amount) in [
            (-1., f.throttle as f32),
            (1., (f.load_g as f32 / 7.).min(1.)),
        ] {
            skin::quadrant(g, x, y, side, amount);
            let cx = x + side * 125.;
            panel(g, rect(cx - 38., y + 81., 76., 32.));
            well(g, rect(cx - 33., y + 85., 66., 23.));
            if side < 0. {
                g.center(
                    cx,
                    y + 89.,
                    12.,
                    AMBER,
                    MONO,
                    format_args!("{:.0}%", amount * 100.),
                );
            } else {
                g.center(
                    cx,
                    y + 89.,
                    12.,
                    if f.load_g > flight::SAFE_G { RED } else { MINT },
                    MONO,
                    format_args!("{:.1}g", f.load_g),
                );
            }
            let cap = rect(cx - 33., y - 109., 66., 26.);
            panel(g, cap);
            g.center(
                cx,
                cap.y + 6.,
                11.,
                WHITE,
                BOLD,
                if side < 0. { "THR" } else { "LOAD" },
            );
        }
        let can_wake = !self.paused && f.status == Status::Landed;
        if g.clicked(rect(x - 148., y - 74., 45., 148.)) && (enabled || can_wake) {
            self.hud.dragging = true;
        }
        if self.hud.dragging && (enabled || can_wake) && (g.i.down || g.i.pressed) {
            self.warp.cancel();
            f.set_throttle(0.5 + f64::from(((y - g.my) / 126.).clamp(-1., 1.).asin()) / 1.26);
        }
        if !g.i.down {
            self.hud.dragging = false;
        }
        let bx = x - 236.;
        panel(g, rect(bx, y - 76., 88., 152.));
        let auto = rect(bx + 7., y - 69., 74., 32.);
        if key(g, auto, "PILOT  H", f.autopilot) && enabled {
            self.warp.cancel();
            f.set_autopilot(!f.autopilot);
        }
        for (i, (mode, label)) in [
            (Hold::Prograde, "PRO +"),
            (Hold::Retrograde, "RET -"),
            (Hold::Upright, "UP"),
        ]
        .into_iter()
        .enumerate()
        {
            if key(
                g,
                rect(bx + 7., y - 32. + i as f32 * 34., 74., 30.),
                label,
                f.hold() == mode,
            ) && enabled
            {
                self.warp.cancel();
                f.set_hold(if f.hold() == mode {
                    Hold::Inertial
                } else {
                    mode
                });
            }
        }
        let bx = x + 148.;
        panel(g, rect(bx, y - 76., 88., 152.));
        let deployed = f.gear() == Gear::Deployed;
        let gear = match f.gear() {
            Gear::Missing => "NONE",
            Gear::Deployed => "DOWN",
            Gear::Stowed => "UP",
        };
        if key(g, rect(bx + 7., y - 69., 74., 32.), "GEAR  G", deployed) && (enabled || can_wake) {
            self.warp.cancel();
            f.toggle_gear();
        }
        well(g, rect(bx + 9., y - 33., 70., 25.));
        lamp(g, bx + 21., y - 21., if deployed { LAMP } else { AMBER });
        g.right(bx + 71., y - 28., 12., WHITE, MONO, gear);
        well(g, rect(bx + 9., y - 5., 70., 74.));
        g.center(bx + 44., y + 2., 10., SILVER, BOLD, "TILT  deg");
        g.center(
            bx + 44.,
            y + 17.,
            15.,
            MINT,
            MONO,
            format_args!("{:.1}", f.tilt()),
        );
        g.center(bx + 44., y + 38., 10., SILVER, BOLD, "LAT  m/s");
        g.center(
            bx + 44.,
            y + 51.,
            12.,
            MINT,
            MONO,
            format_args!("{:.1}", f.horizontal_speed()),
        );
    }

    fn stages(&mut self, g: &mut Canvas, editor: &Editor, enabled: bool) {
        let f = &self.sim;
        let count = f.stages().len();
        let base = g.h - 94.;
        let dv = f.delta_v();
        for (i, stage) in f.stages().iter().rev().take(3).enumerate() {
            let y = base - 76. * (i + 1) as f32;
            let index = count - i - 1;
            let active = i == 0;
            let group = &editor.report.groups[index];
            let amount = stage.fuel_fraction(group.stage.fuel) as f32;
            let stage_dv = if active {
                dv - editor.report.groups[..index]
                    .iter()
                    .map(|s| s.dv)
                    .sum::<f64>()
            } else {
                group.dv
            };
            panel(g, rect(-9., y, 177., 75.));
            well(g, rect(4., y + 5., 33., 65.));
            bevel(
                g,
                rect(6., y + 7., 29., 60.),
                3.,
                if active { 0xffdf8fff } else { SILVER },
                if active { 0xda8621ff } else { METAL },
            );
            g.fill(rect(8., y + 33., 25., 1.), 0x0000004f);
            g.fill(rect(8., y + 34., 25., 1.), 0xffffff85);
            g.center(19.5, y + 9., 17., NIGHT, MONO, index);
            if stage.thrust > 0. {
                // Engine bell pictogram.
                g.fill(rect(15., y + 39., 9., 6.), SLATE);
                g.quad(
                    [
                        (15., y + 45.),
                        (24., y + 45.),
                        (28., y + 57.),
                        (11., y + 57.),
                    ],
                    [NIGHT; 4],
                );
                g.line((12., y + 54.), (27., y + 54.), 1., SILVER);
            } else {
                for offset in [40., 46., 52.] {
                    g.fill(rect(12., y + offset, 15., 4.), SLATE);
                }
            }
            let parts = group.count;
            g.txt(
                42.,
                y + 9.,
                12.,
                WHITE,
                BOLD,
                format_args!("{parts} {}", if parts == 1 { "PART" } else { "PARTS" }),
            );
            if stage.radial {
                g.right(137., y + 10., 11., AMBER, MONO, "DROP");
            }
            lamp(g, 151., y + 16., if active { LAMP } else { METAL });
            well(g, rect(39., y + 26., 122., 41.));
            for n in 0..20 {
                let lit = (n as f32) < amount * 20.;
                let color = if amount < 0.1 { AMBER } else { LAMP };
                g.gradient(
                    rect(45. + n as f32 * 5.5, y + 31., 4.5, 11.),
                    if lit { mix(color, WHITE, 0.37) } else { SLATE },
                    if lit { mix(color, NIGHT, 0.23) } else { NIGHT },
                );
            }
            if group.stage.fuel > 0. {
                g.txt(
                    46.,
                    y + 48.,
                    12.,
                    MINT,
                    MONO,
                    format_args!("{:.0}%", 100. * amount),
                );
            } else {
                g.txt(46., y + 48., 12., SILVER, MONO, "--");
            }
            g.right(
                154.,
                y + 48.,
                12.,
                WHITE,
                MONO,
                format_args!("{:.0} m/s", stage_dv.max(0.)),
            );
        }
        let pad = f.status == Status::Pad;
        panel(g, rect(-8., base, 185., 101.));
        well(g, rect(8., base + 7., 159., 30.));
        g.txt(16., base + 14., 11., SILVER, BOLD, "TOTAL");
        g.right(
            159.,
            base + 12.,
            15.,
            MINT,
            MONO,
            format_args!("{dv:.0} m/s"),
        );
        let r = rect(8., base + 42., 159., 43.);
        if !matches!(self.warp, Warp::Manual(_)) {
            let label = if self.warp == Warp::AtNode {
                "RESUME   SPACE"
            } else {
                "CANCEL WARP   SPACE"
            };
            if key(g, r, label, !self.paused) && !self.paused {
                self.space();
            }
            return;
        }
        let can = enabled && (pad || count > 1);
        if key(
            g,
            r,
            if pad {
                "IGNITE   SPACE"
            } else if count > 1 {
                "STAGE   SPACE"
            } else {
                "FINAL STAGE"
            },
            can,
        ) && can
        {
            self.space();
        }
        if can {
            for j in 0..4 {
                for edge in [10., 146.] {
                    let a = r.x + edge;
                    let b = r.y + 8. + j as f32 * 8.;
                    g.line((a, b + 4.), (a + 5., b), 3., NIGHT);
                }
            }
        }
    }
    fn impact_panel(&self, g: &mut Canvas, editor: &Editor) {
        let f = &self.sim;
        let damage = f.impact_damage();
        let count = damage.iter().filter(|&&d| d > 0).count();
        if count == 0 {
            return;
        }
        let parts = &editor.report.groups[f.stages().len() - 1].instances;
        let h = 34. + 24. * count.min(3) as f32;
        let (x, y) = (g.w - 244., g.h - 315. - h);
        panel(g, rect(x, y, 252., h));
        lamp(g, x + 19., y + 15., AMBER);
        g.txt(x + 34., y + 9., 11., WHITE, BOLD, "IMPACT DAMAGE");
        if count > 3 {
            g.right(
                x + 224.,
                y + 9.,
                11.,
                SILVER,
                MONO,
                format_args!("+{} more", count - 3),
            );
        }
        let mut shown = 0_u64;
        for row in 0..count.min(3) {
            let (slot, &loss) = damage
                .iter()
                .enumerate()
                .filter(|(i, _)| shown & (1 << i) == 0)
                .max_by_key(|&(_, &loss)| loss)
                .unwrap();
            shown |= 1 << slot;
            let part = parts[slot].part;
            let spec = part.spec();
            let top = y + 26. + 24. * row as f32;
            well(g, rect(x + 11., top, 222., 23.));
            g.txt(x + 19., top + 4., 12., WHITE, NORMAL, spec.title);
            if loss == 100 {
                let result = if spec.thrust > 0. {
                    "OFFLINE"
                } else if part == klone::craft::Part::Gear {
                    "COLLAPSED"
                } else {
                    "CRUSHED"
                };
                g.right(x + 224., top + 4., 12., RED, MONO, result);
            } else if spec.thrust > 0. {
                g.right(
                    x + 224.,
                    top + 4.,
                    12.,
                    AMBER,
                    MONO,
                    format_args!("-{loss}% THRUST"),
                );
            } else {
                g.right(
                    x + 224.,
                    top + 4.,
                    12.,
                    AMBER,
                    MONO,
                    format_args!("{loss}%"),
                );
            }
        }
    }

    fn attitude(&mut self, g: &mut Canvas, enabled: bool) {
        let f = &mut self.sim;
        let (x, y) = (g.w - 244., g.h - 256.);
        panel(g, rect(x, y - 57., 252., 179.));
        well(g, rect(x + 11., y - 50., 222., 25.));
        let heat = f.heat_damage();
        g.txt(x + 19., y - 44., 10., SILVER, BOLD, "HOTTEST PART");
        g.right(
            x + 224.,
            y - 46.,
            13.,
            if heat > 0. { AMBER } else { MINT },
            MONO,
            format_args!("{:.0} K", f.hottest_kelvin()),
        );
        if heat > 0. {
            g.fill(rect(x + 12., y - 29., 220. * heat as f32, 3.), RED);
        }
        well(g, rect(x + 11., y - 23., 222., 25.));
        let stress = f.stress;
        let c = if stress.utilization >= 1. {
            RED
        } else if stress.utilization >= 0.8 {
            AMBER
        } else {
            MINT
        };
        g.txt(x + 19., y - 17., 10., SILVER, BOLD, "JOINT");
        if let Some(part) = stress.part {
            g.txt(x + 64., y - 18., 11., WHITE, NORMAL, part.spec().title);
        }
        g.right(
            x + 224.,
            y - 19.,
            13.,
            c,
            MONO,
            format_args!("{:.0}%", stress.utilization * 100.),
        );
        if stress.damage > 0. {
            g.fill(rect(x + 12., y - 2., 220. * stress.damage as f32, 3.), RED);
        }
        let live = matches!(f.status, Status::Pad | Status::Flying);
        let damping = live && f.sas();
        if key(g, rect(x + 151., y + 8., 82., 32.), "SAS  T", damping) && enabled {
            self.warp.cancel();
            f.set_sas(!f.sas());
        }
        let mode = if !live {
            "OFFLINE"
        } else if f.autopilot {
            "PILOT ACTIVE"
        } else {
            match f.hold() {
                Hold::Prograde => "HOLD PRO",
                Hold::Retrograde => "HOLD RET",
                Hold::Upright => "HOLD UP",
                Hold::Inertial if f.sas() => "RATE DAMPING",
                Hold::Inertial => "SAS OFF",
            }
        };
        well(g, rect(x + 11., y + 8., 136., 32.));
        lamp(g, x + 23., y + 24., if damping { LAMP } else { AMBER });
        g.txt(x + 36., y + 17., 12., WHITE, BOLD, mode);
        well(g, rect(x + 11., y + 44., 222., 68.));
        for dy in [67., 87.] {
            g.fill(rect(x + 17., y + dy, 210., 1.), 0x86c4ce39);
        }
        for (i, label) in ["TURN RATE", "DRAG", "FINS"].iter().enumerate() {
            g.txt(x + 20., y + 51. + i as f32 * 20., 11., SILVER, BOLD, label);
        }
        let rate = f.angular_velocity().len().to_degrees();
        g.right(
            x + 224.,
            y + 49.,
            14.,
            MINT,
            MONO,
            format_args!("{rate:.1} deg/s"),
        );
        g.right(
            x + 224.,
            y + 69.,
            14.,
            MINT,
            MONO,
            format_args!("{:.2} kN", f.drag() * 0.001),
        );
        if f.has_fins() {
            // Four centered tapes show signed throw; the number is the
            // largest deflection, even when opposing surfaces cancel.
            let mut peak = 0_f32;
            for (i, angle) in f.fin_angles().into_iter().enumerate() {
                let cx = x + 75. + i as f32 * 21.;
                let cy = y + 98.;
                peak = peak.max(angle.abs());
                let needle = (angle / (PI / 12.)).clamp(-1., 1.) * 7.;
                g.fill(rect(cx - 7., cy - 2., 14., 4.), METAL);
                g.fill(rect(cx - 0.5, cy - 4., 1., 8.), SILVER);
                g.fill(rect(cx + needle - 1.5, cy - 5., 3., 10.), AMBER);
            }
            g.right(
                x + 224.,
                y + 89.,
                14.,
                MINT,
                MONO,
                format_args!("{:.1} deg", peak.to_degrees()),
            );
        } else {
            g.right(x + 224., y + 91., 11., DIM, MONO, "NOT FITTED");
        }
    }
    fn readout(&mut self, g: &mut Canvas) {
        let f = &self.sim;
        let x = g.w - 244.;
        let y = g.h - 129.;
        panel(g, rect(x, y, 252., 137.));
        screw(g, x + 11., y + 12.);
        g.txt(x + 24., y + 9., 11., WHITE, BOLD, "FLIGHT COMPUTER");
        g.fill(rect(x + 145., y + 15., 64., 1.), NIGHT);
        g.fill(rect(x + 145., y + 16., 64., 1.), METAL);
        lamp(g, x + 222., y + 15., if f.autopilot { LAMP } else { AMBER });
        well(g, rect(x + 11., y + 29., 222., 43.));
        let status = if self.warp == Warp::AtNode {
            "Node reached"
        } else if self.paused {
            "Flight paused"
        } else if matches!(self.warp, Warp::ToNode(_)) {
            "Warp to node"
        } else if f.grounded() && matches!(f.status, Status::Pad | Status::Flying) {
            "On the pad"
        } else {
            f.guidance()
        };
        g.center(x + 122., y + 40., 16., MINT, MONO, status);
        let action = rect(x + 11., y + 79., 222., 38.);
        if self.paused {
            if key(g, action, "RESUME    P", true) {
                self.toggle_pause();
            }
            return;
        }
        let hint = if self.warp == Warp::AtNode {
            "Paused     P or Space to resume"
        } else if matches!(self.warp, Warp::ToNode(_)) {
            "SPACE   Cancel warp"
        } else if f.status == Status::Landed {
            match (f.stages().len() > 1, f.gear() != Gear::Missing) {
                (true, true) => "Space   Stage     G   Gear",
                (true, false) => "Space   Stage     , / .   Warp",
                (false, true) => "Warp   , / .     G   Gear",
                (false, false) => "Warp   , / .     R   Retry",
            }
        } else if f.status == Status::Crashed {
            "R   Retry        B   Assembly"
        } else if f.status == Status::Pad {
            "SPACE   Ignite"
        } else if f.grounded() && f.stages().len() > 1 {
            "SPACE   Separate"
        } else if f.autopilot && self.warp.index() < WARP.len() - 1 {
            "Time warp    ,  slower    .  faster"
        } else if f.autopilot {
            "H   Take control"
        } else {
            "W/S  Pitch   A/D  Yaw   Q/E  Roll"
        };
        g.center(x + 122., y + 79., 12., WHITE, BOLD, hint);
        g.center(
            x + 122.,
            y + 101.,
            11.,
            SILVER,
            NORMAL,
            if self.warp == Warp::AtNode {
                "Blue diamond    Maneuver direction"
            } else {
                "Drag  Orbit     Scroll  Zoom     C  Reset"
            },
        );
    }
    fn overlay(&mut self, g: &mut Canvas) -> Action {
        let f = &self.sim;
        if self.hud.help {
            let r = HELP;
            panel(g, r);
            screw(g, r.right() - 18., r.y + 20.);
            well(g, rect(r.x + 8., r.y + 35., r.w - 16., r.h - 43.));
            g.txt(r.x + 18., r.y + 12., 14., WHITE, BOLD, "FLIGHT CONTROLS");
            for (i, (key, name)) in [
                ("Space", "Ignite / separate"),
                ("W S    A D    Q E", "Pitch / yaw / roll"),
                ("Shift / Ctrl", "Throttle up / down"),
                ("Z / X", "Full / cut thrust"),
                ("H / G", "Pilot / gear"),
                ("T", "Toggle SAS rate damping"),
                (", / .", "Warp down / up"),
                ("M / P", "Map / pause"),
                ("R / B", "Retry / assembly"),
                ("V", "Cycle flight camera"),
                ("Drag / C", "Orbit / reset view"),
                ("Scroll", "Zoom"),
                ("Speed display", "Change reference"),
                ("PRO / RET / UP", "Direction hold"),
                ("Click path", "Add maneuver in map"),
                ("Right-click node", "Shift orbit / delete"),
                ("Blue diamond", "Maneuver direction"),
            ]
            .iter()
            .enumerate()
            {
                let y = r.y + 42. + i as f32 * 23.;
                if i % 2 != 0 {
                    g.fill(rect(r.x + 12., y - 4., r.w - 24., 23.), 0xa8d7e911);
                }
                g.txt(r.x + 16., y, 12., MINT, MONO, key);
                g.right(r.right() - 16., y, 12., WHITE, NORMAL, name);
            }
            return Action::Stay;
        }
        // Leave the chart unobstructed for planning while the clock is held.
        if self.paused() && (self.view == View::Map || self.warp == Warp::AtNode) {
            return Action::Stay;
        }
        // Touchdown leaves the flight deck live. Reserve the retry and
        // assembly dialog for a pause or an actual loss of the vehicle.
        if !self.paused && f.status == Status::Landed {
            let powered = f.stages().last().unwrap().available_thrust() > 0.;
            let width = if powered { 426. } else { 278. };
            let r = rect((g.w - width) * 0.5, 88., width, 61.);
            panel(g, r);
            let x = r.x + 139.;
            let place = if f.body == Body::Lune { "Lune" } else { "Vale" };
            g.center(
                x,
                r.y + 8.,
                17.,
                MINT,
                BOLD,
                format_args!("Touchdown on {place}"),
            );
            g.center(
                x,
                r.y + 34.,
                12.,
                WHITE,
                MONO,
                format_args!("{:.2} m/s   /   Peak {:.2} g", f.touchdown_speed, f.peak_g),
            );
            if powered
                && key(
                    g,
                    rect(r.right() - 148., r.y + 11., 136., 39.),
                    "FULL THRUST  Z",
                    true,
                )
            {
                self.sim.set_throttle(1.);
            }
            return Action::Stay;
        }
        let (title, c) = if self.paused {
            ("Flight paused", WHITE)
        } else if f.status == Status::Crashed {
            (
                if f.stress.damage >= 1. {
                    "Structural failure"
                } else if f.heat_damage() >= 1. {
                    "Thermal failure"
                } else {
                    "Vehicle destroyed"
                },
                RED,
            )
        } else {
            return Action::Stay;
        };
        let r = rect(g.w * 0.5 - 230., 90., 460., 116.);
        panel(g, r);
        g.center(r.cx(), r.y + 9., 20., c, BOLD, title);
        if self.paused {
            g.center(
                r.cx(),
                r.y + 39.,
                13.,
                WHITE,
                NORMAL,
                "Continue flight or return to the assembly bay.",
            );
        } else {
            let (label, speed) = if f.stress.damage >= 1. {
                (
                    f.stress.part.map_or("Joint", |p| p.spec().title),
                    f.surface_velocity().len(),
                )
            } else if f.heat_damage() >= 1. {
                ("Surface speed", f.surface_velocity().len())
            } else {
                (
                    f.worst_impact().map_or("Impact", |(p, _)| p.spec().title),
                    f.touchdown_speed,
                )
            };
            g.center(
                r.cx(),
                r.y + 39.,
                13.,
                WHITE,
                NORMAL,
                format_args!(
                    "{label}   {speed:.2} m/s     /     Peak load {:.2} g",
                    f.peak_g
                ),
            );
        }
        let w = 204.;
        if key(g, rect(r.x + 20., r.y + 66., w, 36.), "ASSEMBLY", false) {
            return Action::Revert;
        }
        if key(
            g,
            rect(r.right() - 20. - w, r.y + 66., w, 36.),
            if self.paused { "RESUME" } else { "RETRY" },
            true,
        ) {
            if self.paused {
                self.paused = false;
            } else {
                return Action::Retry;
            }
        }
        Action::Stay
    }
    pub(super) fn draw_instruments(&mut self, g: &mut Canvas, editor: &Editor) -> Action {
        let enabled = !self.paused() && matches!(self.sim.status, Status::Pad | Status::Flying);
        self.clock(g);
        self.altimeter(g);
        self.stages(
            g,
            editor,
            enabled || (!self.paused() && self.sim.status == Status::Landed),
        );
        self.navball(g, enabled);
        if self.view == View::Pilot {
            self.camera_panel(g);
            self.impact_panel(g, editor);
            self.attitude(g, enabled);
        }
        self.readout(g);
        if let Action::Revert = self.toolbar(g) {
            return Action::Revert;
        }
        self.overlay(g)
    }
}
