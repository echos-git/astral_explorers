//! cargo run --release --example parts_perf
//! Keep the same ten handles and Kestrel workload when comparing catalogues.
use astral_explorers::craft::{Craft, Instance, Part};
use astral_explorers::flight::Flight;
use std::{hint::black_box, time::Instant};

fn bench<R>(name: &str, n: usize, mut f: impl FnMut() -> R) {
    let mut samples = [0.; 7];
    for _ in 0..n {
        black_box(f());
    }
    for elapsed in &mut samples {
        let start = Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        *elapsed = start.elapsed().as_nanos() as f64 / n as f64;
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "{name} ({n}x) median {:.2} ns, range [{:.2}, {:.2}]",
        samples[3], samples[0], samples[6]
    );
}

fn main() {
    println!(
        "bytes Part={} optional={} Instance={}",
        size_of::<Part>(),
        size_of::<Option<Part>>(),
        size_of::<Instance>()
    );
    let craft = Craft::default();
    let report = craft.check();
    let parts: Vec<_> = report.instances().iter().map(|v| v.part).collect();
    println!(
        "mass={} delta_v={} instances={}",
        report.mass,
        report.dv,
        parts.len()
    );
    bench(
        "scan Kestrel widths, wet masses and actions",
        4_000_000,
        || {
            let mut mass = 0.;
            let mut width = 0.;
            let mut staged = 0;
            for &part in black_box(parts.as_slice()) {
                let s = part.spec();
                mass += s.dry + s.fuel;
                width += s.width;
                staged += usize::from(part.stageable());
            }
            (mass, width, staged)
        },
    );
    bench("Kestrel check", 25_000, || black_box(&craft).check());
    bench("Kestrel flight setup", 3_000, || {
        Flight::try_new(black_box(&craft)).unwrap()
    });
}
