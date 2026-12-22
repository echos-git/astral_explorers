//! Maneuver editor. Freeze the screen-space axis at grab time so a change
//! in the projected orbit cannot feed back into an ongoing drag.
use super::{
    PLAN, Point,
    node_geometry::{Ball, Marker, TRAVEL},
};
use crate::draw::*;
use astral_explorers::flight::Maneuver;

pub(super) const PANEL: Rect = rect(12., 102., 228., 386.);
const COLORS: [Color; 4] = [0xb0ed62ff, 0xf592e0ff, 0x62caffff, GOLD];
const LABELS: [&str; 4] = ["PROGRADE", "NORMAL", "RADIAL OUT", "BURN TIME"];
const TIME: usize = 3;
const STEPS: [f64; 4] = [0.1, 1., 10., 100.];
const DARK: Color = 0x09111aff;

pub(super) enum Action {
    None,
    Select(usize),
    Remove,
    Warp,
    Cancel,
    Edit(Maneuver),
}

#[derive(Clone, Copy)]
enum Grip {
    Handle { direction: Point, sign: f32 },
    Value { initial: f64 },
}

#[derive(Clone, Copy)]
struct Drag {
    origin: Point,
    axis: usize,
    grip: Grip,
}

impl Drag {
    // Always project onto the positive axis. The negative cap moves outward
    // on a negative pull and must subtract from that velocity component.
    fn pixels(self, g: &Canvas) -> f32 {
        let dx = g.mx - self.origin.0;
        match self.grip {
            Grip::Handle { direction, .. } => {
                dx * direction.0 + (g.my - self.origin.1) * direction.1
            }
            Grip::Value { .. } => dx,
        }
    }
}

// Signed velocity change per real second. Leave a small neutral region
// so a click or a little pointer jitter never changes the plan.
fn pull_rate(pixels: f32) -> f64 {
    let d = f64::from((pixels.abs() - 2.).max(0.));
    f64::from(pixels.signum()) * (0.1 * d + 0.001 * d.powi(3)).min(1200.)
}

#[derive(Default)]
pub(super) struct Controls {
    step: Option<usize>,
    drag: Option<Drag>,
    handle_hot: Option<(usize, f32)>,
}

fn value(node: &mut Maneuver, axis: usize) -> &mut f64 {
    match axis {
        0 => &mut node.prograde,
        1 => &mut node.normal,
        2 => &mut node.radial,
        TIME => &mut node.time,
        _ => unreachable!(),
    }
}

// The same glyphs identify the positive handles and their numeric rows.
fn symbol(g: &mut Canvas, (x, y): Point, axis: usize, sign: f32, c: Color) {
    match axis {
        0 => {
            g.ring(x, y, 5.3, 1.7, c);
            for d in [-1., 1.] {
                g.line((x + 5. * d, y), (x + 9. * d, y), 1.6, c);
            }
            g.line((x, y - 5. * sign), (x, y - 9. * sign), 1.6, c);
            if sign > 0. {
                g.circle(x, y, 1.7, c);
            } else {
                for d in [-1., 1.] {
                    g.line((x - 3., y + 3. * d), (x + 3., y - 3. * d), 1.5, c);
                }
            }
        }
        1 => {
            let base = y + 5. * sign;
            g.line((x - 7., base), (x + 7., base), 2., c);
            for d in [-1., 1.] {
                g.line((x + 7. * d, base), (x, y - 7. * sign), 2., c);
            }
            g.circle(x, y + sign, 1.5, c);
        }
        2 => {
            g.ring(x, y, 3., 1.5, c);
            for d in [-1., 1.] {
                for e in [-1., 1.] {
                    g.line(
                        (x + d * (6. + sign * 2.), y),
                        (x + d * (6. - sign * 2.), y + e * 5.),
                        1.8,
                        c,
                    );
                }
            }
        }
        _ => {
            g.ring(x, y, 6.3, 1.5, c);
            g.line((x, y - 4.), (x, y), 1.5, c);
            g.line((x, y), (x + 3., y + 2.), 1.5, c);
        }
    }
}

