//! Optional compression convergence and scaling run.
//! cargo run --locked --release --example compression_perf -- --cpu
//! Omit --cpu for elapsed timing. Details in benchmarks/encounters.
#[path = "common/thread_clock.rs"]
mod thread_clock;
use astral_explorers::{
    craft::Craft,
    flight::{Approach, Flight},
};
use std::time::Instant;

#[derive(Default)]
struct Run {
    steps: usize,
    force: f64,
    ratio: f64,
    impulse: f64,
    loss: f64,
    worst: u64,
}

fn replay(f: &mut Flight, samples: usize, now: impl Fn() -> u64) -> Run {
    let mut result = Run::default();
    let touch = f.time;
    let dt = 1. / (60 * samples) as f64;
    for i in 1..=60 * samples {
        let end = touch + i as f64 * dt;
        let before = now();
        f.step_to(end);
        result.worst = result.worst.max(now() - before);
        let work = f.encounters;
        assert!(f.time == end && !work.limited);
        assert_eq!(f.collision_count, 1);
        assert_eq!(f.debris().len(), 1);
        assert_eq!(f.debris()[0].time, end);
        result.steps += work.coupled_steps;
        result.force = result.force.max(work.coupled_peak_force);
        result.ratio = result.ratio.max(work.coupled_peak_ratio);
        if f.physics_warp_limit().0 > 1. {
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.time, touch);
            assert!(result.steps > 0 && f.relative_motion().unwrap().closing < 0.);
            result.impulse = hit.impulse.len();
            result.loss = hit.dissipated;
            return result;
        }
    }
    panic!("caps still loaded after a second");
}

fn stack(n: usize) -> Craft {
    Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(n - 2))).unwrap()
}

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args().skip(1);
    let cpu = match args.next().as_deref() {
        None => false,
        Some("--cpu") if cfg!(target_os = "macos") => true,
        Some("--cpu") => return Err("--cpu needs macOS"),
        _ => return Err("Use [--cpu]"),
    };
    if args.next().is_some() {
        return Err("Use [--cpu]");
    }
    let epoch = Instant::now();
    let now = || {
        if cpu {
            thread_clock::thread_ns()
        } else {
            epoch.elapsed().as_nanos() as u64
        }
    };
    let lab = stack(3);
    let jets = Craft::decode(include_str!("vernier.craft")).unwrap();
    let medium = stack(16);
    let large = stack(64);
    println!(
        "pilot,target,speed,steps,peak_n,peak_ratio,impulse_ns,lost_j,force_err_pct,ratio_err_pct,impulse_err_pct,loss_err_pct,median_worst_ms,max_ms"
    );
    for (pilot, target) in [
        (&lab, &lab),
        (&jets, &lab),
        (&jets, &jets),
        (&medium, &medium),
        (&large, &lab),
        (&large, &large),
    ] {
        for speed in [0.5, 1., 1.8] {
            let mut scene = Flight::try_new(pilot).unwrap();
            scene.rendezvous_test(target, Approach::Closing).unwrap();
            // Remove most of the 24 m practice standoff so orbital
            // drift does not turn the low-speed case into an edge hit.
            scene.pos.x += 23.;
            scene.vel.x += speed - 1.;
            scene.time_warp_to(100., 10.);
            let hit = scene.last_collision.expect("expected a rendezvous");
            assert!(
                hit.impulse.len() == 0.,
                "no coupled touch {} {} {speed} {hit:?}",
                pilot.count(),
                target.count()
            );
            let mut f = scene.clone();
            let reference = replay(&mut f, 512, || 0);
            f.clone_from(&scene);
            let live = replay(&mut f, 1, now);
            let mut peaks = [0_u64; 15];
            for time in &mut peaks {
                f.clone_from(&scene);
                let repeat = replay(&mut f, 1, now);
                assert_eq!(repeat.impulse, live.impulse);
                *time = repeat.worst;
            }
            peaks.sort_unstable();
            let error = |a: f64, b: f64| 100. * (a / b - 1.);
            println!(
                "{},{},{:.4},{},{:.1},{:.6},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}",
                pilot.count(),
                target.count(),
                hit.closing_speed,
                live.steps,
                live.force,
                live.ratio,
                live.impulse,
                live.loss,
                error(live.force, reference.force),
                error(live.ratio, reference.ratio),
                error(live.impulse, reference.impulse),
                error(live.loss, reference.loss),
                peaks[7] as f64 * 1e-6,
                peaks[14] as f64 * 1e-6
            );
        }
    }
    Ok(())
}
