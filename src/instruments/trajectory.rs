//! The same coast and selected maneuver as the map. Only an actual event
//! on the current patch gets a time next to its osculating altitude.
use super::*;
use flight::{Flight, Maneuver, Sample};
use std::fmt;

struct Clock(f64);
impl fmt::Display for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = self.0.abs().ceil() as u64;
        if t >= 360_000 {
            write!(f, "{}d {:02}h", t / 86400, t / 3600 % 24)
        } else {
            write!(f, "{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
        }
    }
}

// Tenths of a second matter on short burns. Round once before
// splitting minutes and seconds so a carry never reads 00:60.0.
struct BurnClock(f64);
impl fmt::Display for BurnClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ticks = (self.0.abs() * 10.).round() as u64;
        if ticks < 36_000 {
            write!(
                f,
                "{:02}:{:02}.{}",
                ticks / 600,
                ticks / 10 % 60,
                ticks % 10
            )
        } else {
            Clock(self.0).fmt(f)
        }
    }
}

struct Altitude(Option<f64>);
impl fmt::Display for Altitude {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            None => write!(f, "Unbound"),
            Some(m) if m.abs() < 1e3 => write!(f, "{m:.0} m"),
            Some(m) if m.abs() < 1e8 => write!(f, "{:.1} km", m / 1e3),
            Some(m) => write!(f, "{:.2} Mm", m / 1e6),
        }
    }
}

const CYAN: Color = 0x54efffff;
const VIOLET: Color = 0xc6a0ffff;

fn apsis(g: &mut Canvas, y: f32, apo: bool, altitude: Option<f64>, eta: Option<f64>) {
    let color = if altitude.is_some_and(|m| m < 0.) {
        RED
    } else {
        CYAN
    };
    let sign = if apo { 1. } else { -1. };
    let cy = y + 20.;
    g.triangle(
        (24., cy - sign * 5.),
        (19., cy + sign * 4.),
        (29., cy + sign * 4.),
        color,
    );
    g.txt(
        37.,
        y + 5.,
        11.,
        SILVER,
        BOLD,
        if apo { "APOAPSIS" } else { "PERIAPSIS" },
    );
    if let Some(seconds) = eta {
        g.txt(
            37.,
            y + 20.,
            12.,
            MINT,
            MONO,
            format_args!("T- {}", Clock(seconds)),
        );
    } else {
        g.txt(37., y + 20., 12., DIM, MONO, "--:--:--");
    }
    g.right(238., y + 9., 17., color, MONO, Altitude(altitude));
}

fn event(g: &mut Canvas, y: f32, label: &str, color: Color, seconds: f64) {
    well(g, rect(10., y, 239., 31.));
    lamp(g, 24., y + 15., color);
    g.txt(37., y + 9., 11., color, BOLD, label);
    g.right(
        238.,
        y + 6.,
        14.,
        color,
        MONO,
        format_args!("T- {}", Clock(seconds)),
    );
}

// Ideal constant full thrust using the current stage and available fuel. The
// map impulse is instantaneous. A real burn needs a lead on the node.
fn burn_time(f: &Flight, dv: f64) -> Option<f64> {
    let stage = f.stages().last()?;
    let exhaust = stage.isp * flight::G0;
    let thrust = stage.available_thrust();
    if thrust <= 0. || exhaust <= 0. {
        return None;
    }
    let propellant = -f.mass() * (-dv / exhaust).exp_m1();
    (propellant <= stage.fuel).then_some(propellant * exhaust / thrust)
}

impl Mission {
    pub(super) fn trajectory(&self, g: &mut Canvas) {
        let f = &self.sim;
        if let Some((index, node)) = self.chart.selected_node() {
            self.maneuver(g, index, node);
        }
        // Glyphs are submitted on top of every panel, including help.
        if self.hud.help {
            return;
        }
        let coast = self.chart.coast();
        let apsides = coast.patches[0].apsides;
        let next_body = coast
            .patches
            .get(1)
            .map(|patch| coast.samples[patch.samples.start]);
        let orbit = f.orbit();
        let y = 107.;
        let rows = u8::from(next_body.is_some()) + u8::from(coast.impact.is_some());
        panel(g, rect(-7., y, 267., 157. + 34. * f32::from(rows)));
        screw(g, 17., y + 16.);
        g.txt(31., y + 9., 12., WHITE, BOLD, "TRAJECTORY");
        g.right(
            237.,
            y + 9.,
            11.,
            AMBER,
            MONO,
            if f.body == Body::Vale {
                "VALE / COAST"
            } else {
                "LUNE / COAST"
            },
        );
        well(g, rect(10., y + 30., 239., 86.));
        g.fill(rect(18., y + 72., 221., 1.), 0x86c4ce39);
        let eta = |s: Sample| (s.time - f.time).max(0.);
        apsis(g, y + 32., true, orbit.apoapsis, apsides.apo.map(eta));
        apsis(
            g,
            y + 74.,
            false,
            Some(orbit.periapsis),
            apsides.peri.map(eta),
        );
        well(g, rect(10., y + 118., 239., 29.));
        g.txt(19., y + 126., 10., SILVER, BOLD, "INC");
        g.right(
            99.,
            y + 125.,
            12.,
            MINT,
            MONO,
            format_args!("{:.1} deg", orbit.inclination),
        );
        g.txt(118., y + 126., 10., SILVER, BOLD, "PERIOD");
        if let Some(t) = orbit.period {
            g.right(238., y + 125., 12., MINT, MONO, Clock(t.round()));
        } else {
            g.right(238., y + 125., 12., DIM, MONO, "--");
        }
        let mut row = y + 150.;
        if let Some(s) = next_body {
            let label = if s.body == Body::Lune {
                "LUNE ENTRY"
            } else {
                "LUNE EXIT"
            };
            event(g, row, label, VIOLET, eta(s));
            row += 34.;
        }
        if let Some(s) = coast.impact {
            let label = if s.body == Body::Lune {
                "LUNE IMPACT"
            } else {
                "VALE IMPACT"
            };
            event(g, row, label, RED, eta(s));
        }
    }