fn clear_of_hud(g: &Canvas, (x, y): Point) -> bool {
    !(x > g.w - 220.
        || y < 18.
        || y < 95. && (x < 276. || (x - g.w * 0.5).abs() < 185.)
        || y > g.h - 265. && (x - g.w * 0.5).abs() < 110.
        || y > g.h - 207. && (x - g.w * 0.5).abs() < 260.
        || y > g.h - 340. && x < 190.
        || PANEL.inset(-14.).has(x, y))
}

pub(super) fn draw_hub(g: &mut Canvas, marker: &Marker<'_>, number: usize, obscured: bool) {
    let hub = marker.hub;
    hub.draw(
        marker.map,
        g,
        if !obscured && hub.contains((g.mx, g.my), 2.) {
            WHITE
        } else {
            PLAN
        },
    );
    // The text pass runs last, so suppress the number under a foreground cap.
    if !obscured {
        let size = (hub.r * 1.32).min(12.);
        g.center(hub.p.0, hub.p.1 - size * 0.64, size, DARK, MONO, number);
    }
}

struct Handle {
    ball: Ball,
    axis: usize,
    sign: f32,
    shown: bool,
}

impl Handle {
    fn draw(&self, g: &mut Canvas, marker: &Marker<'_>, hot: Option<(usize, f32)>) {
        if !self.shown {
            return;
        }
        let ball = self.ball;
        let mut color = COLORS[self.axis];
        if hot == Some((self.axis, self.sign)) {
            g.ring(ball.p.0, ball.p.1, ball.r + 1., 1.5, WHITE);
            color = mix(color, WHITE, 0.45);
        }
        ball.draw(marker.map, g, color);
        let tr = g.tr;
        g.tr = Transform::new(ball.p.0, ball.p.1, 0., ball.r / 12.);
        symbol(g, (0., 0.), self.axis, self.sign, DARK);
        g.tr = tr;
    }

    fn drag_direction(&self, hub: Ball) -> Point {
        let dx = (self.ball.p.0 - hub.p.0) * self.sign;
        let dy = (self.ball.p.1 - hub.p.1) * self.sign;
        let length = dx.hypot(dy);
        if length > 0.01 {
            (dx / length, dy / length)
        } else {
            // On a head-on axis there is no projected direction. Up pulls out.
            (0., -self.sign)
        }
    }
}

impl Controls {
    pub(super) fn reset_drag(&mut self) {
        self.drag = None;
        self.handle_hot = None;
    }

    pub(super) fn captured(&mut self, g: &Canvas) -> bool {
        self.handle_hot.take().is_some() || self.drag.is_some() || g.over(PANEL)
    }

