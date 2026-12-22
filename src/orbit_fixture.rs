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
    assert_eq!(count, 49);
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
