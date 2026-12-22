//! Presentation of committed flight observations. Keep the listener and
//! rendering in the same camera frame. No mutable simulation access.
use super::*;
use crate::sound::{Channel, Mix};
use astral_explorers::{
    craft::Part,
    flight::{Cue, Event, relative_density},
    pilot::Run,
};

#[derive(Default)]
pub(crate) struct Effects {
    pub mix: Option<Mix>,
    heard: u64,
    // The writer sleeps once the last wreck parks. Finish the last short
    // burst in place without advancing the mission clock or orbit.
    tail: f64,
}

struct Listener {
    eye: Vec3,
    right: Vec3,
    air: f64,
}

#[derive(Clone, Copy)]
struct Path {
    gain: f32,
    pan: f32,
    cockpit: bool,
}

impl Listener {
    fn new(cam: &Camera, f: &Flight) -> Self {
        let east = f.east();
        let up = f.up();
        let inertial = |v: Vec3| east * v.x + up * v.y + east.cross(up) * v.z;
        let eye = f.pos + inertial(cam.eye);
        Self {
            eye,
            right: inertial(cam.right),
            air: relative_density(eye),
        }
    }

    fn path(&self, pos: Vec3, cockpit: bool) -> Path {
        let delta = pos - self.eye;
        let distance = delta.len();
        // The thinnest end of the path limits transmission in the single,
        // radially stratified atmosphere. Hull vibration bypasses this path.
        let (gain, pan) = if cockpit {
            (1., 0.18)
        } else {
            (self.air.min(relative_density(pos)).sqrt(), 0.91)
        };
        let falloff = (1. + (distance / 38.).powi(2)).sqrt().recip();
        Path {
            gain: (gain * falloff) as f32,
            pan: (pan * self.right.dot(delta) / distance.max(1.)) as f32,
            cockpit,
        }
    }
}

fn level(value: f64, reference: f64) -> f64 {
    (value / (value + reference)).sqrt()
}

impl Path {
    fn add(self, channel: &mut Channel, volume: f64) {
        channel.add(self.gain * volume as f32, self.pan, self.cockpit);
    }

    fn vehicle(
        self,
        mix: &mut Mix,
        parts: &[Instance],
        output: impl Fn(usize) -> f64,
        pressure: f64,
    ) {
        if self.gain == 0. {
            return;
        }
        let (mut engines, mut jets) = (0., 0.);
        for (i, p) in parts.iter().enumerate() {
            if p.part.jet() {
                jets += output(i);
            } else if p.part.spec().thrust > 0. {
                engines += output(i);
            }
        }
        self.add(&mut mix.engine, level(engines, 120_000.));
        self.add(&mut mix.jet, level(jets, 4000.));
        self.add(&mut mix.air, level(pressure, 7500.));
    }
}

// The stock hardware uses metal shells and shoes. A capsule can slide on
// its thermal shield. Distinguish the concrete apron and bare rock from
// soft soil, ice and the submerged seabed using the physical terrain.
fn metallic(f: &Flight, e: &Event, part: Part, other: Option<Part>) -> bool {
    if let Some(second) = other {
        return !part.pod() || !second.pod();
    }
    if part.pod() {
        return false;
    }
    if (e.pos - flight::lune_pos(e.time)).len() < flight::LUNE_SOI {
        return true;
    }
    let up = e.pos.normalized();
    let (s, c) = (Body::Vale.angular_speed() * e.time).sin_cos();
    if f.terrain().has_launch_deck()
        && (up - Vec3::new(s, c, 0.)).len() * flight::VALE_RADIUS <= 300.
    {
        return true;
    }
    let surface = f.terrain().surface(Body::Vale, up, e.time);
    surface.height > 850. && surface.biome < 0.85
}

impl Effects {
    pub fn begin(&mut self, run: &Run, silent: bool, dt: f32) {
        if run.running() {
            self.tail = 0.;
        } else if !run.paused() && run.sim.status == Status::Crashed {
            self.tail += f64::from(dt.clamp(0., 0.1));
        }
        self.mix = (!silent && !run.paused()).then(Mix::default);
        if self.mix.is_none()
            && let Some(event) = run.sim.events().last()
        {
            self.heard = event.id;
        }
    }

    pub fn listen(&mut self, cam: &Camera, f: &Flight) {
        let Some(mix) = &mut self.mix else { return };
        let ear = Listener::new(cam, f);
        ear.path(f.pos, true).vehicle(
            mix,
            &f.display_group().instances,
            |i| f.engine_output(i),
            f.air_data().map_or(0., |a| a.pressure),
        );
        if ear.air > 0. {
            for d in f.debris() {
                let velocity = d.vel - Body::Vale.surface_velocity(d.pos);
                let pressure = 0.5 * 1.225 * relative_density(d.pos) * velocity.dot(velocity);
                ear.path(d.pos, false).vehicle(
                    mix,
                    d.instances(),
                    |i| d.engine_output(i),
                    pressure,
                );
            }
        }
        for e in f.events() {
            let age = f.time - e.time + self.tail;
            let path = ear.path(e.pos + e.vel * (f.time - e.time), e.cockpit);
            if path.gain > 0. {
                Self::sample(mix, f, e, path, age, e.id > self.heard);
            }
            self.heard = self.heard.max(e.id);
        }
    }

