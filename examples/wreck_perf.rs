//! Optional crash and staging replay. One argument selects a release
//! tick at 60 Hz, or --all covers the wider sweep. Each runs four ways.
//! cargo run --release --example wreck_perf -- 60
//! cargo run --release --example wreck_perf -- --all
//! cargo run --release --example wreck_perf -- --scale 60
use klone::{
    craft::{Craft, Part, Placement, SYMMETRY, Source},
    flight::Flight,
};
use std::{env, time::Instant};

const TICKS: usize = 900;
const RELEASES: &[usize] = &[
    1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 64, 72, 75, 80, 85, 90, 95, 100, 105, 110,
    115, 120, 125, 135, 145, 150, 160, 170, 180, 210, 240, 270, 300,
];

fn replay(craft: &Craft, release: usize, powered: bool, tilt: bool, copies: u8) {
    let mut flight = Flight::try_new(craft).unwrap();
    flight.launch();
    let mut times = [0.; TICKS];
    let mut peak = 0.;
    let mut worst = 0;
    let mut trials = 0;
    let mut casts = 0;
    let mut max_trials = 0;
    for (i, sample) in times.iter_mut().enumerate() {
        if i == release {
            assert!(flight.stage());
            if !powered {
                flight.set_throttle(0.);
            }
        }
        if tilt && i == release / 2 {
            flight.steer(0., 1., 0.);
        }
        if tilt && i == release + 5 {
            flight.steer(0., 0., 0.);
        }
        let before = flight.time;
        let start = Instant::now();
        flight.step(1. / 60.);
        *sample = start.elapsed().as_secs_f64() * 1000.;
        let work = flight.encounters;
        assert!(
            flight.time > before
                && !work.limited
                && flight.debris().iter().all(|d| d.time == flight.time),
            "release {release} powered {powered} tilt {tilt} tick {i} at {before} s {work:?}"
        );
        max_trials = max_trials.max(work.trials);
        if *sample > peak {
            peak = *sample;
            worst = i;
            trials = work.trials;
            casts = work.casts;
        }
    }
    times.sort_unstable_by(f64::total_cmp);
    println!(
        "{release},{powered},{tilt},{:.6},{},{},{:.4},{:.4},{:.4},{peak:.4},{worst},{trials},{casts},{max_trials},{copies},{}",
        flight.time,
        flight.debris().len(),
        flight.collision_count,
        times[TICKS / 2],
        times[TICKS * 95 / 100],
        times[TICKS * 99 / 100],
        craft.count()
    );
}

fn main() -> Result<(), &'static str> {
    let mut args = env::args().skip(1).peekable();
    let usage = "Use --all, [TICK] or --scale [TICK], with TICK from 1 through 894";
    let scale = args.next_if(|s| s == "--scale").is_some();
    let selected;
    let releases = match args.next().as_deref() {
        None => &[60][..],
        Some("--all") if !scale => RELEASES,
        Some(n) => {
            let t = n.parse::<usize>().map_err(|_| usage)?;
            if !(1..TICKS - 5).contains(&t) {
                return Err(usage);
            }
            selected = [t];
            &selected
        }
    };
    if args.next().is_some() {
        return Err(usage);
    }
    println!(
        "stage_tick,powered,steer,elapsed_s,debris,hits,median_ms,p95_ms,p99_ms,max_ms,worst_tick,trials_at_worst,casts_at_worst,max_trials,boosters,initial_parts"
    );
    let ring: &[u8] = if scale { &SYMMETRY } else { &[2] };
    for &copies in ring {
        let mut core = Craft::default().removed(8)?;
        let boosters = core.attach(
            Part::Booster,
            6,
            90,
            Part::Core.spec().wall_offset_cm,
            copies,
        )?;
        let (craft, _) = core.placed(
            Source::New(Part::Radial),
            Placement::UnderRing(boosters),
            true,
        )?;
        for &release in releases {
            for powered in [false, true] {
                for steer in [false, true] {
                    replay(&craft, release, powered, steer, copies);
                }
            }
        }
    }
    Ok(())
}
