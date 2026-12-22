# Part catalogue performance

Use the release headless probe to separate catalogue startup from work after initialization. Build it with `cargo build --locked --release --no-default-features --example parts_perf`. Run `target/release/examples/parts_perf --startup-only` to stop after the first assembly report. Omit the flag to also measure warmed scans of Kestrel’s ten handles, assembly validation, flight construction and 10,000 consecutive 60 Hz guided ticks after 60 warmup ticks.

The probe reports nanoseconds per operation. `init_ns` times the first catalogue access. `ready_ns` includes that access, default design construction and its first report. `process_ns` is measured by the parent from spawn through exit, including the probe’s fingerprint and output. Runs use fresh processes with normal OS file caching. These measurements exclude opening the window, Metal initialization, model and texture streaming, and the time to compile either program.

For the comparison, save a copy of the compiled probe for each of the two build-time catalogues. Supply those binaries, the runtime probe and the extra manifest to the runner. The output CSV path must be new.

```sh
python3 benchmarks/parts/compare.py static-stock static-extra dynamic target/ksp/parts.toml target/parts.csv
```

The runner interleaves 30 paired process blocks per catalogue with balanced execution order. It checks a fingerprint of the ordered codes, masses, thrust ratings and launch report. It reports the median and nearest-rank p95 of process samples and a 95% interval for the paired median difference from 10,000 bootstrap resamples. Tick samples are averages over a flight segment, so the p95 describes variation between runs.
