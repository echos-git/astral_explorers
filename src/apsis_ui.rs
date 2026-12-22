//! The marker, its label and the matching instrument row share a hit target.
use super::*;

pub(super) struct Pair {
    pub points: [Option<(Point, Sample)>; 2],
    pub color: Color,
    pub primary: bool,
    pub stationary: bool,
    pub compact: bool,
}

pub(super) fn draw(
    g: &mut Canvas,
    area: Rect,
    tags: &mut Tags,
    sets: &[Pair],
    now: f64,
    ship: Option<Point>,
    allow_hover: bool,
) -> Option<(Sample, Color)> {
    let mut hover = None;
    let mut best = f32::INFINITY;
    for (index, pair) in sets.iter().enumerate() {
        let color = pair.color;
        for (i, point) in pair.points.into_iter().enumerate() {
            let Some((p, event)) = point else { continue };
            // A tangential burn can be the periapsis of both the incoming
            // and outgoing conics. Give their shared point one label and
            // prefer the pair that can show a complete apsidal line.
            if color == PLAN
                && sets.iter().enumerate().any(|(j, other)| {
                    let preferred = match (pair.points[1 - i], other.points[1 - i]) {
                        (Some(_), None) => false,
                        (None, Some(_)) => true,
                        _ => j < index,
                    };
                    preferred
                        && other.color == color
                        && other.points[i].is_some_and(|(q, s)| {
                            s.body == event.body
                                && distance_sq(q, p) < 1.
                                && (s.local() - event.local()).len() < 10.
                        })
                })
            {
                continue;
            }
            let row = apsis_row(g.w, i);
            // At system scale the ship can cover the entire parking orbit.
            // The matching instrument row still reveals the event on demand.
            if pair.compact && !(pair.primary && g.over(row)) {
                continue;
            }
            let near_ship = ship.is_some_and(|s| distance_sq(s, p) < 18. * 18.);
            // Keep labels in the same place as the spacecraft flies past. Its
            // symbol fits inside the larger ring when both points coincide.
            if near_ship {
                g.ring(p.0, p.1, 17., 1.6, color);
            } else {
                let (x, y) = p;
                let sign = if i == 0 { 1. } else { -1. };
                g.circle(x, y, 7., DARK);
                g.triangle(
                    (x, y - sign * 6.),
                    (x - 5., y + sign * 4.),
                    (x + 5., y + sign * 4.),
                    color,
                );
            }
            let captions = if color == TARGET {
                ["Tgt Ap", "Tgt Pe"]
            } else {
                ["Ap", "Pe"]
            };
            let label = tags.callout(g, area, p, captions[i], color);
            if !allow_hover {
                continue;
            }
            let distance = distance_sq(p, (g.mx, g.my));
            let score = if pair.primary && g.over(row) {
                -2.
            } else if label.is_some_and(|r| g.over(r.inset(-4.))) {
                -1.
            } else if distance <= 19. * 19. && !g.over(map_panel(g.w)) {
                distance
            } else {
                continue;
            };
            if score < best {
                best = score;
                hover = Some((i, p, event, row, near_ship, pair));
            }
        }
    }
    let (i, p, event, row, near_ship, pair) = hover?;
    // Only a stationary primary lies on the line joining both epochs.
    if pair.stationary
        && let [Some((a, _)), Some((b, _))] = pair.points
    {
        apsidal_line(g, tags, a, b);
    }
    g.ring(p.0, p.1, if near_ship { 21. } else { 10. }, 1.6, WHITE);

    // Leave room for either orientation of the leader and keep the readout
    // anchored to its source as the pointer moves between marker and label.
    let (w, h) = (182., 78.);
    // Prefer the outer side of the orbit so the primary stays in view.
    let clearance = if tags.used.iter().any(|r| r.has(p.0, p.1)) {
        98.
    } else {
        57.
    };
    let left = p.0 - w - clearance;
    let right = p.0 + clearance;
    let (x, y) = if g.over(row) {
        (area.right() - w - 5., row.cy())
    } else if left < area.x || p.0 >= area.cx() && right + w <= area.right() {
        (right, p.1)
    } else {
        (left, p.1)
    };
    let r = rect(
        x.clamp(area.x, area.right() - w),
        (y - 0.5 * h).clamp(area.y, area.bottom() - h),
        w,
        h,
    );
    tags.reserve(r.inset(-4.));
    panel(g, r);
    let (left, right) = (r.x + 14., r.right() - 14.);
    g.txt(
        left,
        r.y + 7.,
        12.,
        WHITE,
        BOLD,
        ["APOAPSIS", "PERIAPSIS"][i],
    );
    g.right(
        right,
        r.y + 7.,
        11.,
        MUTED,
        MONO,
        if event.body == Body::Vale {
            "VALE"
        } else {
            "LUNE"
        },
    );
    well(g, rect(r.x + 7., r.y + 25., w - 14., 46.));
    let altitude = event.local_radius() - event.body.radius();
    let (value, unit, precision) = if altitude < 1000. {
        (altitude, "m", 1)
    } else {
        (altitude / 1000., "km", 3)
    };
    g.right(
        right,
        r.y + 27.,
        18.,
        pair.color,
        MONO,
        format_args!("{value:.precision$} {unit}"),
    );
    let eta = (event.time - now).max(0.).ceil() as u64;
    g.right(
        right,
        r.y + 50.,
        13.,
        GOLD,
        MONO,
        format_args!("T- {:02}:{:02}:{:02}", eta / 3600, eta / 60 % 60, eta % 60),
    );
    Some((event, pair.color))
}