    fn maneuver(&self, g: &mut Canvas, index: usize, node: Maneuver) {
        let remaining = node.time - self.sim.time;
        let dv = node.magnitude();
        let r = rect(g.w * 0.5 + 242., g.h - 195., 173., 133.);
        let x = r.x + 15.;
        let right = r.right() - 15.;
        let y = r.y;
        panel(g, r);
        lamp(g, x + 1., y + 15., BLUE);
        g.txt(
            x + 14.,
            y + 8.,
            11.,
            WHITE,
            BOLD,
            format_args!("MANEUVER {}", index + 1),
        );
        well(g, rect(x - 7., y + 27., r.w - 16., 55.));
        let sign = if remaining >= 0. { '-' } else { '+' };
        g.center(
            r.cx(),
            y + 30.,
            18.,
            if remaining >= 0. { BLUE } else { AMBER },
            MONO,
            format_args!("T{sign} {}", BurnClock(remaining)),
        );
        g.center(
            r.cx(),
            y + 55.,
            15.,
            WHITE,
            MONO,
            format_args!("{dv:.1} m/s"),
        );
        if self.chart.target().is_none() && remaining >= 0. {
            g.center(r.cx(), y + 98., 12., AMBER, BOLD, "OUTSIDE FORECAST");
        } else if dv < 1e-6 {
            g.center(r.cx(), y + 98., 12., SILVER, BOLD, "TIME MARKER");
        } else if let Some(seconds) = burn_time(&self.sim, dv) {
            g.txt(x, y + 89., 10., SILVER, BOLD, "EST. BURN");
            g.right(
                right,
                y + 86.,
                14.,
                MINT,
                MONO,
                format_args!("{seconds:.1} s"),
            );
            let lead = remaining - 0.5 * seconds;
            g.txt(
                x,
                y + 110.,
                10.,
                SILVER,
                BOLD,
                if lead >= 0. { "START IN" } else { "LATE BY" },
            );
            g.right(
                right,
                y + 107.,
                14.,
                if lead > 5. { MINT } else { AMBER },
                MONO,
                BurnClock(lead),
            );
        } else {
            g.center(r.cx(), y + 98., 12., AMBER, BOLD, "STAGE LIMIT");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};

    fn render(m: &mut Mission, editor: &Editor) -> Vec<String> {
        let mut frame = Frame::default();
        let mut input = test_input();
        input.dt = 0.;
        m.draw(&mut Canvas::new(&mut frame, &input), editor, 0.);
        frame.texts.into_iter().map(|t| t.text).collect()
    }

    #[test]
    fn flight_refreshes_apsides_and_node_without_visiting_map() {
        let editor = Editor::default();
        let mut m = Mission::new(&editor).unwrap();
        assert!(!render(&mut m, &editor).iter().any(|s| s.contains("IMPACT")));
        m.sim.launch();
        m.sim.step(540.);
        let node = Maneuver {
            time: m.sim.time + 20.28,
            prograde: 75.,
            ..Default::default()
        };
        m.chart.add_node(node);
        let f = &m.sim;
        let before = (f.time, f.pos, f.vel, f.mass(), f.coast_epoch());
        let labels = render(&mut m, &editor);
        let f = &m.sim;
        assert_eq!(before, (f.time, f.pos, f.vel, f.mass(), f.coast_epoch()));
        let apsides = m.chart.coast().patches[0].apsides;
        for s in [apsides.apo.unwrap(), apsides.peri.unwrap()] {
            assert!(labels.contains(&format!("T- {}", Clock(s.time - f.time))));
        }
        assert!(labels.contains(&"T- 00:20.3".to_string()));
        assert!(labels.contains(&"START IN".to_string()));
        assert!(burn_time(f, 75.).is_some_and(|t| t > 0. && t < 10.));
        assert!(burn_time(f, 1e5).is_none());
        let target = m.chart.target().unwrap();
        assert_eq!(target.0, node.time);
        m.advance(21.);
        assert!(render(&mut m, &editor).contains(&"T+ 00:00.7".to_string()));
        assert_eq!(m.chart.target(), Some(target));
    }

    #[test]
    fn countdowns_use_reachable_events_and_recompute_during_ascent() {
        let editor = Editor::default();
        let mut m = Mission::new(&editor).unwrap();
        m.sim.launch();
        m.advance(42.);
        let ascent = render(&mut m, &editor);
        assert!(ascent.contains(&"VALE IMPACT".to_string()));
        assert!(ascent.contains(&"--:--:--".to_string()));
        m.advance(498.);
        let orbit = render(&mut m, &editor);
        assert!(!orbit.iter().any(|s| s.contains("IMPACT")));
        m.advance(960.);
        let transfer = render(&mut m, &editor);
        assert!(transfer.contains(&"LUNE ENTRY".to_string()));
        assert!(transfer.contains(&"LUNE IMPACT".to_string()));
        let eta = m.chart.coast().impact.unwrap().time - m.sim.time;
        assert!(transfer.contains(&format!("T- {}", Clock(eta))));
        m.view = View::Map;
        assert!(render(&mut m, &editor).contains(&Clock(eta).to_string()));
    }
}
