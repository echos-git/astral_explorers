// Standalone CPU experiment. Run with rustc --edition=2024 -O -C target-cpu=native origins.rs
// Each run takes a numeric block index. See run.py for paired measurements.
use std::{hint::black_box, time::Instant};
const SCALE: f64 = 1.0 / 1048576.0;
const POINTS: usize = 1000;
type Point<T> = [T; 3];
type Pair<T> = [Point<T>; 2];

struct Rng(u64);
impl Rng {
    fn sample(&mut self) -> i64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 38) as i64 - (1 << 25)
    }
}

trait Origin: Copy {
    fn delta(a: Self, b: Self) -> f32;
}
impl Origin for f64 {
    #[inline(always)]
    fn delta(a: Self, b: Self) -> f32 {
        (a - b) as f32
    }
}
impl Origin for i64 {
    #[inline(always)]
    fn delta(a: Self, b: Self) -> f32 {
        let d = match a.checked_sub(b) {
            Some(x) => x as f32,
            None => ((a as i128) - (b as i128)) as f32,
        };
        d * (SCALE as f32)
    }
}
#[derive(Copy, Clone)]
struct Bounded(i64);
impl Origin for Bounded {
    #[inline(always)]
    fn delta(a: Self, b: Self) -> f32 {
        // Only valid for inputs already proven to have a representable difference.
        (a.0 - b.0) as f32 * (SCALE as f32)
    }
}

// Read one pair of group origins, then translate N local points in the same basis.
#[cfg(not(split))]
#[inline(never)]
fn translate<T: Origin, const N: usize>(
    pairs: &[Pair<T>],
    src: &[[Point<f32>; N]],
    dst: &mut [[Point<f32>; N]],
    #[allow(unused)] deltas: &mut [Point<f32>],
) {
    for ([a, b], (input, output)) in pairs.iter().zip(src.iter().zip(dst)) {
        let d: Point<f32> = std::array::from_fn(|k| T::delta(a[k], b[k]));
        for (p, out) in input.iter().zip(output) {
            *out = std::array::from_fn(|k| p[k] + d[k]);
        }
    }
}

// A second build calculates one translation per pair, then calls the same
// compiled local loop for all three representations.
#[cfg(split)]
#[inline(never)]
fn prepare<T: Origin>(pairs: &[Pair<T>], deltas: &mut [Point<f32>]) {
    for ([a, b], out) in pairs.iter().zip(deltas.iter_mut()) {
        *out = std::array::from_fn(|k| T::delta(a[k], b[k]));
    }
}
#[cfg(split)]
#[inline(never)]
fn apply_local<const N: usize>(
    deltas: &[Point<f32>],
    src: &[[Point<f32>; N]],
    dst: &mut [[Point<f32>; N]],
) {
    for (d, (input, output)) in deltas.iter().zip(src.iter().zip(dst)) {
        for (p, out) in input.iter().zip(output) {
            *out = std::array::from_fn(|k| p[k] + d[k]);
        }
    }
}
#[cfg(split)]
#[inline(never)]
fn translate<T: Origin, const N: usize>(
    pairs: &[Pair<T>],
    src: &[[Point<f32>; N]],
    dst: &mut [[Point<f32>; N]],
    #[allow(unused)] deltas: &mut [Point<f32>],
) {
    prepare(pairs, deltas);
    apply_local(deltas, src, dst);
}

fn timed(reps: usize, mut once: impl FnMut()) -> f64 {
    for _ in 0..(reps / 8) {
        once();
    }
    let t = Instant::now();
    for _ in 0..reps {
        once();
    }
    t.elapsed().as_secs_f64() * 1e9 / reps as f64
}
const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];
fn test<const N: usize>(block: usize, r: &mut Rng) {
    let groups = POINTS / N;
    let mut raw = vec![[[0i64; 3]; 2]; groups];
    let mut local = vec![[[0.0f32; 3]; N]; groups];
    for [a, b] in &mut raw {
        for k in 0..3 {
            b[k] = 7_000_000 * (1 << 20) + r.sample();
            a[k] = b[k] + r.sample();
        }
    }
    for x in local.iter_mut().flatten().flatten() {
        *x = (r.sample() as f64 * SCALE) as f32;
    }
    let fp: Vec<_> = raw
        .iter()
        .map(|p| p.map(|v| v.map(|x| x as f64 * SCALE)))
        .collect();
    let safe: Vec<_> = raw.iter().map(|p| p.map(|v| v.map(Bounded))).collect();
    let mut dst = vec![[[0.0f32; 3]; N]; groups];
    let mut scratch = vec![[0.0f32; 3]; groups];
    translate(&fp, &local, &mut dst, &mut scratch);
    let reference = dst.clone();
    for &i in &ORDERS[block % 6] {
        dst.fill([[f32::NAN; 3]; N]);
        let reps = if N == 1 { 4000 } else { 22000 };
        let ns = match i {
            0 => timed(reps, || {
                translate(
                    black_box(&fp),
                    black_box(&local),
                    black_box(&mut dst),
                    &mut scratch,
                )
            }),
            1 => timed(reps, || {
                translate(
                    black_box(&raw),
                    black_box(&local),
                    black_box(&mut dst),
                    &mut scratch,
                )
            }),
            _ => timed(reps, || {
                translate(
                    black_box(&safe),
                    black_box(&local),
                    black_box(&mut dst),
                    &mut scratch,
                )
            }),
        };
        assert!(
            dst.iter()
                .flatten()
                .flatten()
                .zip(reference.iter().flatten().flatten())
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
        println!("{block},{N},{},{ns:.5}", ["f64", "checked", "bounded"][i]);
    }
}
fn main() {
    let block = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut r = Rng(1729 + block as u64);
    for i in ORDERS[(block / 6) % 6] {
        match i {
            0 => test::<1>(block, &mut r),
            1 => test::<50>(block, &mut r),
            _ => test::<500>(block, &mut r),
        }
    }
}
