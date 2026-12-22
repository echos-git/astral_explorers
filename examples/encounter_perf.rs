//! Optional independent closed-form casts. Run in release mode, outside
//! the regular test loop. The reference expands a box or a cylinder
//! by the projectile radius and solves the cross-section at fixed Y, Z.
use astral_explorers::{
    encounter::{Path, Piece, Sweep, sweep},
    flight::Vec3,
};
use std::{hint::black_box, time::Instant};

const SPEED: f64 = 20_000.;
const N: usize = 40_000;

fn trial(label: &str, box_target: bool, rocket: bool) {
    let mut seed = 94_u64;
    let mut unit = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let target = Path {
        piece: if box_target {
            Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(1.3, 1.75, 1.3))
        } else {
            Piece::tapered(Vec3::ZERO, Vec3::Y, 3.5, 1.3, 1.3)
        },
        center: Vec3::ZERO,
        velocity: Vec3::ZERO,
        spin: Vec3::ZERO,
    };
    let mut cases = Vec::with_capacity(N);
    for _ in 0..N {
        let r = 0.05 + unit();
        let y = 2.8 * (2. * unit() - 1.);
        let z = 2.5 * (2. * unit() - 1.);
        let path = Path {
            piece: if rocket {
                Piece::tapered(Vec3::ZERO, Vec3::Y, 0.66, r, r)
            } else {
                Piece::sphere(Vec3::ZERO, r)
            },
            center: Vec3::new(-6., y, z),
            velocity: Vec3::X * SPEED,
            spin: Vec3::ZERO,
        };
        let excess_y = (y.abs() - 1.75).max(0.);
        let reach = if rocket {
            if excess_y > 0.33 { None } else { Some(r) }
        } else if excess_y <= r {
            Some((r * r - excess_y * excess_y).sqrt())
        } else {
            None
        };
        let expected = reach.and_then(|radial| {
            let x = if box_target {
                1.3 + (radial * radial - (z.abs() - 1.3).max(0.).powi(2)).sqrt()
            } else {
                ((1.3 + radial).powi(2) - z * z).sqrt()
            };
            x.is_finite().then_some((6. - x) / SPEED)
        });
        cases.push((path, expected));
    }
    let mut error = 0.0_f64;
    let mut hits = 0;
    let start = Instant::now();
    for &(path, expected) in black_box(&cases) {
        match (sweep(path, target, 0.001), expected) {
            (Sweep::Clear, None) => {}
            (Sweep::Hit(touch), Some(time)) => {
                let dt = (time - touch.time).abs();
                error = error.max(dt * SPEED);
                assert!(dt <= 1e-6 && dt * SPEED <= 0.001);
                hits += 1;
            }
            (actual, _) => panic!("{actual:?} at {path:?}, expected {expected:?}"),
        }
    }
    let ns = start.elapsed().as_secs_f64() * 1e9 / N as f64;
    println!(
        "{label}: {N} sweeps, {hits} hits, {:.3} µm worst travel error, {ns:.1} ns/query",
        error * 1e6
    );
}

fn main() {
    trial("sphere / box", true, false);
    trial("sphere / cylinder", false, false);
    trial("parallel cylinders", false, true);
}
