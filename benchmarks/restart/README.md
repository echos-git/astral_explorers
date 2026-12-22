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

The [first supervisor](../../examples/checkpoint_restart.rs) publishes the
initial state and a second checkpoint after the first of two strikes. It
exits with code 76 while holding the writer lock, one unpublished step later.
The successor opens the [store](../../src/checkpoint.rs) in the temporary
directory. It checks generation 2 against an independent uninterrupted run.
The 681-byte KMF v4 payload has a moving origin at 7.5 km/s near 150 Gm,
epoch 1000000000000.975000000 s and impact cursor 1. Three workers then run
sequentially using the recovered record.

1. A worker rejects a record with centimetres in the metres field, exits
   with code 65 and emits no state.
2. A worker advances privately, requests an impossible buffer capacity
   and exits with code 75 before publishing. This exercises recovery from
   a failed reservation without exhausting system memory.
3. A new worker returns the exact checkpoint and 20 further 10 ms records.
   The supervisor compares every byte against uninterrupted integration.
   The cursor advances to 2 on step 6 and stays there.

## Local baseline at `15c2e4e` (KMF v3)

Apple M3 Max, 14 logical CPUs, 36 GiB memory, arm64 macOS 27.2.1 (26B131).
The release build took 11.38 s with an empty target and 0.10 s on a repeat
with no edits. One separate macOS `time -l` run reported 2,244,608 bytes
maximum resident set size and 1,327,488 bytes peak memory footprint. These
observations do not measure combined parent and child memory.

`first_correct_us` starts just before launching the replacement and stops
when the supervisor has read and checked the first full record. Ten runs
took 2048, 1813, 1668, 1990, 1785, 1822, 1787, 1779, 1729 and 1899 µs
(median 1800 µs). Build time, disk operations, the two failed workers,
later steps and rendering are excluded. The timing is informational. The
check requires exact records and exit statuses on every run.

`cargo test --locked --lib checkpoint::tests` exercises competing writers,
rewinds, wrong revisions, interrupted writes and damaged slots. Each worker
constructs the same rigid scene. Editor state, full flight saves, first
rendered frame and long-run memory across edits remain separate checks.

## Checksum cost

Compare hardware and portable KMS checksum paths on the M3 Max. Use the
default macOS arm64 target and a second build without its CRC feature.

```sh
RUSTC_WRAPPER= cargo test --frozen --release --lib checkpoint::tests -- --include-ignored --nocapture
RUSTC_WRAPPER= RUSTFLAGS=-Ctarget-feature=-crc cargo test --frozen --release --lib checkpoint::tests -- --include-ignored --nocapture
```

Both builds passed the eight selected tests, including CRC-32 reference
values from zlib for all possible tail lengths. Over 10,000 checks of one
15,226-byte paired track record, the portable path took 104.71 µs median
and 122.83 µs p95. The hardware path took 1.58 µs median and 1.63 µs p95.
These times exclude serialization, slot I/O and synchronization.

## Track rendering

Build the desktop game and compare one neutral frame on the two sides
of a process exit. Use the same physical content and graphics settings.
Neither command needs an interactive window or an existing save.

```sh
set -e
RUSTC_WRAPPER= cargo build --frozen --release --bin klone
dir="$(mktemp -d "${TMPDIR:-/tmp}/klone-test-track.XXXXXXXX")"
target/release/klone --capture "$dir/first.png" track 8.6 pair --save "$dir/run"
target/release/klone --capture "$dir/resumed.png" track resume "$dir/run"
cmp "$dir/first.png" "$dir/resumed.png"
```

On the M3 Max both commands reported generation 1, tick 516, time 8.6 s,
impact cursor 527, topology revisions [1, 1] and both links disconnected.
The 15,910-byte KMS slot includes the view and driver state. Both 1440 × 900
Metal PNGs matched byte for byte. `cargo test --frozen --bin klone drive::`
also checks different camera angles and zoom, four lanes, stale authority,
a same-size unit change and 13 more control samples.
