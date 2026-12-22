# Restarting a rigid scene

Run `make headless` and read `target/headless/restart.txt`. To repeat just this
check with the locked dependencies already cached, use Rust and Cargo 1.95.0.

```sh
set -e
export RUSTC_WRAPPER=
export CARGO_TARGET_DIR="$(mktemp -d "${TMPDIR:-/tmp}/klone-restart.XXXXXXXX")"
/usr/bin/time -p cargo build --frozen --release --no-default-features --example checkpoint_restart
/usr/bin/time -p cargo build --frozen --release --no-default-features --example checkpoint_restart
probe="$CARGO_TARGET_DIR/release/examples/checkpoint_restart"
for i in 1 2 3 4 5 6 7 8 9 10; do "$probe"; done
/usr/bin/time -l "$probe"
```

The [supervisor](../../examples/checkpoint_restart.rs) retains a 665-byte
KMF v3 record after the first of two strikes. The origin is moving at
7.5 km/s near 150 Gm. The saved epoch is 1000000000000.975000000 s and the
impact cursor is 1. Three subprocesses run sequentially.

1. A worker rejects a record with centimetres in the metres field, exits
   with code 65 and emits no state.
2. A worker advances privately, requests an impossible buffer capacity
   and exits with code 75 before publishing. This exercises recovery from
   a failed reservation without exhausting system memory.
3. A new worker returns the exact checkpoint and 20 further 10 ms records.
   The supervisor compares every byte against uninterrupted integration.
   The cursor advances to 2 on step 6 and stays there.

## Local baseline

Apple M3 Max, 14 logical CPUs, 36 GiB memory, arm64 macOS 27.2.1 (26B131).
The release build took 11.09 s with an empty target and 0.10 s on a repeat
with no edits. One separate macOS `time -l` run reported 2,244,608 bytes
maximum resident set size and 1,311,080 bytes peak memory footprint. These
observations do not measure combined parent and child memory.

`first_correct_us` starts just before launching the replacement and stops
when the supervisor has read and checked the first full record. Ten runs
took 1979, 2022, 1830, 1581, 1547, 1488, 1615, 1496, 1522 and 1663 µs
(median 1598 µs). Build time, both failure probes, later steps and rendering
are excluded. The timing is informational. The check requires exact records
and exit statuses on every run.

The supervisor keeps the checkpoint in memory and each worker constructs
the same rigid scene. Editor state, full flight saves, first rendered frame
and long-run memory across edits remain separate checks.