    pub(super) fn handles(
        &mut self,
        g: &mut Canvas,
        marker: &Marker<'_>,
        number: usize,
        mut node: Maneuver,
    ) -> Action {
        let hub = marker.hub;
        let cursor = (g.mx, g.my);
        let held = self.drag.and_then(|d| match d.grip {
            Grip::Handle { sign, .. } if g.i.down && !g.i.released => {
                Some((d.axis, sign, TRAVEL * (sign * d.pixels(g) / TRAVEL).tanh()))
            }
            _ => None,
        });
        let mut caps = std::array::from_fn::<_, 6, _>(|i| {
            let axis = i / 2;
            let sign = if i % 2 == 0 { -1. } else { 1. };
            let rest = marker.cap(axis, sign, 0.);
            let travel = held
                .filter(|&(a, s, _)| (a, s) == (axis, sign))
                .map(|(_, _, t)| t);
            let ball = travel.map_or(rest, |t| marker.cap(axis, sign, t));
            Handle {
                ball,
                axis,
                sign,
                shown: clear_of_hud(g, rest.p),
            }
        });
        caps.sort_unstable_by(|a, b| b.ball.depth().total_cmp(&a.ball.depth()));

        // Pick the frontmost visible surface first. Extend the target a
        // few points only if the cursor misses every solid surface.
        let mut hot = None;
        if self.drag.is_none() && !g.over(PANEL) {
            for padding in [0., 3.] {
                let center = hub.contains(cursor, padding);
                hot = caps.iter().rev().find(|h| {
                    h.shown
                        && (!center || h.ball.depth() < hub.depth())
                        && h.ball.contains(cursor, padding)
                });
                if center || hot.is_some() {
                    break;
                }
            }
        }

        self.handle_hot = held
            .map(|(axis, sign, _)| (axis, sign))
            .or_else(|| hot.map(|h| (h.axis, h.sign)));
        for h in &caps {
            if h.shown {
                marker.shaft(g, h.ball, COLORS[h.axis]);
            }
        }
        let split = caps.partition_point(|h| h.ball.depth() >= hub.depth());
        let (back, front) = caps.split_at(split);
        for h in back {
            h.draw(g, marker, self.handle_hot);
        }
        let obscured = front
            .iter()
            .any(|h| h.shown && h.ball.contains(hub.p, hub.r * 0.58));
        draw_hub(g, marker, number, obscured);
        for h in front {
            h.draw(g, marker, self.handle_hot);
        }

        if let Some(h) = hot {
            let (axis, sign) = (h.axis, h.sign);
            if g.i.pressed {
                let direction = h.drag_direction(hub);
                self.drag = Some(Drag {
                    origin: cursor,
                    axis,
                    grip: Grip::Handle { direction, sign },
                });
            } else if g.i.scroll != 0. {
                *value(&mut node, axis) +=
                    f64::from(sign * g.i.scroll) * STEPS[self.step.unwrap_or(1)];
                return Action::Edit(node);
            }
        }
        Action::None
    }

