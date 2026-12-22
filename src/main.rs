//! Klone • first playable lunar expedition
mod chart;
mod clouds;
mod draw;
mod editor;
mod frame_stats;
mod landscape;
mod mission;
mod model;
mod platform;
mod spatial;
mod vehicle;

use draw::Canvas;
use editor::Editor;
use klone::flight::Status;
use mission::{Action, Mission, View};
use platform::{Frame, Input};

#[derive(Default)]
struct Game {
    editor: Editor,
    flight: Option<Mission>,
    frame_stats: Option<frame_stats::FrameStats>,
    clouds: clouds::CloudQuality,
    elapsed: f32,
    realtime: bool,
}
impl Game {
    fn launch(&mut self) {
        match Mission::new(&self.editor) {
            Ok(mut f) => {
                if self.realtime {
                    f.start_live();
                }
                self.flight = Some(f);
                // Keep the preference, but don't count time spent in assembly.
                if self.frame_stats.is_some() {
                    self.frame_stats = Some(frame_stats::FrameStats::new());
                }
            }
            Err(why) => {
                self.editor.notify(why);
                self.flight = None
            }
        }
    }
    fn render(&mut self, input: &Input, frame: &mut Frame) {
        if input.focus_lost {
            if let Some(mission) = &mut self.flight {
                mission.release_controls();
            }
            frame.active_labels = 0;
            return;
        }
        self.elapsed += input.dt.clamp(0., 0.1);
        let mut c = Canvas::new(frame, input);
        if let Some(mission) = &mut self.flight {
            if let Some(stats) = &mut self.frame_stats {
                stats.sample(std::time::Instant::now());
            }
            let action = mission.draw(
                &mut c,
                &self.editor,
                self.elapsed,
                &mut self.frame_stats,
                &mut self.clouds,
            );
            // The menu always draws the pilot view, even when opened from the map.
            // A view change in the toolbar takes effect on the following frame.
            let slot = if c.f.scene[2] == 2. { 30 } else { 18 };
            c.f.scene[slot] = self.clouds as u8 as f32;
            if let Some(stats) = &self.frame_stats {
                stats.draw(&mut c);
            }
            match action {
                Action::Stay => {}
                Action::Revert => self.flight = None,
                Action::Retry => self.launch(),
            }
        } else if self.editor.draw(&mut c, self.elapsed) {
            self.launch();
        }
        // Keep unused text buffers for the next screen transition.
        c.f.active_labels = c.text_count;
    }
}

