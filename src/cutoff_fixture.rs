//! T01 live propulsion. A T-22 at 1% fuel and 2% oxidizer feeds one Pico.
//! The first 22 kg can burn. Another 12.1 kg of oxidizer stays aboard.
use super::*;
use crate::craft::Config;

const WET: f64 = 440. + 520. + 22. + 12.1;
const EXHAUST: f64 = 330. * 9.80665;
const FLOW: f64 = 65_000. / EXHAUST;

// Independent kick-drift-kick reference. Integrate gravity with short
// steps and add the rocket equation impulse for each half step. Relative
// to the tank center the dry engine sits 2.55 m aft. As propellant leaves,
// the center shifts aft without imparting any velocity to a nonspinning hull.
fn reference(mut s: State, duration: f64, flow: f64) -> State {
    let gravity = |r: Vec3| r * (-3.5316e12 / r.len().powi(3));
    let h = duration / 2048.;
    let mass = |i: f64| WET - flow * h * i;
    let impulse = |a: f64, b: f64| Vec3::X * (EXHAUST * (a / b).ln());
    for i in 0..2048 {
        let i = f64::from(i);
        let (a, b, c) = (mass(i), mass(i + 0.5), mass(i + 1.));
        s.v = s.v + gravity(s.r) * (0.5 * h) + impulse(a, b);
        s.r = s.r + s.v * h + Vec3::X * (520. * 2.55 * (a.recip() - c.recip()));
        s.v = s.v + gravity(s.r) * (0.5 * h) + impulse(b, c);
    }
    s
}

fn check_state(time: f64, actual: State, expected: State) {
    let dr = (actual.r - expected.r).len();
    let dv = (actual.v - expected.v).len();
    eprintln!("t={time:.12} dr={dr:.3e} m dv={dv:.3e} m/s");
    assert!(dr <= 1e-3 && dv <= 1e-6);
}

#[test]
fn t01_live_cutoff_uses_actual_exhaustion_or_interruption() {
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    craft.insert(Part::Engine, 1).unwrap();
    craft
        .set_config(
            0,
            Config {
                fuel: 1,
                oxidizer: 2,
                ..Config::default()
            },
        )
        .unwrap();
    for duration in [22. / FLOW, 0.373] {
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.step_to(2.);
        assert_eq!(f.coast_epoch(), Some(0.));
        let cutoff = f.time + duration;
        let expected = reference(f.arc().local, duration, FLOW);
        f.set_throttle(1.);
        if duration < 22. / FLOW {
            f.step_to(cutoff);
            assert!(f.under_thrust() && f.coast_epoch().is_none());
            f.set_throttle(0.);
        }
        // Let the live solver find exhaustion inside a tick, then keep
        // advancing well beyond the nominal burn in both cases.
        f.step_to(4.);
        let coast = f.coast.unwrap();
        assert_eq!(f.time, 4.);
        assert!(!f.under_thrust());
        assert!((coast.epoch - cutoff).abs() <= 1e-6);
        assert!((f.mass() - (WET - FLOW * duration)).abs() < 1e-9);
        let [fuel, oxidizer, _] = f.propellants(0).unwrap();
        assert!((fuel - (22. - FLOW * duration) * 0.45).abs() < 1e-9);
        assert!((oxidizer - (24.2 - FLOW * duration * 0.55)).abs() < 1e-9);
        check_state(coast.epoch, coast.initial, expected);
        check_state(
            f.time,
            f.arc().local,
            reference(expected, f.time - cutoff, 0.),
        );
    }
}
