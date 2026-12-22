//! Run with cargo run --release --example control_perf.
//! One reused allocation workspace. Timing excludes demand synthesis.
use astral_explorers::{
    control::{Jet, Mixer, Priority, Wrench},
    flight::Vec3,
};
use std::{hint::black_box, time::Instant};

const TRIALS: usize = 2048;
fn main() {
    for n in [2, 16, 128] {
        for parallel in [true, false] {
            let mut mixer = Mixer::default();
            let mut jets = Vec::with_capacity(n);
            let mut out = vec![0.; n];
            let mut ns = Vec::with_capacity(TRIALS);
            let mut max_iter = 0;
            let mut worst = 0_f64;
            let mut stops = 0;
            let mut seed = 12_u32;
            let mut draw = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                f64::from(seed) / f64::from(u32::MAX)
            };
            for sample in 0..=TRIALS {
                let mut request = Wrench::default();
                let mut feed = 0.;
                jets.clear();
                let center = Vec3::Y * (draw() - 0.5);
                for i in 0..n {
                    let axis = if parallel {
                        Vec3::X
                    } else {
                        Vec3::new(draw() - 0.5, draw() - 0.5, draw() - 0.5).normalized()
                    };
                    let arm = if parallel {
                        Vec3::Y * (if i % 2 == 0 { 1. } else { -1. })
                    } else {
                        Vec3::new(4. * draw() - 2., 4. * draw() - 2., 4. * draw() - 2.)
                    } - center;
                    let cost = 0.0003 + 0.0002 * draw();
                    let cap = 1. + 9. * draw();
                    jets.push(Jet::new(arm, axis, cap, cost));
                    let actual = cap * draw();
                    let force = axis * actual;
                    request.force = request.force + force;
                    request.torque = request.torque + arm.cross(force);
                    feed += cost * actual;
                }
                let priority = if sample % 2 == 0 {
                    Priority::Attitude
                } else {
                    Priority::Translation
                };
                let start = Instant::now();
                let result = black_box(mixer.allocate(&jets, request, priority, feed, &mut out));
                if sample != 0 {
                    ns.push(start.elapsed().as_nanos());
                }
                let error = result
                    .residual
                    .force
                    .len()
                    .max(result.residual.torque.len());
                worst = worst.max(error);
                stops += result.exhausted as usize;
                max_iter = max_iter.max(result.iterations);
                assert!(
                    out.iter().all(|x| x.is_finite() && *x >= 0.)
                        && error.is_finite()
                        && result.flow <= feed
                );
            }
            ns.sort_unstable();
            let us = |i| ns[i] as f64 / 1000.;
            println!(
                "{n:>3} {:<8} p50 {:>8.3}  p99 {:>8.3}  max {:>8.3} µs   max iters {max_iter}   stops {stops}  worst residual {worst:.3e}",
                if parallel { "parallel" } else { "skew" },
                us(TRIALS / 2),
                us(TRIALS * 99 / 100),
                us(TRIALS - 1)
            );
            assert!(stops == 0 && worst < 1e-7);
        }
    }
}
