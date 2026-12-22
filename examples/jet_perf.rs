//! Run with cargo run --release --example jet_perf. This times complete
//! 60 Hz flight intervals, including fuel, flex and orbital dynamics.
//! No frame queue, presentation work or per-tick logging in the sample.
use klone::{
    control::{Priority, Wrench},
    craft::Craft,
    flight::{Flight, Status, VALE_G, VALE_RADIUS, Vec3},
};
use std::time::Instant;

const COUNT: usize = 60_000;

fn abs_sum(v: Vec3) -> f64 {
    v.x.abs() + v.y.abs() + v.z.abs()
}

fn main() {
    let craft = Craft::decode(include_str!("vernier.craft")).unwrap();
    let mut start = Flight::try_new(&craft).unwrap();
    start.launch();
    start.set_throttle(0.);
    start.pos = Vec3::Y * (VALE_RADIUS + 100_000.);
    start.vel = Vec3::X * (VALE_G * VALE_RADIUS.powi(2) / start.pos.len()).sqrt();
    start.step(0.25);
    start.set_rcs(true);

    let mut seed = 123u32;
    let mut uniform = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(seed) * 2. / f64::from(u32::MAX) - 1.
    };
    let mut axis = || Vec3::new(uniform(), uniform(), uniform());
    let mut times = Vec::with_capacity(COUNT);
    let mut f = start.clone();
    for (scale, capped) in [(1000., false), (4000., false), (20_000., true)] {
        let mut limited = 0;
        let mut worst = 0.0_f64;
        let mut peak = 0.0_f64;
        let mut pivots = 0;
        for k in 0..COUNT {
            // Exercise four seconds of changing loads and mass before
            // resetting. Keep the pilot at the same orbital altitude.
            if k % 240 == 0 {
                f.clone_from(&start);
            }
            let cap = capped.then(|| 0.1 + (k % 151) as f64 / 10.);
            let demand = Wrench {
                force: axis() * scale,
                torque: axis() * scale,
            };
            f.set_rcs_supply(cap).unwrap();
            let priority = if k % 2 == 0 {
                Priority::Translation
            } else {
                Priority::Attitude
            };
            f.set_rcs_priority(priority);
            f.request_rcs(Some(demand)).unwrap();
            let begin = Instant::now();
            f.step(1. / 60.);
            times.push(begin.elapsed().as_secs_f64() * 1e6);
            assert_eq!(f.status, Status::Flying);
            let a = f.rcs_allocation().unwrap();
            assert!(
                !a.exhausted && a.flow <= cap.unwrap_or(f64::INFINITY),
                "{k} {a:?}"
            );
            let err = a.residual.force.len().max(a.residual.torque.len());
            let primary = |w: Wrench| match priority {
                Priority::Translation => abs_sum(w.force),
                Priority::Attitude => abs_sum(w.torque),
            };
            assert!(primary(a.residual) <= primary(demand) + 0.1, "{k} {a:?}");
            assert!(err.is_finite() && (capped || err < 0.01), "{k} {a:?}");
            limited += usize::from(err > 0.1);
            worst = worst.max(err);
            pivots = pivots.max(a.iterations);
            peak = peak.max(a.flow);
        }
        times.sort_unstable_by(f64::total_cmp);
        println!(
            "{COUNT} intervals | scale {scale:.0} | capped {capped} | limited {limited} | max residual {worst:.4e} | peak {peak:.4} kg/s | max pivots {pivots} | p50 {:.2} p99 {:.2} max {:.2} µs",
            times[COUNT / 2],
            times[COUNT * 99 / 100],
            times[COUNT - 1]
        );
        times.clear();
    }
}