    fn sample(mix: &mut Mix, f: &Flight, e: &Event, path: Path, age: f64, fresh: bool) {
        match e.cue {
            Cue::Slide {
                slip, part, other, ..
            } if age < 0.085 => {
                let channel = if metallic(f, e, part, other) {
                    &mut mix.scrape
                } else {
                    &mut mix.drag
                };
                path.add(channel, level(slip.len(), 6.) * (1. - age / 0.085));
            }
            Cue::Leak { rate, .. } if age < 0.17 => {
                path.add(&mut mix.jet, 0.48 * level(rate, 3.) * (1. - age / 0.17));
            }
            Cue::Fire { .. } if age < 0.2 => {
                path.add(&mut mix.engine, 0.56 * (1. - age / 0.2));
            }
            Cue::Impact { closing, impulse } if fresh => {
                // A gentle coupled impact starts before its impulse accrues.
                path.add(
                    &mut mix.impact,
                    level(closing, 4.) * (0.45 + 0.55 * level(impulse, 400.)),
                );
            }
            Cue::Failure { part } if fresh => {
                path.add(&mut mix.fracture, level(part.spec().dry, 200.))
            }
            Cue::Fracture if fresh => path.add(&mut mix.fracture, 0.42),
            Cue::Explosion { kg, .. } if fresh => path.add(&mut mix.explosion, level(kg, 280.)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{
        craft::Craft,
        flight::{ATMOSPHERE, Approach, VALE_RADIUS},
    };

    fn camera(distance: f64) -> Camera {
        Camera {
            eye: Vec3::Z * distance,
            tip: Vec3::ZERO,
            forward: Vec3::Z * -1.,
            right: Vec3::X,
            up: Vec3::Y,
            center: (720., 450.),
            focal: 860.,
        }
    }

    #[test]
    fn external_path_requires_air_at_both_ends_and_tracks_pan_and_range() {
        let ear = |height| {
            let eye = Vec3::Y * (VALE_RADIUS + height);
            Listener {
                eye,
                right: Vec3::X,
                air: relative_density(eye),
            }
        };
        let sea = ear(0.);
        let thin = ear(9000.);
        let space = ear(ATMOSPHERE + 1.);
        let right = sea.path(sea.eye + Vec3::X * 10., false);
        assert!(right.pan > 0. && right.gain > 0.9);
        assert!(right.gain > sea.path(sea.eye + Vec3::X * 400., false).gain * 8.);
        assert!(right.gain > thin.path(thin.eye + Vec3::X * 10., false).gain);
        assert_eq!(space.path(sea.eye, false).gain, 0.);
        assert_eq!(sea.path(space.eye, false).gain, 0.);
        assert!(space.path(space.eye - Vec3::X, true).gain > 0.9);
    }

    #[test]
    fn orbital_throttle_and_impacts_conduct_once_while_dropped_motors_go_silent() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut fx = Effects {
            mix: Some(Mix::default()),
            ..Default::default()
        };
        let mut hear = |distance, flight: &Flight| {
            fx.mix = Some(Mix::default());
            fx.listen(&camera(distance), flight);
            fx.mix.unwrap()
        };
        let close = hear(10., &f);
        assert!(close.engine.gain() > 0.5);
        assert!(hear(1000., &f).engine.gain() < 0.06);
        assert_eq!(close.air.gain(), 0.);
        assert!(f.stage());
        f.set_throttle(0.);
        assert!(
            f.debris()
                .iter()
                .any(|d| d.instances().iter().any(|p| p.firing))
        );
        assert_eq!(hear(10., &f).engine.gain(), 0.);
        f.set_throttle(1.);
        assert!(hear(10., &f).engine.gain() > 0.3);

        let ship = Craft::decode("KSP6 0 AaBaDa").unwrap();
        let mut pair = Flight::try_new(&ship).unwrap();
        pair.rendezvous_test(&ship, Approach::Closing).unwrap();
        pair.time_warp_to(60., 10.);
        assert!(hear(10., &pair).impact.gain() > 0.);
        assert_eq!(hear(10., &pair).impact.gain(), 0.);

        let mut muted = Effects::default();
        let run = Run::new(pair);
        muted.begin(&run, true, 0.016);
        assert!(muted.mix.is_none());
        muted.begin(&run, false, 0.016);
        muted.listen(&camera(10.), &run.sim);
        assert_eq!(muted.mix.unwrap().impact.gain(), 0.);
    }

    #[test]
    fn wind_requires_air_relative_motion() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let mut fx = Effects {
            mix: Some(Mix::default()),
            ..Default::default()
        };
        fx.listen(&camera(15.), &f);
        assert!(fx.mix.unwrap().air.gain() < 0.0001);
        f.vel = f.vel + Vec3::X * 210.;
        fx.listen(&camera(15.), &f);
        assert!(fx.mix.unwrap().air.gain() > 0.6);
    }
}
