//! T01. The reference vectors come from independent anomaly equations
//! evaluated offline. See benchmarks/orbit for the generator and inputs.
use super::*;

#[test]
fn t01_cartesian_coasts() {
    let mut failures = 0;
    let mut count = 0;
    for row in include_str!("../benchmarks/orbit/t01.csv").lines().skip(1) {
        let (name, data) = row.split_once(',').unwrap();
        let mut fields = data.split(',').map(|s| s.parse::<f64>().unwrap());
        let [mu, rp, vp, dt, x, y, vx, vy] = std::array::from_fn(|_| fields.next().unwrap());
        assert!(fields.next().is_none());
        let coast = Coast {
            epoch: 0.,
            initial: State {
                r: Vec3::X * rp,
                v: Vec3::Y * vp,
            },
            mu,
        };
        count += 1;
        let Some(actual) = coast.at(dt) else {
            eprintln!("{name} t={dt} unresolved");
            failures += 1;
            continue;
        };
        let r = Vec3::new(x, y, 0.);
        let v = Vec3::new(vx, vy, 0.);
        let dr = (actual.r - r).len();
        let dv = (actual.v - v).len();
        let phase = r.cross(actual.r).z.atan2(r.dot(actual.r));
        eprintln!("{name} t={dt} dr={dr:.4e} m dv={dv:.4e} m/s phase={phase:.4e} rad");
        if !(dr <= 1e-3 + 1e-12 * r.len() && dv <= 1e-6 + 1e-12 * v.len()) {
            failures += 1;
        }
    }
    assert_eq!(count, 53);
    assert_eq!(failures, 0);
}

#[test]
fn t01_coast_queries_preserve_the_epoch() {
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    let mut start = Flight::try_new(&craft).unwrap();
    start.orbit_test();
    start.vel = start.vel + Vec3::new(100., 50., 30.);
    let mut direct = start.clone();
    direct.step_to(4.);
    assert_eq!(direct.coast_epoch(), Some(0.));
    assert!(direct.sample().coast_at(3.).is_none());
    for hz in [30, 60, 120, 144] {
        let mut f = start.clone();
        let mut map = Forecast::default();
        for frame in 1..=4 * hz {
            f.step_to(f64::from(frame) / f64::from(hz));
            if frame % hz == 1 {
                f.forecast_into(&mut map, &[]);
                for i in [3, 1, 4, 0, 2] {
                    let pair = &map.samples[i..=i + 1];
                    pair[0]
                        .coast_at((pair[0].time + pair[1].time) * 0.5)
                        .unwrap();
                }
            }
        }
        assert_eq!(f.coast, direct.coast);
        assert_eq!((f.pos, f.vel), (direct.pos, direct.vel));
    }
    // A reverse solve away from an apsis must reverse the radial term too.
    let reverse = Coast {
        epoch: direct.time,
        initial: direct.arc().local,
        mu: VALE_MU,
    };
    let original = reverse.at(0.).unwrap();
    assert!((original.r - start.pos).len() < 1e-6);
    assert!((original.v - start.vel).len() < 1e-9);
}

#[test]
fn t01_phase_keeps_a_fractional_cutoff_epoch() {
    // The query epoch has coarser spacing than the difference in cutoff
    // times. Subtracting in one f64 before reducing turns erases it.
    let late = 58_285_166_496.857_55;
    let coast = Coast {
        epoch: 0.,
        initial: State {
            r: Vec3::X * 7_000_000.,
            v: Vec3::Y * 10_645.018_145_203_618,
        },
        mu: 3.986004418e14,
    };
    let delay = 1e-6;
    let first = coast.at(late).unwrap();
    let second = Coast {
        epoch: delay,
        ..coast
    }
    .at(late)
    .unwrap();
    assert_eq!(late - delay, late);
    assert!((first.r - second.r - first.v * delay).len() < 1e-6);
}