    pub(super) fn panel(
        &mut self,
        g: &mut Canvas,
        nodes: &[Maneuver],
        selected: usize,
        now: f64,
        warping: bool,
        reachable: bool,
    ) -> Action {
        let step = self.step.unwrap_or(1);
        let mut action = Action::None;
        let mut node = nodes[selected];
        let mut rate = None;
        if let Some(drag) = self.drag {
            let amount = value(&mut node, drag.axis);
            let down = g.i.down && !g.i.released;
            let next = match drag.grip {
                // Integrate from the current component, even on frames with
                // no mouse motion or while the simulation clock is paused.
                Grip::Handle { .. } if down && reachable && self.handle_hot.is_some() => {
                    let speed = pull_rate(drag.pixels(g));
                    rate = Some(speed);
                    let dt = f64::from(g.i.dt.clamp(0., 0.1));
                    (*amount + speed * dt).clamp(-10_000., 10_000.)
                }
                Grip::Handle { .. } => {
                    self.drag = None;
                    *amount
                }
                Grip::Value { initial } => {
                    let delta = (f64::from(drag.pixels(g)) / 8.).round() * STEPS[step];
                    if !down {
                        self.drag = None;
                    }
                    if drag.axis == TIME && initial < now && delta > 0. {
                        now + delta
                    } else {
                        initial + delta
                    }
                }
            };
            if next != *amount {
                *amount = next;
                action = Action::Edit(node);
            }
        }

        let (x, y) = (PANEL.x + 11., PANEL.y);
        panel(g, PANEL);
        if nodes.len() > 1 {
            if key(g, rect(x, y + 9., 30., 27.), "<", false) {
                action = Action::Select((selected + nodes.len() - 1) % nodes.len());
            }
            if key(g, rect(x + 176., y + 9., 30., 27.), ">", false) {
                action = Action::Select((selected + 1) % nodes.len());
            }
        } else {
            screw(g, x + 5., y + 22.);
            screw(g, x + 201., y + 22.);
        }
        g.center(
            PANEL.cx(),
            y + 14.,
            13.,
            WHITE,
            BOLD,
            format_args!("MANEUVER  {} / {}", selected + 1, nodes.len()),
        );
        well(g, rect(x, y + 43., 206., 37.));
        g.txt(x + 10., y + 54., 12., MUTED, BOLD, "DELTA-V");
        g.right(
            x + 196.,
            y + 51.,
            17.,
            GOLD,
            MONO,
            format_args!("{:.1} m/s", node.magnitude()),
        );

        for (row, axis) in [TIME, 0, 1, 2].into_iter().enumerate() {
            let top = y + 86. + 52. * row as f32;
            let color = COLORS[axis];
            let value_rect = rect(x + 34., top + 19., 138., 29.);
            let handle = self.handle_hot.filter(|(i, _)| *i == axis);
            let hot =
                handle.is_some() || g.over(value_rect) || self.drag.is_some_and(|d| d.axis == axis);
            symbol(g, (x + 15., top + 9.), axis, 1., color);
            g.txt(x + 34., top + 2., 11., color, BOLD, LABELS[axis]);
            if let (Some(speed), Some(_)) = (rate, handle) {
                g.right(
                    x + 201.,
                    top + 2.,
                    11.,
                    WHITE,
                    MONO,
                    format_args!("{speed:+.1} m/s/s"),
                );
            } else {
                g.right(
                    x + 201.,
                    top + 2.,
                    11.,
                    if hot { WHITE } else { MUTED },
                    NORMAL,
                    if let Some((_, sign)) = handle {
                        if sign < 0. {
                            ["Retrograde", "Anti-normal", "Radial in"][axis]
                        } else {
                            "Pull and hold"
                        }
                    } else if hot {
                        "Drag / scroll"
                    } else if axis == TIME {
                        "h m s"
                    } else {
                        "m/s"
                    },
                );
            }
            let amount = value(&mut node, axis);
            well(g, value_rect);
            let ink = if hot { WHITE } else { color };
            if axis == TIME {
                let dt = *amount - now;
                let t = (dt.abs() * 10.).round() as u64;
                g.center(
                    value_rect.cx(),
                    value_rect.cy() - 8.5,
                    14.,
                    ink,
                    MONO,
                    format_args!(
                        "T{} {:02}:{:02}:{:02}.{}",
                        if dt >= 0. { '-' } else { '+' },
                        t / 36000,
                        t / 600 % 60,
                        t / 10 % 60,
                        t % 10
                    ),
                );
            } else {
                g.center(
                    value_rect.cx(),
                    value_rect.cy() - 9.,
                    16.,
                    ink,
                    MONO,
                    format_args!("{amount:+.1}"),
                );
            }
            let sub = key(g, rect(x, value_rect.y, 30., 29.), "-", false);
            let add = key(g, rect(x + 176., value_rect.y, 30., 29.), "+", false);
            if self.drag.is_none() {
                if g.clicked(value_rect) {
                    self.drag = Some(Drag {
                        origin: (g.mx, g.my),
                        axis,
                        grip: Grip::Value { initial: *amount },
                    });
                } else if sub || add || g.over(value_rect) && g.i.scroll != 0. {
                    let ticks = if sub {
                        -1.
                    } else if add {
                        1.
                    } else {
                        f64::from(g.i.scroll)
                    };
                    if axis == TIME && ticks > 0. {
                        *amount = amount.max(now);
                    }
                    *amount += ticks * STEPS[step];
                    action = Action::Edit(node);
                }
            }
        }
        g.txt(x + 2., y + 307., 11., MUTED, BOLD, "STEP");
        for (i, n) in STEPS.into_iter().enumerate() {
            if key(
                g,
                rect(x + 40. + i as f32 * 42., y + 300., 40., 28.),
                n,
                i == step,
            ) {
                self.step = Some(i);
            }
        }
        let warp = rect(x, y + 338., 129., 36.);
        if warping {
            if key(g, warp, "CANCEL WARP", false) {
                action = Action::Cancel;
            }
        } else if reachable && node.time > now {
            if key(g, warp, "WARP TO NODE", true) {
                action = Action::Warp;
            }
        } else {
            well(g, warp);
            g.center(
                warp.cx(),
                warp.cy() - 7.,
                12.,
                DIM,
                BOLD,
                if node.time < now {
                    "PASSED"
                } else if !reachable {
                    "OFF PATH"
                } else {
                    "AT NODE"
                },
            );
        }
        if key(g, rect(x + 133., y + 338., 73., 36.), "REMOVE", false) {
            action = Action::Remove;
        }
        action
    }
}
