//! Authoritative flight controls and fixed-rate stepping. No rendering or
//! wall-clock dependencies. Live flight and headless missions use this path.
use super::MapAction;
#[path = "flight_program.rs"]
mod flight_program;
pub(crate) use flight_program::Computer;
use klone::{
    control,
    flight::{Flight, Hold, Status, TIME_WARP_RATES, Vec3},
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WarpMode {
    Physics,
    Time,
}
impl WarpMode {
    pub(super) fn rates(self) -> &'static [f64] {
        match self {
            Self::Physics => &[1., 2., 4., 8., 16.],
            Self::Time => &TIME_WARP_RATES,
        }
    }
    pub(super) fn limit(self, flight: &Flight) -> (f64, &'static str) {
        match self {
            Self::Physics => flight.physics_warp_limit(),
            Self::Time => flight.time_warp_limit(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Warp {
    Manual(Option<(WarpMode, usize)>),
    ToNode(f64),
    AtNode,
}
impl Warp {
    pub(super) const REALTIME: Self = Self::Manual(None);

    fn cancel(&mut self) {
        if matches!(self, Self::ToNode(_)) {
            *self = Self::REALTIME;
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Sticks {
    pub pitch: i8,
    pub yaw: i8,
    pub roll: i8,
    pub throttle: i8,
    pub translation: [i8; 3],
}

/// Edge commands are interpreted once, against the writer's current state.
/// In particular a delayed "cancel warp" cannot accidentally stage the ship.
#[derive(Debug)]
pub(super) enum Command {
    Terrain(klone::terrain::Terrain),
    Program {
        revision: u64,
        code: std::sync::Arc<control::program::Program>,
    },
    Sticks(Sticks),
    Stage,
    CancelWarp,
    ResumeNode,
    Pause,
    Suspend(bool),
    WarpStep {
        up: bool,
        physics: bool,
    },
    Select(WarpMode, usize),
    Map(MapAction),
    Gear,
    Sas,
    Rcs,
    Priority,
    Autopilot,
    Hold(Hold),
    ManeuverTarget(Option<Vec3>),
    Reference,
    Throttle(f64),
}

#[derive(Clone, Copy, Default)]
pub(super) struct Timing {
    pub steps: u64,
    pub elapsed: Duration,
}

/// Everything the renderer must observe at the same committed epoch.
pub(crate) struct Run {
    pub sim: Flight,
    pub(super) computer: Computer,
    pub(super) warp: Warp,
    pub(super) paused: bool,
    pub(super) suspended: bool,
    sticks: Sticks,
    pub(super) timing: Timing,
}

impl Clone for Run {
    fn clone(&self) -> Self {
        Self {
            sim: self.sim.clone(),
            computer: self.computer.clone(),
            ..*self
        }
    }
    fn clone_from(&mut self, other: &Self) {
        self.sim.clone_from(&other.sim);
        self.computer.clone_from(&other.computer);
        self.warp = other.warp;
        self.paused = other.paused;
        self.suspended = other.suspended;
        self.sticks = other.sticks;
        self.timing = other.timing;
    }
}

impl Run {
    pub fn new(sim: Flight) -> Self {
        Self {
            sim,
            computer: Computer::default(),
            warp: Warp::REALTIME,
            paused: false,
            suspended: false,
            sticks: Sticks::default(),
            timing: Timing::default(),
        }
    }
    pub(super) fn paused(&self) -> bool {
        self.suspended || self.paused || self.warp == Warp::AtNode
    }
    fn default_warp_mode(&self) -> WarpMode {
        if self.sim.in_atmosphere() {
            WarpMode::Physics
        } else {
            WarpMode::Time
        }
    }
    pub(super) fn warp_selection(&self) -> (WarpMode, usize) {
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
        let index = index.min(mode.rates().len() - 1);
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
    pub(super) fn warp_limit(&self, mode: WarpMode) -> (f64, &'static str) {
        if self.computer.sampling() {
            (1., "Flight program")
        } else {
            mode.limit(&self.sim)
        }
    }
    pub(super) fn warp_rate(&self) -> f64 {
        let (mode, index) = self.warp_selection();
        if index == 0 {
            return 1.;
        }
        let limit = self.warp_limit(mode).0;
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
    fn map_action(&mut self, action: MapAction) {
        match action {
            MapAction::Warp(time)
                if self.sim.status == Status::Flying
                    && time.is_finite()
                    && time > self.sim.time =>
            {
                self.computer.cancel(&mut self.sim);
                // Match the engines-off forecast. Keep manual wheel
                // damping but disarm jets that could deflect the orbit.
                if self.sim.autopilot {
                    self.sim.set_sas(true);
                }
                self.sim.set_rcs(false);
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

    pub(super) fn command(&mut self, command: Command) {
        use Command::*;
        let parked = self.sim.status == Status::Landed;
        // Direct pilot input takes authority back in FIFO order. Stage
        // releases need the existing valve positions up to the actual cut.
        if !self.paused()
            && (matches!(
                command,
                Sas | Rcs | Priority | Autopilot | Hold(_) | Throttle(_)
            ) || matches!(command,Sticks(s) if s!=Default::default()))
        {
            self.computer.cancel(&mut self.sim);
        }
        match command {
            Terrain(next) => {
                if self.suspended && self.sim.set_terrain(next) > 0 {
                    self.warp = Warp::REALTIME;
                }
            }
            Suspend(on) => {
                self.suspended = on;
                if on {
                    self.sticks = Default::default();
                    self.sim.steer(0., 0., 0.);
                    self.sim.translate(Vec3::ZERO);
                }
            }
            Pause => self.toggle_pause(),
            ResumeNode if self.warp == Warp::AtNode => self.toggle_pause(),
            ResumeNode => {}
            CancelWarp => self.warp = Warp::REALTIME,
            Select(mode, index) => self.select_warp(mode, index),
            WarpStep { up, physics } => {
                let (selected, index) = self.warp_selection();
                if !matches!(self.warp, Warp::Manual(_)) {
                    self.warp = Warp::REALTIME;
                } else if up {
                    let mode = if physics {
                        WarpMode::Physics
                    } else {
                        self.default_warp_mode()
                    };
                    let next = if mode == selected { index + 1 } else { 1 };
                    self.select_warp(mode, next.min(mode.rates().len() - 1));
                } else {
                    self.select_warp(selected, index.saturating_sub(1));
                }
            }
            Map(action) => self.map_action(action),
            ManeuverTarget(dv) => self.sim.set_maneuver_target(dv),
            Reference => {
                self.sim.reference = match self.sim.reference {
                    klone::flight::Reference::Auto => klone::flight::Reference::Orbit,
                    klone::flight::Reference::Orbit => klone::flight::Reference::Surface,
                    klone::flight::Reference::Surface if self.sim.target().is_some() => {
                        klone::flight::Reference::Target
                    }
                    klone::flight::Reference::Surface | klone::flight::Reference::Target => {
                        klone::flight::Reference::Auto
                    }
                }
            }
            Sticks(input) => {
                self.sticks = input;
                if input != Default::default() && !self.paused() && !self.sim.blacked_out() {
                    self.warp.cancel();
                }
                if input == Default::default() {
                    self.sim.steer(0., 0., 0.);
                    self.sim.translate(Vec3::ZERO);
                }
            }
            _ if self.paused() || self.sim.status == Status::Crashed => return,
            Throttle(0.) => {
                self.warp.cancel();
                self.sim.set_throttle(0.);
            }
            _ if self.sim.blacked_out() => return,
            Stage => {
                self.space();
                self.computer.finish_step(&mut self.sim);
            }
            Program { revision, code } => {
                if self.sticks == Default::default() {
                    self.computer.install(&mut self.sim, revision, code);
                    if self.computer.active() && revision == self.sim.topology_revision() {
                        self.warp = Warp::REALTIME;
                    }
                }
            }
            Gear => {
                self.warp.cancel();
                self.sim.toggle_gear();
            }
            Sas => {
                self.warp.cancel();
                self.sim.set_sas(!self.sim.sas());
            }
            Rcs => {
                self.warp.cancel();
                self.sim.set_rcs(!self.sim.rcs() && self.sim.has_rcs());
            }
            Priority => {
                let next = match self.sim.rcs_priority() {
                    control::Priority::Attitude => control::Priority::Translation,
                    control::Priority::Translation => control::Priority::Attitude,
                };
                self.sim.set_rcs_priority(next);
            }
            Autopilot => {
                self.warp.cancel();
                self.sim.set_autopilot(!self.sim.autopilot);
            }
            Hold(mode) => {
                self.warp.cancel();
                self.sim.set_hold(if self.sim.hold() == mode {
                    klone::flight::Hold::Inertial
                } else {
                    mode
                });
            }
            Throttle(value) => {
                self.warp.cancel();
                self.sim.set_throttle(value);
            }
        }
        if parked && self.sim.status == Status::Flying {
            self.warp = Warp::REALTIME;
        }
    }

    pub fn running(&self) -> bool {
        !self.paused()
            && (self.sim.status != Status::Pad
                || self.sticks.throttle != 0
                || self.sim.gear().moving())
            && (self.sim.status != Status::Crashed
                || !self.sim.grounded()
                || self.sim.debris().iter().any(|piece| !piece.parked()))
    }

    /// One fixed 60 Hz tick, including a possible fractional stop at a
    /// maneuver. Return whether a queued catch-up interval must end here.
    pub fn tick(&mut self) -> bool {
        if self.computer.active() && self.sticks != Sticks::default() {
            self.computer.cancel(&mut self.sim);
        }
        if self.computer.active() {
            self.computer.sample(&mut self.sim);
            if !self.computer.active() {
                self.warp = Warp::REALTIME;
            }
        } else if !self.sim.blacked_out() && self.sim.status != Status::Crashed {
            let input = self.sticks;
            if input != Sticks::default() {
                self.warp.cancel();
            }
            self.sim
                .steer(input.pitch.into(), input.yaw.into(), input.roll.into());
            if self.sim.rcs() {
                let [x, y, z] = input.translation.map(f64::from);
                let axes = Vec3::new(x, y, z);
                if axes != self.sim.translation() {
                    self.sim.translate(axes);
                    if axes != Vec3::ZERO {
                        self.warp = Warp::REALTIME;
                    }
                }
            }
            if input.throttle != 0 {
                let next = self.sim.throttle + f64::from(input.throttle) * (0.63 / 60.);
                self.sim.set_throttle(next.clamp(0., 1.));
            }
        }
        if self.sim.status == Status::Pad {
            self.sim.step(1. / 60.);
            return false;
        }
        if self.sim.under_thrust() || self.sim.autopilot {
            self.warp.cancel();
        }
        let mode = self.warp_selection().0;
        let rate = self.warp_rate();
        let f = &mut self.sim;
        let was_flying = f.status == Status::Flying;
        let impacts = f.collision_count;
        let target = self.computer.target(f.time + rate / 60.);
        let stop = match self.warp {
            Warp::ToNode(time) => target.min(time),
            _ => target,
        };
        if mode == WarpMode::Time && rate > 1. {
            f.time_warp_to(stop, rate);
        } else {
            f.step_to(stop);
        }
        let boundary = self.computer.finish_step(f);
        if boundary {
            self.warp = Warp::REALTIME;
        }
        if boundary && rate > 1.
            || (was_flying && f.status != Status::Flying)
            || impacts != f.collision_count
            || f.encounters.limited
        {
            self.warp = Warp::REALTIME;
            return true;
        }
        if let Warp::ToNode(time) = self.warp
            && f.time >= time
        {
            self.warp = Warp::AtNode;
            return true;
        }
        if matches!(self.warp, Warp::Manual(Some((WarpMode::Time, _)))) && f.in_atmosphere() {
            self.warp = Warp::REALTIME;
        }
        false
    }
}