fn seconds(arg: Option<String>, default: f64) -> Result<f64, &'static str> {
    let Some(value) = arg else { return Ok(default) };
    value
        .parse::<f64>()
        .ok()
        .filter(|v| (0.0..=86_400.).contains(v))
        .ok_or("Expected simulation seconds from 0 to 86400")
}

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args().skip(1);
    let mut game = Game::default();
    let mode = args.next();
    if matches!(mode.as_deref(), None | Some("--capture")) {
        game.clouds = clouds::CloudQuality::startup()?;
    }
    match mode.as_deref() {
        None => {
            game.realtime = true;
            platform::run("Klone Space Program", 1440, 900, move |i, f| {
                game.render(i, f)
            })
        }
        Some("--mission") => {
            let seconds = seconds(args.next(), 60_000.)?;
            game.launch();
            let m = game.flight.as_mut().expect("valid reference craft");
            m.run.sim.launch();
            let mut last = (m.run.sim.body, m.run.sim.stages().len());
            while m.run.sim.time < seconds && m.run.sim.status == Status::Flying {
                m.advance(0.125);
                if (m.run.sim.body, m.run.sim.stages().len()) != last {
                    println!(
                        "T+{:.1}   {:?}   {} stages   {:.0} m altitude",
                        m.run.sim.time,
                        m.run.sim.body,
                        m.run.sim.stages().len(),
                        m.run.sim.altitude()
                    );
                    last = (m.run.sim.body, m.run.sim.stages().len());
                }
            }
            let sim = &m.run.sim;
            println!(
                "T+{:.1}   {:?}   {:?}   altitude {:.1} m   fuel {:.1}%   {:.0} m/s remaining",
                sim.time,
                sim.body,
                sim.status,
                sim.altitude(),
                sim.fuel_fraction() * 100.,
                sim.delta_v()
            );
            if sim.status != Status::Landed || sim.body != klone::flight::Body::Lune {
                std::process::exit(1)
            }
            println!(
                "Surface contact {:.2} m/s   peak load {:.2} g",
                sim.touchdown_speed, sim.peak_g
            );
        }
        Some("--capture") => {
            let path = args.next().ok_or("--capture requires a PNG path")?;
            let mode = args.next().unwrap_or_default();
            if mode == "track" {
                use klone::flight::road::{Input as Driver, Pedal, Road, TICK};
                let time = seconds(args.next(), 0.)?;
                if time > 120. {
                    return Err("Expected up to two minutes of driving");
                }
                let lane = match args.next().as_deref() {
                    None | Some("steps") => 0.,
                    Some("ramp") => 7.,
                    Some("slick") => -7.,
                    _ => return Err("Expected steps, ramp or slick"),
                };
                let mut run = Road::new(lane);
                for _ in 0..(time / TICK).round() as usize {
                    run.tick(Driver {
                        pedal: Pedal::Forward,
                        steering: 0,
                    })
                    .map_err(|_| "Unresolved wheel contact")?;
                }
                let data = run.view();
                let mut camera = spatial::TrackCamera::default();
                let quality = game.clouds;
                return platform::screenshot(&path, 1440, 900, move |i, f| {
                    let mut c = Canvas::new(f, i);
                    camera.draw(&mut c, &data, false);
                    c.f.scene[18] = quality as u8 as f32;
                    c.f.active_labels = c.text_count;
                })
                .then_some(())
                .ok_or("Could not draw the proving ground");
            }
            if !matches!(
                mode.as_str(),
                "" | "bay" | "pad" | "flight" | "map" | "entry"
            ) {
                return Err("Unknown view. Use bay, pad, flight, entry, track or map");
            }
            if mode == "bay"
                && let Some(option) = args.next()
            {
                match option.as_str() {
                    "--welds" | "--loads" => {
                        let mut craft = klone::craft::Craft::decode(include_str!(
                            "../examples/weld-yard.craft"
                        ))?;
                        if option == "--loads" {
                            let seams = craft
                                .weld_sites()
                                .into_iter()
                                .filter(|s| !s.blocked)
                                .map(|s| s.slots)
                                .collect();
                            craft = craft.with_welds(seams)?;
                            game.editor.show_loads();
                        }
                        game.editor.report = craft.check();
                        game.editor.craft = craft;
                        if option == "--welds" {
                            game.editor.open_welds();
                        }
                    }
                    _ => return Err("Expected --welds or --loads"),
                }
            }
            if mode == "entry" {
                let craft = klone::craft::Craft::decode("KSP5 0 Aa")?;
                game.editor.report = craft.check();
                game.editor.craft = craft;
            }
            if !mode.is_empty() && mode != "bay" {
                game.launch();
                let m = game.flight.as_mut().expect("valid reference craft");
                if mode == "map" {
                    m.view = View::Map
                }
                if mode != "pad" {
                    m.run.sim.launch();
                    let returning = mode == "entry";
                    if returning {
                        use klone::flight::{VALE_RADIUS, Vec3};
                        let f = &mut m.run.sim;
                        f.set_autopilot(false);
                        f.set_throttle(0.);
                        f.pos = Vec3::Y * (VALE_RADIUS + 65_000.);
                        f.vel = f.body.surface_velocity(f.pos) + Vec3::new(3600., -1250., 0.);
                    }
                    let stop = seconds(args.next(), if returning { 52. } else { 115. })?;
                    while m.run.sim.time < stop && m.run.sim.status == Status::Flying {
                        m.advance(0.125);
                    }
                }
            }
            // Reproduce camera views and planning controls without a window.
            let mut cursor = None;
            let mut right_click = false;
            let mut args = args.peekable();
            if matches!(mode.as_str(), "flight" | "entry" | "map" | "pad") {
                let number = |s: String| {
                    s.parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or("Expected a finite number")
                };
                if mode == "map"
                    && let Some(angle) = args.next_if(|s| !s.starts_with("--"))
                {
                    let angle = number(angle)?;
                    let tilt = number(args.next().ok_or("Missing tilt in degrees")?)?;
                    let zoom = number(args.next().ok_or("Missing zoom factor")?)?;
                    game.flight
                        .as_mut()
                        .unwrap()
                        .chart
                        .camera
                        .set_view(angle, tilt, zoom);
                    if let Some(x) = args.next_if(|s| !s.starts_with("--")) {
                        cursor = Some((
                            number(x)? as f32,
                            number(args.next().ok_or("Missing cursor Y")?)? as f32,
                        ));
                    }
                }
                while let Some(flag) = args.next() {
                    if flag == "--camera" && mode != "map" {
                        let name = args.next().ok_or("Missing camera mode")?;
                        let zoom = number(args.next().ok_or("Missing camera zoom factor")?)?;
                        game.flight.as_mut().unwrap().camera.set_view(&name, zoom)?;
                        continue;
                    }
                    if flag == "--right-click" && cursor.is_some() {
                        right_click = true;
                        continue;
                    }
                    if flag == "--focus-node" && mode == "map" {
                        game.flight.as_mut().unwrap().chart.focus_node();
                        continue;
                    }
                    if flag != "--node" {
                        return Err("Expected --node followed by time and three velocity changes");
                    }
                    let mut field = || number(args.next().ok_or("Missing maneuver value")?);
                    let node = klone::flight::Maneuver {
                        time: field()?,
                        prograde: field()?,
                        normal: field()?,
                        radial: field()?,
                    };
                    let flight = game.flight.as_mut().unwrap();
                    if node.time < flight.run.sim.time
                        || [node.prograde, node.normal, node.radial]
                            .iter()
                            .any(|v| v.abs() > 10_000.)
                    {
                        return Err("Maneuver outside planning range");
                    }
                    flight.chart.add_node(node);
                }
            }
            // A live presentation profile starts the worker on the first
            // drawable, after shader compilation and scene setup.
            let profile_live = std::env::var_os("KLONE_PROFILE").is_some()
                && std::env::var("KLONE_PRESENT").is_ok_and(|s| s == "uncapped");
            let mut timing = None;
            if !platform::screenshot(&path, 1440, 900, |i, f| {
                if profile_live
                    && timing.is_none()
                    && let Some(flight) = &mut game.flight
                {
                    timing = Some((std::time::Instant::now(), flight.run.sim.time));
                    flight.start_live();
                }
                let mut input = i.clone();
                if let Some((x, y)) = cursor {
                    input.mx = x;
                    input.my = y;
                    input.right_pressed = right_click;
                }
                game.render(&input, f)
            }) {
                return Err("Failed to render or write image");
            }
            if let Some((start, initial)) = timing
                && let Some(flight) = &mut game.flight
            {
                let (steps, elapsed) = flight.profile_ticks();
                eprintln!(
                    "Live clock   {:.3} s wall   {steps} physics ticks   {:.3} s mission   {:.3} ms total step time",
                    start.elapsed().as_secs_f64(),
                    flight.run.sim.time - initial,
                    elapsed.as_secs_f64() * 1e3
                );
            }
        }
        _ => {
            eprintln!(
                "Usage: klone [--mission | --capture PATH [bay [--welds|--loads]|pad|flight|entry|map] [SECONDS] [MAP_AZIMUTH TILT ZOOM [X Y [--right-click]] | --camera MODE ZOOM] [--node MET PROGRADE NORMAL RADIAL]... [--focus-node]]"
            );
            std::process::exit(2)
        }
    }
    Ok(())
}
