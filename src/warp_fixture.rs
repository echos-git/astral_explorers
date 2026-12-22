//! Reproducible coast workloads using real Flight advancement and
//! released parts. No per-frame rendering or trajectory polling.
use super::*;
use std::time::Instant;

const R: f64 = 1_800_000.;

fn fleet(n: usize, ring: bool, polar: bool) -> Flight {
    let craft = Craft::decode("KSP6 0 BaEa").unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.orbit_test();
    f.set_sas(false);
    assert!(f.stage());
    let seed = f.debris.pop().unwrap();
    assert_eq!(seed.instances().len(), 1);
    // Move the two fresh components to well-separated circular coasts.
    // None of these paths cross. Spacing stays >= 1750 m for distinct
    // shells and >= 11 km for a shared ring of 1001 bodies.
    f.pos = Vec3::Y * R;
    let side = if polar { Vec3::Z } else { Vec3::X };
    f.vel = side * (VALE_MU / R).sqrt();
    f.debris.reserve(n);
    for i in 1..=n {
        let radius = R + if ring { 0. } else { 1750. * i as f64 };
        let phase = if ring {
            i as f64 / (n + 1) as f64
        } else {
            i as f64 * 0.61803398875
        };
        let (s, c) = (phase * TAU).sin_cos();
        let mut b = seed.clone();
        b.pos = (side * s + Vec3::Y * c) * radius;
        b.vel = (side * c - Vec3::Y * s) * (VALE_MU / radius).sqrt();
        f.debris.push(b);
    }
    f
}

#[test]
#[ignore]
fn warp_population() {
    println!(
        "distant ring polar rate seconds limited batches sweep candidates intervals casts median_us max_us"
    );
    for n in [10, 63, 1000] {
        for ring in [false, true] {
            for polar in [false, true] {
                let world = fleet(n, ring, polar);
                for rate in [1., 1000.] {
                    let mut costs = [0.; 7];
                    let mut last = EncounterStats::default();
                    let mut t = 0.;
                    for us in &mut costs {
                        let mut trial = world.clone();
                        let start = Instant::now();
                        if rate == 1. {
                            trial.step(CONTROL_DT);
                        } else {
                            trial.time_warp_to(64., rate);
                        }
                        *us = start.elapsed().as_secs_f64() * 1e6;
                        assert_eq!(trial.collision_count, 0);
                        assert_eq!(trial.time, if rate == 1. { CONTROL_DT } else { 64. });
                        assert!(!trial.encounters.limited);
                        assert!(trial.debris.iter().all(|b| b.time == trial.time));
                        t = trial.time;
                        last = trial.encounters;
                    }
                    costs.sort_by(f64::total_cmp);
                    println!(
                        "{n} {ring} {polar} {rate} {t:.4} {} {} {} {} {} {} {:.2} {:.2}",
                        last.limited,
                        last.batches,
                        last.swept_pairs,
                        last.candidates,
                        last.curved_intervals,
                        last.casts,
                        costs[3],
                        costs[6]
                    );
                }
            }
        }
    }
}

fn crossing(n: usize, polar: bool, body: Body) -> (Flight, f64, f64) {
    let mut f = fleet(n, false, polar);
    let speed = (body.mu() / R).sqrt();
    let w = speed / R;
    let phase = w * 32.;
    let (s, c) = (phase * 2.).sin_cos();
    let side = if polar { Vec3::Z } else { Vec3::X };
    let b = f.debris.last_mut().unwrap();
    b.pos = (side * s + Vec3::Y * c) * R;
    b.vel = (Vec3::Y * s - side * c) * speed;
    if body == Body::Lune {
        let origin = body.center(0.);
        f.body = body;
        f.pos = origin.r + f.pos;
        f.vel = origin.v + side * speed;
        for b in &mut f.debris {
            assert!(b.pos.len() < LUNE_SOI);
            b.body = body;
            b.vel = origin.v + b.vel.normalized() * (body.mu() / b.pos.len()).sqrt();
            b.pos = origin.r + b.pos;
        }
    }
    // The two counter-orbiting centres meet at 32 s. Their separation
    // is along the tangent there and has length 2R sin(w (32 - t)).
    // The cylinders stay parallel to X. Either the round walls meet
    // in the YZ plane or their flat caps overlap along X first.
    let gap = if polar {
        f64::from(Part::Tank.spec().width)
    } else {
        (f64::from(Part::Tank.spec().height) + f64::from(Part::Split.spec().height)) * 0.5
            / phase.cos()
    };
    let angle = (gap / (2. * R)).asin();
    let projection = if polar { 1. } else { phase.cos() };
    (f, 32. - angle / w, 2. * speed * angle.cos() * projection)
}

#[test]
fn t02_fleet_catches_an_offscreen_counter_orbit_in_both_planes() {
    for polar in [false, true] {
        let (mut f, expected, closing) = crossing(1000, polar, Body::Vale);
        f.time_warp_to(64., 1000.);
        eprintln!(
            "polar={polar} expected={expected:.12} time={:.12} stats={:?}",
            f.time, f.encounters
        );
        let hit = f.last_collision.unwrap();
        assert_eq!(hit.bodies, [0, 1000]);
        assert_eq!(hit.time, f.time);
        assert!(
            (hit.closing_speed - closing).abs() < 1e-6,
            "{hit:?} {closing}"
        );
        assert!(f.debris.iter().all(|b| b.time == f.time));
        assert!(!f.encounters.limited);
        assert!((hit.time - expected).abs() < 5e-8);
        assert!(f.encounters.swept_pairs < 50_000);
        assert_eq!(f.encounters.casts, 1);
        let mut clear = fleet(1000, true, polar);
        clear.time_warp_to(64., 1000.);
        assert_eq!(clear.time, 64.);
        assert_eq!(clear.encounters.curved_intervals, 0);
        assert_eq!(clear.collision_count, 0);
    }
}

#[test]
fn t02_fleet_warp_schedules_share_the_same_first_hit() {
    for body in [Body::Vale, Body::Lune] {
        let (original, expected, closing) = crossing(9, true, body);
        for stride in [1, 20, 3840] {
            let mut f = original.clone();
            let mut intervals = 0;
            let mut cache_hits = 0;
            let mut casts = 0;
            // All schedules stop on an event. A 20-tick stride
            // exercises 20x cadence without adding a new UI rate.
            for end in (stride..=3840).step_by(stride) {
                f.time_warp_to(end as f64 / 60., 1.);
                let s = f.encounters;
                assert!(!s.limited);
                intervals += s.curved_intervals;
                cache_hits += s.cache_hits;
                casts += s.casts;
                if f.collision_count != 0 {
                    break;
                }
                assert_eq!(f.time, end as f64 / 60.);
            }
            eprintln!(
                "{body:?} stride={stride} expected={expected:.12} hit={:.12} intervals={intervals} cached={cache_hits} casts={casts}",
                f.time
            );
            assert_eq!(f.collision_count, 1);
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.bodies, [0, 9]);
            assert!(
                (hit.closing_speed - closing).abs() < 1e-6,
                "{hit:?} {closing}"
            );
            assert!((f.time - expected).abs() < 5e-8);
            if stride < 3840 {
                assert!(cache_hits > 0);
            }
        }
    }
}
