//! Interactive rover exercise. Only the fixed-size dashboard and poses
//! cross from physics to Metal. The rocket editor never enters this world.
use super::physics_worker::{Simulation, Visible, Worker};
use crate::{draw::*, platform, spatial::TrackCamera};
use klone::flight::road::{Input, Pedal, Road, TICK, Telemetry};
#[path = "road_panel.rs"]
mod panel;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lane {
    Steps,
    Ramp,
    Slick,
    Paired,
}
impl Lane {
    fn title(self) -> &'static str {
        match self {
            Self::Steps => "Step course",
            Self::Ramp => "Jump ramp",
            Self::Slick => "Low grip",
            Self::Paired => "Paired run",
        }
    }
    fn run(self) -> Road {
        match self {
            Self::Steps => Road::new(0.),
            Self::Ramp => Road::new(7.),
            Self::Slick => Road::new(-7.),
            Self::Paired => Road::paired(),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Target {
    #[default]
    Both,
    Amber,
    Blue,
}

#[derive(Clone, Copy)]
pub(super) enum Command {
    Control(Input, Target),
    Suspend(bool),
}
#[derive(Clone, Copy)]
pub(super) struct Display {
    data: Telemetry,
    peer: Option<Telemetry>,
    target: Target,
    control: Input,
    blocked: bool,
    suspended: bool,
}
struct Trial {
    world: Road,
    target: Target,
    control: Input,
    suspended: bool,
    blocked: bool,
}
impl Trial {
    fn new(lane: Lane) -> Self {
        Self {
            world: lane.run(),
            target: Target::Both,
            control: Input::default(),
            suspended: false,
            blocked: false,
        }
    }
    fn display(&self) -> Display {
        Display {
            data: self.world.view(),
            peer: self.world.partner(),
            target: self.target,
            control: self.control,
            suspended: self.suspended,
            blocked: self.blocked,
        }
    }
}
impl Simulation for Trial {
    type View = Display;
    type Command = Command;
    fn command(&mut self, cmd: Command) {
        match cmd {
            Command::Control(input, target) => {
                self.control = input;
                self.target = target;
            }
            Command::Suspend(open) => {
                self.suspended = open;
                self.control = Input::default();
            }
        }
    }
    fn running(&self) -> bool {
        !self.suspended && !self.blocked
    }
    fn tick(&mut self) -> bool {
        let coast = Input::default();
        let step = match self.target {
            Target::Both => self.world.tick(self.control),
            Target::Amber => self.world.drive(self.control, coast),
            Target::Blue => self.world.drive(coast, self.control),
        };
        if let Err(e) = step {
            eprintln!(
                "Wheel contact {:?} unresolved at {:.9} s",
                e.pair,
                self.world.view().time
            );
            self.blocked = true;
        }
        self.blocked
    }
    fn publish(&self, into: &mut Display) {
        *into = self.display();
    }
}

pub(crate) struct Track {
    lane: Lane,
    camera: TrackCamera,
    view: Visible<Display>,
    worker: Worker<Trial>,
    sent: Input,
    target: Target,
    menu: bool,
    crawl: bool,
}
impl Default for Track {
    fn default() -> Self {
        Self::start(Lane::Steps)
    }
}

enum Choice {
    Continue,
    Restart(Lane),
    Bay,
}

impl Track {
    fn start(lane: Lane) -> Self {
        let trial = Trial::new(lane);
        let view = Visible::new(trial.display());
        let worker = Worker::<Trial>::start(&view, trial);
        Self {
            lane,
            camera: TrackCamera::default(),
            view,
            worker,
            sent: Input::default(),
            target: Target::Both,
            menu: false,
            crawl: false,
        }
    }
    fn input(&mut self, keys: Input, target: Target) {
        if self.sent != keys || self.target != target {
            self.sent = keys;
            self.target = target;
            self.worker.send(Command::Control(keys, target));
        }
    }
    pub fn release(&mut self) {
        self.crawl = false;
        self.input(Input::default(), self.target);
        self.camera.release();
    }
    fn open(&mut self, open: bool) {
        self.menu = open;
        self.release();
        self.worker.send(Command::Suspend(open));
    }
    fn controls(&mut self, g: &Canvas) {
        if g.hit(b'F') {
            self.camera = TrackCamera::default();
        }
        if g.hit(b'C') {
            self.crawl = !self.crawl;
        }
        let down = |ch, key: usize| g.held(ch) || g.i.keys[key] != 0;
        let forward = down(b'W', platform::UP);
        let reverse = down(b'S', platform::DOWN);
        let brake = g.held(b' ') || forward && reverse;
        if brake || forward || reverse {
            self.crawl = false;
        }
        let pedal = if brake {
            Pedal::Brake
        } else if forward {
            Pedal::Forward
        } else if reverse {
            Pedal::Reverse
        } else if self.crawl {
            Pedal::Crawl
        } else {
            Pedal::Coast
        };
        let steering = i8::from(down(b'A', platform::LEFT)) - i8::from(down(b'D', platform::RIGHT));
        let target = if self.lane != Lane::Paired {
            Target::Both
        } else if g.hit(b'1') {
            Target::Amber
        } else if g.hit(b'2') {
            Target::Blue
        } else if g.hit(b'3') {
            Target::Both
        } else {
            self.target
        };
        self.input(Input { pedal, steering }, target);
    }
    /// True returns to the editor without changing any craft data.
    pub fn draw(&mut self, g: &mut Canvas) -> bool {
        self.worker.refresh(&mut self.view);
        if self.view.blocked && !self.menu {
            self.open(true);
        } else if g.hit(27) && !self.view.blocked {
            self.open(!self.menu);
        }
        if !self.menu {
            self.controls(g);
        }
        self.camera.draw(
            g,
            &self.view.data,
            self.view.peer.as_ref(),
            self.view.target,
            !self.menu,
        );
        if self.menu {
            match panel::menu(g, self.view.blocked) {
                Some(Choice::Bay) => return true,
                Some(Choice::Restart(lane)) => *self = Self::start(lane),
                Some(Choice::Continue) => self.open(false),
                None => {}
            }
        } else {
            let (open, route) = panel::hud(g, &self.view, self.lane);
            if open {
                self.open(true);
            } else if let Some(target) = route {
                self.input(self.sent, target);
            }
        }
        false
    }
}

/// Headless captures follow the same driving and presentation code.
pub fn capture(
    path: &str,
    time: f64,
    lane: Option<&str>,
    clouds: crate::clouds::CloudQuality,
) -> Result<(), &'static str> {
    if time > 120. {
        return Err("Expected up to two minutes of driving");
    }
    let lane = match lane {
        None | Some("steps") => Lane::Steps,
        Some("slick") => Lane::Slick,
        Some("ramp") => Lane::Ramp,
        Some("pair") => Lane::Paired,
        _ => return Err("Expected steps, ramp, slick or pair"),
    };
    let mut trial = Trial::new(lane);
    trial.control.pedal = Pedal::Forward;
    for _ in 0..(time / TICK).round() as usize {
        if trial.tick() {
            return Err("Unresolved rover contact");
        }
    }
    let view = trial.display();
    let mut camera = TrackCamera::default();
    platform::screenshot(path, 1440, 900, move |i, f| {
        let mut c = Canvas::new(f, i);
        camera.draw(&mut c, &view.data, view.peer.as_ref(), view.target, false);
        panel::hud(&mut c, &view, lane);
        c.f.scene[18] = clouds as u8 as f32;
        c.f.active_labels = c.text_count;
    })
    .then_some(())
    .ok_or("Could not draw the proving ground")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Game, Screen,
        platform::{Frame, test_input},
    };
    use std::time::{Duration, Instant};

    #[test]
    fn live_drive_pause_and_return_preserve_the_bay() {
        let mut game = Game::default();
        let mut f = Frame::default();
        let mut i = test_input();
        let design = game.editor.craft.encode();
        let wait = |game: &mut Game, test: fn(&Display) -> bool| {
            let Screen::Track(t) = &mut game.screen else {
                panic!("missing track")
            };
            let start = Instant::now();
            loop {
                t.worker.refresh(&mut t.view);
                assert!(!t.view.blocked);
                if test(&t.view) {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(3));
                std::thread::yield_now();
            }
        };
        i.hits[b'P' as usize] = 1;
        game.render(&i, &mut f);
        let bay = f.model.revision;
        i.hits.fill(0);
        i.keys[b'W' as usize] = 1;
        game.render(&i, &mut f);
        wait(&mut game, |v| v.data.speed > 0.12);
        assert!(f.model.revision > bay);
        let mesh = f.model.revision;
        assert_eq!(f.model.draws.len(), 9);
        i.focus_lost = true;
        game.render(&i, &mut f);
        wait(&mut game, |v| v.control.pedal == Pedal::Coast);
        i = test_input();
        i.hits[27] = 1;
        game.render(&i, &mut f);
        wait(&mut game, |v| v.suspended);
        i.hits.fill(0);
        i.pressed = true;
        i.mx = i.width * 0.5;
        i.my = i.height * 0.5 + 18.;
        game.render(&i, &mut f);
        wait(&mut game, |v| !v.suspended && v.data.frame.center.z == 7.);
        assert_eq!(f.model.revision, mesh);
        i.pressed = false;
        i.hits[27] = 1;
        game.render(&i, &mut f);
        i.hits.fill(0);
        i.pressed = true;
        i.my = i.height * 0.5 + 96.;
        game.render(&i, &mut f);
        wait(&mut game, |v| v.peer.is_some() && v.target == Target::Both);
        i.pressed = false;
        i.keys[b'W' as usize] = 1;
        i.hits[b'2' as usize] = 1;
        game.render(&i, &mut f);
        assert_eq!(f.model.draws.len(), 18);
        assert_eq!(f.model.revision, mesh);
        wait(&mut game, |v| {
            v.target == Target::Blue && v.peer.unwrap().speed > 0.18 && v.data.speed.abs() < 0.001
        });
        // Clicking the group button takes effect even while W stays down.
        i.hits.fill(0);
        i.pressed = true;
        i.mx = i.width * 0.5 + 116.;
        i.my = 37.;
        game.render(&i, &mut f);
        wait(&mut game, |v| {
            v.target == Target::Both && v.data.speed > 0.12
        });
        i.keys.fill(0);
        i.mx = i.width * 0.5;
        i.pressed = false;
        i.hits[27] = 1;
        game.render(&i, &mut f);
        i.hits.fill(0);
        i.pressed = true;
        i.my = i.height * 0.5 + 158.;
        game.render(&i, &mut f);
        assert!(matches!(game.screen, Screen::Bay));
        game.render(&test_input(), &mut f);
        assert!(f.model.revision > mesh && f.model.draws.is_empty());
        assert_eq!(game.editor.craft.encode(), design);
    }
}
