//! cargo run --release --example physics_perf
//! Median CPU costs for fixed live ticks and reusable presentation buffers.
use klone::{
    craft::{Craft, Part},
    flight::Flight,
};
use std::{hint::black_box, time::Instant};

fn measure(name: &str, n: usize, mut sample: impl FnMut()) {
    let mut times = [0.; 9];
    for time in &mut times {
        let start = Instant::now();
        for _ in 0..n {
            sample();
        }
        *time = start.elapsed().as_secs_f64() * 1e6 / n as f64;
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{name}   median {:.3} µs   range {:.3}–{:.3} µs",
        times[4], times[0], times[8]
    );
}

fn scenario(label: &str, source: &Flight) {
    let mut buffer = source.clone();
    measure(&format!("{label} snapshot"), 3000, || {
        buffer.clone_from(black_box(source));
        black_box(&buffer);
    });
}

fn main() {
    let mut pilot = Flight::try_new(&Craft::default()).unwrap();
    pilot.set_autopilot(true);
    pilot.launch();
    pilot.step(12.);
    scenario("Kestrel ascent", &pilot);
    let mut f = pilot.clone();
    measure("Kestrel ascent (per 60 ticks)", 40, || {
        f.clone_from(&pilot);
        for _ in 0..60 {
            f.step(1. / 60.);
        }
        black_box(&f);
    });
    pilot.stage();
    scenario("Kestrel after staging", &pilot);

    let mut column = Craft::empty();
    for i in 0..64 {
        column
            .insert(if i % 2 == 0 { Part::Tank } else { Part::Split }, i)
            .unwrap();
    }
    let stack = Flight::try_new(&column).unwrap();
    println!(
        "{} parts, {} baked stages",
        column.count(),
        stack.stages().len()
    );
    scenario("Tall stack", &stack);
}
