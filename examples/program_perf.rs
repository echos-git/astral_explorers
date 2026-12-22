//! Interpreter-only timing. Build and parse once. Run the same vehicle
//! snapshot through independent controller instances with distinct memory.
use astral_explorers::{
    control::program::{Fault, Memory, Program},
    craft::Craft,
    flight::Flight,
};
use std::{hint::black_box, time::Instant};

fn main() {
    let craft = Craft::decode(include_str!("vernier.craft")).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.orbit_test();
    for (name, source, fault) in [
        ("slide", include_str!("vernier.pilot"), None),
        (
            "sensors",
            "m0 = sum(temperature * jet) / parts\nm1 = clearance\nm2 = max(abs(wx), abs(wy))\nfx = clamp(-vz * mass, -1000, 1000)",
            None,
        ),
        (
            "nested",
            "throttle = 1\nm1 = sum(sum(propellant))",
            Some(Fault::Visits),
        ),
    ] {
        let p = Program::compile(source).unwrap();
        let mut slots = [Memory::default(); 128];
        let mut times = Vec::with_capacity(2000);
        let mut peak = 0;
        for _ in 0..2000 {
            let start = Instant::now();
            for m in &mut slots {
                match black_box(p.evaluate(black_box(&f), 6., *m)) {
                    Ok(out) => {
                        assert!(fault.is_none());
                        peak = peak.max(out.work.units);
                        *m = out.memory;
                    }
                    Err(e) => assert_eq!(Some(e.fault), fault),
                }
            }
            times.push(start.elapsed().as_secs_f64() * 1e6);
        }
        times.sort_unstable_by(f64::total_cmp);
        println!(
            "{name}: 128 pilots | 2000 batches | max completed work {peak} | p50 {:.2} p99 {:.2} max {:.2} µs",
            times[1000], times[1980], times[1999]
        );
    }
}