fn apsidal_line(g: &mut Canvas, tags: &Tags, a: Point, b: Point) {
    // Perspective preserves collinearity but not the midpoint. Interpolate
    // between the actual projected apsides, leaving both markers unobscured.
    let (x, y) = (f64::from(a.0), f64::from(a.1));
    let (dx, dy) = (f64::from(b.0) - x, f64::from(b.1) - y);
    let length = dx.hypot(dy);
    if length < 22. {
        return;
    }
    let (u, v) = (dx / length, dy / length);
    let point = |d| ((x + u * d) as f32, (y + v * d) as f32);

    // An endpoint can be far beyond the camera edge. Bound dash count by
    // the screen diagonal even when the map is magnified.
    let (cx, cy) = (f64::from(g.w) * 0.5, f64::from(g.h) * 0.5);
    let center = (cx - x) * u + (cy - y) * v;
    let half = cx.hypot(cy);
    let start = (center - half).max(11.);
    let end = (center + half).min(length - 11.);
    for i in 0..((end - start) / 12.).ceil() as i32 {
        let d = start + f64::from(i) * 12.;
        let mid = point(d + 3.5);
        if !tags.used.iter().any(|r| r.has(mid.0, mid.1)) {
            g.line(point(d), point((d + 7.).min(end)), 1., alpha(GOLD, 162));
        }
    }
}

#[test]
fn compact_readout_rows_reveal_their_own_apsides_at_both_ui_limits() {
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };
    let mut flight = Flight::try_new(&astral_explorers::craft::Craft::default()).unwrap();
    flight.set_autopilot(true);
    flight.launch();
    flight.step(540.);
    let mut chart = Chart::default();
    let mut frame = Frame::default();
    for scale in [UiScale::MIN, UiScale::MAX] {
        for (i, name) in ["APOAPSIS", "PERIAPSIS"].into_iter().enumerate() {
            let mut input = test_input();
            let r = apsis_row(input.width / scale.factor(), i);
            input.mx = r.cx() * scale.factor();
            input.my = r.cy() * scale.factor();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            chart.draw(&mut g, &flight, false);
            assert!(
                g.f.texts[..g.text_count]
                    .iter()
                    .any(|label| label.text == name)
            );
        }
    }
}
