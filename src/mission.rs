use crate::{
    clouds::CloudQuality,
    draw::*,
    editor::Editor,
    frame_stats::FrameStats,
    platform,
    spatial::{self, FlightCamera},
};
use klone::flight::{Flight, Status, TIME_WARP_RATES};
use std::time::Instant;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WarpMode {
    Physics,
    Time,
}
impl WarpMode {
    fn rates(self) -> &'static [f64] {
        match self {
            Self::Physics => &[1., 2., 4., 8., 16.],
            Self::Time => &TIME_WARP_RATES,
        }
    }
    fn limit(self, flight: &Flight) -> (f64, &'static str) {
        match self {
            Self::Physics => flight.physics_warp_limit(),
            Self::Time => flight.time_warp_limit(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Warp {
    Manual(Option<(WarpMode, usize)>),
    ToNode(f64),
    AtNode,
}
impl Warp {
    const REALTIME: Self = Self::Manual(None);

    fn cancel(&mut self) {
        if matches!(self, Self::ToNode(_)) {
            *self = Self::REALTIME;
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
            warp: Warp::REALTIME,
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
    fn default_warp_mode(&self) -> WarpMode {
        if self.sim.in_atmosphere() {
            WarpMode::Physics
        } else {
            WarpMode::Time
        }
    }
    fn warp_selection(&self) -> (WarpMode, usize) {
        let default = self.default_warp_mode();
        match self.warp {
            Warp::Manual(Some((WarpMode::Time, _))) if default == WarpMode::Physics => (default, 0),
            Warp::Manual(Some(selection)) => selection,
            Warp::ToNode(_) => {
                let rates = default.rates();
                (default, rates.partition_point(|&rate| rate <= 1000.) - 1)
            }
            _ => (default, 0),
        }
    }
    fn select_warp(&mut self, mode: WarpMode, index: usize) {
        let (current_mode, current_index) = self.warp_selection();
        if index == 0 {
            self.warp = Warp::REALTIME;
        } else if mode == WarpMode::Physics
            || (mode == current_mode && index < current_index)
            || (!self.sim.under_thrust() && !self.sim.in_atmosphere())
        {
            self.warp = Warp::Manual(Some((mode, index)));
        }
    }
    fn warp_rate(&self) -> f64 {
        let (mode, index) = self.warp_selection();
        if index == 0 {
            return 1.;
        }
        let limit = mode.limit(&self.sim).0;
        mode.rates()[..=index]
            .iter()
            .rev()
            .copied()
            .find(|&rate| rate <= limit)
            .unwrap_or(1.)
    }
    fn toggle_pause(&mut self) {
        if self.warp == Warp::AtNode {
            self.warp = Warp::REALTIME;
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
                if !self.sim.under_thrust() {
                    self.warp = Warp::ToNode(time);
                    self.paused = false;
                }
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
        self.advance_with_stats(dt, None);
    }
    fn advance_with_stats(&mut self, dt: f64, mut stats: Option<&mut FrameStats>) {
        if self.paused()
            || self.sim.status == Status::Pad
            || (self.sim.status == Status::Crashed && self.sim.debris().is_empty())
        {
            return;
        }
        if self.sim.under_thrust() || self.sim.autopilot {
            self.warp.cancel();
        }
        // Accumulate fractional display time. Presentation requests never split
        // a control interval. A guided coast can evaluate many ticks at once.
        self.pending_ticks += dt * 60.;
        while self.pending_ticks >= 1. {
            let mode = self.warp_selection().0;
            let rate = self.warp_rate();
            let f = &mut self.sim;
            let was_flying = f.status == Status::Flying;
            let target = f.time + rate / 60.;
            let stop = match self.warp {
                Warp::ToNode(time) => target.min(time),
                _ => target,
            };
            let start = stats.as_ref().map(|_| Instant::now());
            if mode == WarpMode::Time && rate > 1. {
                f.time_warp_to(stop, rate);
            } else {
                f.step_to(stop);
            }
            if let (Some(stats), Some(start)) = (stats.as_deref_mut(), start) {
                stats.record_step(start.elapsed());
            }
            self.pending_ticks -= 1.;
            if was_flying {
                self.chart.record(f);
            }
            if was_flying && f.status != Status::Flying {
                self.warp = Warp::REALTIME;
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
            if matches!(self.warp, Warp::Manual(Some((WarpMode::Time, _)))) && f.in_atmosphere() {
                self.warp = Warp::REALTIME;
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
            let (selected_mode, index) = self.warp_selection();
            if !matches!(self.warp, Warp::Manual(_)) {
                self.warp = Warp::REALTIME;
            } else if g.hit(b'.') {
                let mode = if g.i.hits[platform::OPTION_PERIOD] != 0 {
                    WarpMode::Physics
                } else {
                    self.default_warp_mode()
                };
                let next = if mode == selected_mode { index + 1 } else { 1 };
                self.select_warp(mode, next.min(mode.rates().len() - 1));
            } else {
                self.select_warp(selected_mode, index.saturating_sub(1));
            }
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
            self.warp = Warp::REALTIME;
        }
    }
    pub fn draw(
        &mut self,
        g: &mut Canvas,
        editor: &Editor,
        time: f32,
        frame_stats: &mut Option<FrameStats>,
        clouds: &mut CloudQuality,
    ) -> Action {
        self.keys(g);
        // A click can cancel or edit the target. Let the controls handle it
        // before a high-warp frame could advance past the requested stop.
        if !((g.i.pressed || g.i.right_pressed) && matches!(self.warp, Warp::ToNode(_))) {
            self.advance_with_stats(g.i.dt.clamp(0., 0.1) as f64, frame_stats.as_mut());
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
            return self.flight_menu(g, frame_stats, clouds);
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
            self.warp = Warp::REALTIME;
        }
        action
    }
}

#[cfg(test)]
fn press_warp(mission: &mut Mission, key: u8, option: bool) {
    let mut input = platform::test_input();
    input.hits[key as usize] = 1;
    input.hits[platform::OPTION_PERIOD] = u8::from(option);
    mission.keys(&Canvas::new(&mut platform::Frame::default(), &input));
}

#[cfg(test)]
fn warp_fixture() -> Mission {
    let mut mission = Mission::new(&Editor::default()).unwrap();
    mission.sim.launch();
    mission.sim.step(540.);
    mission.sim.set_throttle(0.);
    mission
}

#[test]
fn warp_keys_follow_atmosphere_and_option_with_distinct_ladders() {
    use klone::flight::{ATMOSPHERE, VALE_G, VALE_RADIUS, Vec3};

    let mut mission = warp_fixture();
    // Invalidate the parking coast before prescribing a new orbit.
    mission.sim.set_throttle(1.);
    mission.sim.step(1. / 60.);
    mission.sim.set_throttle(0.);
    mission.sim.pos = Vec3::Y * (VALE_RADIUS + ATMOSPHERE - 10.);
    for rate in [2., 4., 8., 16., 16.] {
        press_warp(&mut mission, b'.', false);
        assert_eq!(mission.warp_rate(), rate);
    }
    let radius = VALE_RADIUS + 610_000.;
    mission.sim.pos = Vec3::Y * radius;
    mission.sim.vel = Vec3::X * (VALE_G * VALE_RADIUS.powi(2) / radius).sqrt();
    for rate in [5., 10., 50., 100., 1000., 10_000., 100_000., 100_000.] {
        press_warp(&mut mission, b'.', false);
        assert_eq!(mission.warp_rate(), rate);
    }
    let start = mission.sim.time;
    mission.advance(1. / 60.);
    assert!((mission.sim.time - start - 100_000. / 60.).abs() < 1e-9);
    for rate in [2., 4., 8., 16.] {
        press_warp(&mut mission, b'.', true);
        assert_eq!(mission.warp_rate(), rate);
    }
    for rate in [8., 4., 2., 1.] {
        press_warp(&mut mission, b',', false);
        assert_eq!(mission.warp_rate(), rate);
    }
    assert_eq!(mission.warp_selection(), (WarpMode::Time, 0));
}

#[test]
fn warp_thrust_interlock_allows_powered_physics_warp() {
    let mut mission = warp_fixture();
    mission.sim.set_throttle(1.);
    assert!(mission.sim.under_thrust());
    press_warp(&mut mission, b'.', false);
    mission.select_warp(WarpMode::Time, 3);
    assert_eq!(mission.warp, Warp::REALTIME);
    press_warp(&mut mission, b'.', true);
    assert_eq!(mission.warp_rate(), 2.);
    let start = mission.sim.time;
    let mass = mission.sim.mass();
    mission.advance(1. / 60.);
    assert!((mission.sim.time - start - 2. / 60.).abs() < 1e-10);
    assert!(mission.sim.mass() < mass);

    mission.sim.set_throttle(0.);
    press_warp(&mut mission, b'.', false);
    assert_eq!(mission.warp_rate(), 5.);
    mission.sim.set_throttle(1.);
    assert_eq!(mission.warp_rate(), 1.);
}

#[test]
fn warp_stops_time_warp_at_atmosphere_entry() {
    use klone::flight::{ATMOSPHERE, VALE_RADIUS, Vec3};
    let mut mission = warp_fixture();
    // A finite burn invalidates the old coast before placing the entry fixture.
    mission.sim.set_throttle(1.);
    mission.sim.step(1. / 60.);
    mission.sim.set_throttle(0.);
    mission.sim.pos = Vec3::Y * (VALE_RADIUS + ATMOSPHERE + 50.);
    mission.sim.vel = Vec3::Y * -500.;
    mission.select_warp(WarpMode::Time, 3);
    let start = mission.sim.time;
    mission.advance(1. / 60.);
    assert!((mission.sim.time - start - 0.1).abs() < 0.001);
    assert!(mission.sim.in_atmosphere());
    assert_eq!(mission.warp, Warp::REALTIME);
    press_warp(&mut mission, b'.', false);
    assert_eq!(mission.warp_selection(), (WarpMode::Physics, 1));
}

#[test]
fn warp_blocks_time_warp_for_lit_solids_with_throttle_cut() {
    let mut mission = Mission::new(&Editor::default()).unwrap();
    mission.sim.launch();
    mission.sim.set_throttle(0.);
    mission.sim.pos = klone::flight::Vec3::Y * 700_000.;
    assert!(mission.sim.under_thrust());
    press_warp(&mut mission, b'.', false);
    assert_eq!(mission.warp, Warp::REALTIME);
    mission.map_action(MapAction::Warp(100.));
    assert_eq!(mission.warp, Warp::REALTIME);
    press_warp(&mut mission, b'.', true);
    assert_eq!(mission.warp_rate(), 2.);
}

#[test]
fn node_warp_holds_exact_epoch_and_discards_unused_ticks() {
    let mut mission = Mission::new(&Editor::default()).unwrap();
    mission.sim.launch();
    mission.sim.step(540.); // Demo parking orbit.
    let mass = mission.sim.mass();
    let stop = mission.sim.time + 75.123;
    mission.map_action(MapAction::Warp(stop));
    assert_eq!(mission.warp_rate(), 50.);
    mission.advance(0.023);
    assert!(mission.sim.time < stop);
    mission.map_action(MapAction::Cancel);
    let canceled = mission.sim.time;
    mission.advance(1. / 60.);
    assert!((mission.sim.time - canceled - 1. / 60.).abs() < 1e-10);
    mission.map_action(MapAction::Warp(stop));
    mission.advance(0.018);
    mission.advance(0.093);
    for _ in 0..20 {
        mission.advance(0.1);
    }
    assert_eq!(mission.sim.time, stop);
    assert!(mission.paused());
    mission.space();
    mission.advance(1. / 60.);
    assert!((mission.sim.time - stop - 1. / 60.).abs() < 1e-10);
    assert_eq!(mission.sim.mass(), mass);
}
