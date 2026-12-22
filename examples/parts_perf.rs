//! One fresh process per sample. See benchmarks/parts/README.md.
use astral_explorers::craft::{Craft, PARTS};
use astral_explorers::flight::Flight;
use std::{hint::black_box, time::Instant};

fn time<R>(n: usize, mut f: impl FnMut() -> R) -> f64 {
    for _ in 0..n / 10 {
        black_box(f());
    }
    let start = Instant::now();
    for _ in 0..n {
        black_box(f());
    }
    start.elapsed().as_nanos() as f64 / n as f64
}

fn main() {
    let start = Instant::now();
    let catalogue = black_box(&PARTS[..]);
    let init_ns = start.elapsed().as_nanos();
    let craft = Craft::default();
    let report = black_box(&craft).check();
    let ready_ns = start.elapsed().as_nanos();

    // Confirm tile order, mass and launch performance before comparing timings.
    let n = catalogue.len();
    let fingerprint =
        catalogue
            .iter()
            .fold(report.mass.to_bits() ^ report.dv.to_bits(), |acc, part| {
                let s = part.spec();
                acc.rotate_left(11) ^ u64::from(s.code) ^ s.dry.to_bits() ^ s.thrust.to_bits()
            });
    let startup = format!("n={n} fingerprint={fingerprint} init_ns={init_ns} ready_ns={ready_ns}");
    if std::env::args().nth(1).as_deref() == Some("--startup-only") {
        println!("{startup}");
        return;
    }

    let handles: Vec<_> = report.instances().iter().map(|v| v.part).collect();
    let scan = time(1_000_000, || {
        let (mut mass, mut width, mut staged) = (0., 0., 0);
        for &part in black_box(handles.as_slice()) {
            let s = part.spec();
            mass += s.dry + s.fuel;
            width += s.width;
            staged += usize::from(part.stageable());
        }
        (mass, width, staged)
    });
    let assembly = time(2_000, || black_box(&craft).check());
    let setup = time(500, || Flight::try_new(black_box(&craft)).unwrap());

    let mut flight = Flight::try_new(&craft).unwrap();
    flight.set_autopilot(true);
    flight.launch();
    for _ in 0..60 {
        flight.step(1. / 60.);
    }
    let start = Instant::now();
    for _ in 0..10_000 {
        flight.step(1. / 60.);
    }
    let tick = start.elapsed().as_nanos() as f64 / 10_000.;
    assert!(flight.altitude().is_finite() && flight.time > 160.);
    println!(
        "{startup} scan_ns={scan:.3} assembly_ns={assembly:.3} setup_ns={setup:.3} tick_ns={tick:.3}"
    );
}
