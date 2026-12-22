# Paired rover physics

Run the [mixed controls](../../examples/rover_stress.rs) with a fixed seed,
two rovers and six 30 s courses. Each timed tick includes both commands, all
solver trials and retries, accepted movement, damage and extraction of both
instrument views. Rendering, the worker queue, checkpointing and disk access
are outside the timer. The 5 ms count highlights the tail. This workload
alone cannot establish the [whole frame budget](../../design/validation.md).

Build the baseline and candidate in separate directories with the **same**
example source. For the first baseline at `0bb75d5`, copy this revision's
`examples/rover_stress.rs` into that checkout to add trace output.
Do the following in each checkout with Rust and Cargo 1.95.0.

```sh
RUSTC_WRAPPER= cargo build --frozen --release --example rover_stress
target/release/examples/rover_stress 6 pair
```

Run the state comparison separately. The first command requires a new
file. Each entry is a little-endian 32-bit length followed by the entire
[track checkpoint](../../src/road_checkpoint.rs) after that control tick.
Compare on the same target with the same format versions. No state or
reference answers come from the candidate when recording the baseline.

```sh
set -o pipefail
"$BASE/target/release/examples/rover_stress" 6 pair --trace baseline.ktr
target/release/examples/rover_stress 6 pair --trace - | cmp baseline.ktr -
```

## M3 Max, 14 CPU cores, 36 GiB, macOS 27.2.1, arm64

Observed microseconds per tick for a release run. All 10,800 KTR v1
records matched byte for byte (165,787,840 bytes). Course 3, tick 377
(zero based) had the longest tick in both runs. It spans 28 groups of
impacts and many short substeps. Peak tire intrusion was 0.02230 mm.

| Solver | Median | p95 | p99 | Maximum | Over 5 ms |
|---|---:|---:|---:|---:|---:|
| General projection, `0bb75d5` | 278.71 | 1400.12 | 3640.92 | 13848.67 | 39 |
| Rigid guide projection | 230.08 | 1081.75 | 2621.21 | 10857 | 12 |

The guide already models motors and steering with independent joints.
There are no implicit shell modes or prescribed surface velocities to
update during contact projection. Fixed supports still contribute their
velocity at the contact point. The contact order, iteration cap, impact
search and friction law are unchanged.