#[test]
fn t01_brief_lunar_patch_between_clear_endpoints() {
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    for offset in [-0.001, 0., 0.001] {
        // At t=1 the craft passes over the moving moon's pole at 2 km/s.
        // The unpatched endpoints at 0 and 2 s are both outside the sphere.
        let flyby = Coast {
            epoch: 1.,
            initial: State {
                r: lune_pos(1.) + Vec3::Z * (LUNE_SOI + offset),
                v: lune_vel(1.) + Vec3::X * 2000.,
            },
            mu: VALE_MU,
        };
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let start = flyby.at(0.).unwrap();
        f.pos = start.r;
        f.vel = start.v;
        assert!(f.arc().gap(Shell::Sphere) > 0.5);
        assert!((flyby.at(2.).unwrap().r - lune_pos(2.)).len() > LUNE_SOI + 0.5);
        let mut map = Forecast::default();
        f.forecast_into(&mut map, &[]);
        let visit: Vec<_> = map
            .samples
            .iter()
            .filter(|s| s.time <= 2. && s.body == Body::Lune)
            .collect();
        f.step_to(2.);
        assert_eq!(f.body, Body::Vale);
        let epoch = f.coast_epoch().unwrap();
        eprintln!("lunar offset {offset:+.3} m, final Vale epoch {epoch:.9} s");
        if offset < 0. {
            assert!((1.03..1.04).contains(&epoch));
            assert!((0.96..0.97).contains(&visit.first().unwrap().time));
            assert!((visit.last().unwrap().time - epoch).abs() < 1e-6);
        } else {
            assert!(visit.is_empty());
            assert_eq!(epoch, 0.);
            assert_eq!(f.coast.unwrap().initial, start);
        }
    }
}

#[test]
fn t01_coast_and_moving_primary_resolve_a_microsecond_after_a_trillion_seconds() {
    use crate::epoch::Epoch;
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    let mut flight = Flight::try_new(&craft).unwrap();
    assert_eq!(flight.coast_at_epoch(Epoch::ZERO), None);
    flight.orbit_test();
    flight.step_to(1.);
    let original = flight.coast;
    assert_eq!(flight.coast_epoch(), Some(0.));
    let start = flight.coast_at_epoch(Epoch::ZERO).unwrap();
    let mut samples = Vec::new();
    for row in include_str!("../benchmarks/orbit/epochs.csv")
        .lines()
        .skip(1)
    {
        let mut fields = row.split(',');
        let epoch = Epoch::new(
            fields.next().unwrap().parse().unwrap(),
            fields.next().unwrap().parse().unwrap(),
        )
        .unwrap();
        let [x, y, vx, vy, mx, my, mvx, mvy] =
            std::array::from_fn(|_| fields.next().unwrap().parse::<f64>().unwrap());
        assert_eq!(fields.next(), None);
        let craft = flight.coast_at_epoch(epoch).unwrap();
        assert_eq!(craft, start.coast_at(epoch).unwrap());
        let moon = OrbitalState {
            primary: Body::Lune,
            epoch,
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
        }
        .in_frame(Body::Vale)
        .unwrap();
        for (state, pos, vel) in [
            (craft, Vec3::new(x, y, 0.), Vec3::new(vx, vy, 0.)),
            (moon, Vec3::new(mx, my, 0.), Vec3::new(mvx, mvy, 0.)),
        ] {
            let dr = (state.position - pos).len();
            let dv = (state.velocity - vel).len();
            let phase = pos.cross(state.position).z.atan2(pos.dot(state.position));
            eprintln!("{epoch:?} dr={dr:.4e} m dv={dv:.4e} m/s phase={phase:.4e} rad");
            assert!(dr < 1e-6 && dv < 1e-9);
        }
        let local = craft.in_frame(Body::Lune).unwrap();
        assert_eq!(local.position, craft.position - moon.position);
        assert_eq!(local.velocity, craft.velocity - moon.velocity);
        let back = local.in_frame(Body::Vale).unwrap();
        assert!((back.position - craft.position).len() < 1e-8);
        assert!((back.velocity - craft.velocity).len() < 1e-11);
        samples.push([craft, moon]);
    }
    assert_eq!(samples.len(), 2);
    assert_eq!(1e12_f64 + 1e-6, 1e12);
    for (first, second) in samples[0].into_iter().zip(samples[1]) {
        assert_eq!(second.epoch.nanos_since(first.epoch), 1000);
        assert!((second.position - first.position - first.velocity * 1e-6).len() < 1e-8);
        for (a, b) in [(first, second), (second, first)] {
            let nearby = a.coast_at(b.epoch).unwrap();
            assert!((nearby.position - b.position).len() < 1e-8);
            assert!((nearby.velocity - b.velocity).len() < 1e-10);
        }
    }
    assert_eq!(flight.coast, original);
}
