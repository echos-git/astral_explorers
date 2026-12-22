# Measuring origin conversion on the M3 Max

This Rust experiment asks how much the origin representation changes the cost of producing 1,000 local positions. It compares three-component f64 origins with two i64 fixed-point variants at 2⁻²⁰ m per tick. All variants translate the same packed f32 coordinates in a shared basis.

- **checked** uses checked subtraction and falls back to widening if the difference overflows. The test inputs stay within range.
- **bounded** assumes that the difference fits. Only use this with an independently established bound.
- **f64** subtracts in metres before casting the displacement to f32.

Coordinates are centered at 7,000,000 m on each axis. The same exactly representable input positions are used for every variant, with differences within 32 m per axis. All three produce bit-identical f32 outputs on this test. Each batch has 1,000 pairs with one local point each, 20 pairs with 50 points each, or two pairs with 500 points each.

The **split** build computes translations into preallocated storage and uses the same compiled per-point loop for all formats at a given group size. Both stages are timed. The **fused** build lets Rust specialize the entire loop for each combination. Changes to vectorization and register allocation can affect the point loop in that build.

## Reproduce

Run from an unpacked directory with Python 3 and a Rust compiler supporting the 2024 edition. The first two commands only summarize existing CSV files. The last two recompile, time the workload and replace those CSV files.

```sh
python3 run.py --split --summary-only
python3 run.py --summary-only
python3 run.py --split
python3 run.py
```

Each mode uses 36 process runs with the orders of formats and group sizes balanced. One CSV row gives the mean nanoseconds per batch after warmup within that run. The summary reports medians and paired relative changes. A positive change means the integer version took longer. Bootstrap intervals resample the paired runs and describe only this experiment.

The test repeatedly reads warm arrays on one CPU thread with a native optimized build. There was no CPU affinity or frequency lock. It omits orbital propagation, fractional motion, frame rotation, collision tests, solver iterations, rendering and GPU work. Both paths use f32 for local data. It cannot estimate whole-frame speed or the gain versus using f64 for every point.
