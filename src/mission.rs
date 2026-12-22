use crate::{
    draw::*,
    editor::Editor,
    platform,
    spatial::{self, FlightCamera},
};
use klone::flight::{Flight, Status};
#[path = "instruments.rs"]
mod instruments;
use crate::chart::Chart;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Pilot,
    Map,
}
pub enum Action {
    Stay,
    Revert,
    Retry,
}
pub(crate) enum MapAction {
    None,
    Warp(f64),
    Cancel,
}

const WARP: [f64; 6] = [1., 4., 16., 64., 256., 1024.];

#[derive(Clone, Copy, PartialEq)]
enum Warp {
    Manual(usize),
    ToNode(f64),
    AtNode,
}
impl Warp {
    fn index(self) -> usize {
        match self {
            Self::Manual(i) => i,
            Self::ToNode(_) => WARP.len() - 1,
            Self::AtNode => 0,
        }
    }
    fn cancel(&mut self) {
        if matches!(self, Self::ToNode(_)) {
            *self = Self::Manual(0);
        }
    }
}

pub struct Mission {
    pub sim: Flight,
    pub view: View,
    warp: Warp,
    paused: bool,
    menu: bool,
    pub(crate) camera: FlightCamera,
    pub(crate) chart: Chart,
    pending_ticks: f64,
    hud: instruments::Instruments,
}
impl Mission {
    pub fn new(editor: &Editor) -> Result<Self, &'static str> {
        let mut sim = Flight::try_new(&editor.craft)?;
        sim.set_autopilot(true);
        Ok(Self {
            sim,
            view: View::Pilot,
            warp: Warp::Manual(0),
            paused: false,
            menu: false,
            camera: FlightCamera::default(),
            chart: Chart::default(),
            pending_ticks: 0.,
            hud: Default::default(),
        })
    }
    fn paused(&self) -> bool {
        self.menu || self.paused || self.warp == Warp::AtNode
    }
    fn toggle_pause(&mut self) {
        if self.warp == Warp::AtNode {
            self.warp = Warp::Manual(0);
        } else {
            self.paused = !self.paused;
        }
    }
    fn toggle_view(&mut self) {
        self.view = match self.view {
            View::Map => {
                self.chart.camera.cancel_drag();
                View::Pilot
            }
            View::Pilot => {
                self.camera.cancel_drag();
                View::Map
            }
        };
    }
    fn map_action(&mut self, action: MapAction) {
        match action {
            MapAction::Warp(time)
                if self.sim.status == Status::Flying
                    && time.is_finite()
                    && time > self.sim.time =>
            {
                // Match the engines-off forecast. This also releases the
                // mission pilot but leaves manual SAS and pointing holds intact.
                if self.sim.autopilot {
                    self.sim.set_sas(true);
                }
                self.sim.set_throttle(0.);
                self.warp = Warp::ToNode(time);
                self.paused = false;
            }
            MapAction::Cancel => self.warp.cancel(),
            _ => {}
        }
    }
    fn space(&mut self) {
        match self.warp {
            Warp::AtNode => self.toggle_pause(),
            Warp::ToNode(_) => self.warp.cancel(),
            Warp::Manual(_) if self.sim.status == Status::Pad => self.sim.launch(),
            Warp::Manual(_) => {
                self.sim.stage();
            }
        }
    }
    pub fn advance(&mut self, dt: f64) {
        if self.paused()
            || self.sim.status == Status::Pad
            || (self.sim.status == Status::Crashed && self.sim.debris().is_empty())
        {
            return;
        }
        let f = &mut self.sim;
        if f.throttle > 0. || f.autopilot {
            self.warp.cancel();
        }
        // Accumulate fractional display time. Presentation requests never split
        // a control interval. A guided coast can evaluate many ticks at once.
        self.pending_ticks += dt * 60.;
        while self.pending_ticks >= 1. {
            let was_flying = f.status == Status::Flying;
            let seconds = WARP[self.warp.index()].min(f.max_warp()) / 60.;
            let target = f.time + seconds;
            f.step_to(match self.warp {
                Warp::ToNode(time) => target.min(time),
                _ => target,
            });
            self.pending_ticks -= 1.;
            if was_flying {
                self.chart.record(f);
            }
            if was_flying && f.status != Status::Flying {
                self.warp = Warp::Manual(0);
                self.pending_ticks = 0.;
                break;
            } else if let Warp::ToNode(time) = self.warp
                && f.time >= time
            {
                // Stop before another tick can consume the burn window.
                self.warp = Warp::AtNode;
                self.pending_ticks = 0.;
                break;
            }
        }
    }
    fn keys(&mut self, g: &Canvas) {
        if g.hit(27) || g.hit(b'R') || g.hit(b'B') {
            self.menu = !self.menu;
            self.camera.cancel_drag();
            self.chart.camera.cancel_drag();
            return;
        }
        if self.menu {
            return;
        }
        if g.hit(b'/') {
            self.hud.help = !self.hud.help;
        }
        if g.hit(b'M') {
            self.toggle_view();
        }
        let space = g.hit(b' ') || g.hit(13);
        if g.hit(b'P') {
            self.toggle_pause();
            return;
        }
        if space && !self.paused && !matches!(self.warp, Warp::Manual(_)) {
            self.space();
            return;
        }
        if g.hit(b'.') || g.hit(b',') {
            self.warp = match self.warp {
                Warp::Manual(i) if g.hit(b'.') => Warp::Manual((i + 1).min(WARP.len() - 1)),
                Warp::Manual(i) => Warp::Manual(i.saturating_sub(1)),
                _ => Warp::Manual(0),
            };
        }
        if self.paused() || self.sim.status == Status::Crashed {
            return;
        }
        // The crew can lose manual control without disabling flight
        // computers, the emergency cutoff or the flight menu.
        if self.sim.blacked_out() {
            if g.hit(b'X') {
                self.warp.cancel();
                self.sim.set_throttle(0.);
            }
            return;
        }
        let parked = self.sim.status == Status::Landed;
        if g.hit(b'G') {
            self.sim.toggle_gear();
        }
        let f = &mut self.sim;
        if g.hit(b'T') {
            f.set_sas(!f.sas());
        }
        if g.hit(b'H') {
            f.set_autopilot(!f.autopilot)
        }
        let axis =
            |positive: bool, negative: bool| f64::from(i32::from(positive) - i32::from(negative));
        let yaw = axis(
            g.held(b'D') || g.i.keys[platform::RIGHT] != 0,
            g.held(b'A') || g.i.keys[platform::LEFT] != 0,
        );
        let pitch = axis(g.held(b'W'), g.held(b'S'));
        let roll = axis(g.held(b'E'), g.held(b'Q'));
        let throttle = axis(
            g.held(b'I') || g.i.keys[platform::UP] != 0 || g.i.keys[platform::SHIFT] != 0,
            g.held(b'K') || g.i.keys[platform::DOWN] != 0 || g.i.keys[platform::CONTROL] != 0,
        );
        if [yaw, pitch, roll, throttle] != [0.; 4]
            || [b'T', b'H', b'G', b'X', b'Z']
                .into_iter()
                .any(|key| g.hit(key))
        {
            self.warp.cancel();
        }
        let dt = f64::from(g.i.dt).min(0.08);
        f.steer(pitch, yaw, roll);
        if throttle != 0. {
            f.set_throttle((f.throttle + throttle * dt * 0.63).clamp(0., 1.))
        }
        if g.hit(b'X') {
            f.set_throttle(0.)
        }
        if g.hit(b'Z') {
            f.set_throttle(1.)
        }
        if space {
            self.space()
        }
        if parked && self.sim.status == Status::Flying {
            self.warp = Warp::Manual(0);
        }
    }
    pub fn draw(&mut self, g: &mut Canvas, editor: &Editor, time: f32) -> Action {
        self.keys(g);
        // A click can cancel or edit the target. Let the controls handle it
        // before a high-warp frame could advance past the requested stop.
        if !((g.i.pressed || g.i.right_pressed) && matches!(self.warp, Warp::ToNode(_))) {
            self.advance(g.i.dt.clamp(0., 0.1) as f64);
        }
        let viewport = rect(0., 0., g.w, g.h);
        let active = self
            .sim
            .stages()
            .len()
            .checked_sub(1)
            .expect("flight retains at least one stage");
        let group = if self.sim.status == Status::Pad {
            editor
                .report
                .pad
                .as_ref()
                .unwrap_or_else(|| self.sim.group(active))
        } else {
            self.sim.group(active)
        };
        // While the menu owns input the camera and map cannot receive
        // clicks through it. Keep the previous view and pause state.
        if self.menu {
            g.scene(1, viewport, time);
            spatial::pilot(g, viewport, &mut self.camera, group, &self.sim);
            return self.flight_menu(g);
        }
        match self.view {
            View::Pilot => {
                g.scene(1, viewport, time);
                self.chart.dismiss_node_controls();
                if self.sim.status == Status::Flying && !self.sim.grounded() {
                    self.chart.refresh(&self.sim);
                }
                let area = rect(0., 77., g.w, g.h - 330.);
                let cycle = g.hit(b'V') || g.clicked(instruments::camera_key(g.w));
                self.camera.update(g, cycle, self.flight_control_pressed(g));
                spatial::pilot(g, area, &mut self.camera, group, &self.sim);
            }
            View::Map => {
                g.scene(2, viewport, time);
                // The help card can cover the maneuver editor. Suppress
                // hits behind it without locking the rest of the chart.
                let cursor = (g.mx, g.my);
                if self.hud.help && g.over(instruments::HELP) && (g.i.pressed || !g.i.down) {
                    (g.mx, g.my) = (-1., -1.);
                }
                let action = self
                    .chart
                    .draw(g, &self.sim, matches!(self.warp, Warp::ToNode(_)));
                (g.mx, g.my) = cursor;
                self.map_action(action);
            }
        }
        let parked = self.sim.status == Status::Landed;
        let action = self.draw_instruments(g);
        if parked && self.sim.status == Status::Flying {
            self.warp = Warp::Manual(0);
        }
        action
    }
}

#[test]
fn node_warp_holds_exact_epoch_and_discards_unused_ticks() {
    let mut mission = Mission::new(&Editor::default()).unwrap();
    mission.sim.launch();
    mission.sim.step(540.); // Demo parking orbit.
    let mass = mission.sim.mass();
    let stop = mission.sim.time + 75.123;
    mission.map_action(MapAction::Warp(stop));
    mission.advance(0.023);
    assert!(mission.sim.time < stop);
    mission.map_action(MapAction::Cancel);
    let canceled = mission.sim.time;
    mission.advance(1. / 60.);
    assert!((mission.sim.time - canceled - 1. / 60.).abs() < 1e-10);
    mission.map_action(MapAction::Warp(stop));
    mission.advance(0.018);
    mission.advance(0.093);
    mission.advance(0.1);
    assert_eq!(mission.sim.time, stop);
    assert!(mission.paused());
    mission.space();
    mission.advance(1. / 60.);
    assert!((mission.sim.time - stop - 1. / 60.).abs() < 1e-10);
    assert_eq!(mission.sim.mass(), mass);
}
