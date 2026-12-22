# Flight checkpoints

Press **Esc** in flight or on the map, then **S**. Wait for the saved
generation number. To load from a new launch or a later point in a
flight, open the menu and press **L**. The replacement stays in the menu.
Close it with **Esc**. If the pilot was paused or waiting at a maneuver
node, the ordinary pause or node controls still apply. Closing the menu
before a load completes cancels that request.

**Reset to launch pad** uses the saved flight's design. **Return to
assembly** leaves the current bay design available for editing. The
one flight slot is independent of craft files, ground test exports and
rover runs. Look in `~/Library/Application Support/Astral Explorers/Flight`.

## What a save contains

A pause sends a suspension command to the single physics writer, which
neutralizes held controls. Save requests travel through the same FIFO.
The writer copies the session only on request. Neither command history
nor performance counters have to be serialized for a normal display
update. File I/O, validation, replay and starting a replacement writer
run on the storage thread. The main thread polls one private receiver
and replaces the entire mission together at a frame boundary.

- The [KMR v1 recording](FORMAT.md) stores both launch designs, the
  departure, the complete prefix of control ticks, commands, terrain
  edits and program source. Replaying this prefix also reconstructs
  state such as the solver history and a sleeping pilot program.
- The [boundary check](../../src/flight_state.rs) compares the replayed
  craft and debris with the original writer. It includes SI samples,
  attitude, angular momentum, coast epochs, topology, last collision
  and collision count, control state, mass, per-part stores, damage,
  gear, loads and terrain. It never feeds those readings back as forces
  or reissues impacts.
- The [display](../../src/flight_save.rs) stores the view, both cameras,
  sampled trail, focus, maneuver nodes and selection, burn cue,
  translation key layout and instrument switches. Forecasts and
  instrument histories rebuild. Pointer drags, file requests and debug
  timers do not carry over. Graphics preferences stay with the app.

After a successful save or load, the current mission retains at most one
immutable session for quick retries. Even a cache hit rereads the
current generation, checks the whole input log for equality, compares
the boundary and decodes the display. A fresh process replays from the
start and can report progress every 64 control ticks. Cold load time
therefore depends on flight duration and complexity.

## KFS v1 layout and limits

A [KMS v1 slot](../../src/checkpoint.rs) wraps the four bytes `KFS` and
version byte 1, followed by three length-prefixed blobs in the order
above. The lengths are little-endian u32. KMR is bounded at 64 MiB and
24 hours of 60 Hz control ticks. The checked state can occupy at most
1 MiB. The display can occupy 256 KiB with up to 1,024 trail samples
and 4,096 maneuver nodes. Integers use fixed widths and floating point
values are little-endian f64. The state blob begins with mission seconds.
A recording limit stops further saves without stopping play.

The files `0.kms` and `1.kms` alternate. A short write or failed
checksum can fall back to the previous generation. A locked directory,
unreadable file, incompatible schema or catalogue, impossible replay or
different physical boundary reports an error and leaves the current
mission in place. Checkpoints require the same simulation model.
There is no conversion of earlier formats.

```sh
RUSTC_WRAPPER= cargo test --frozen --bin astral-explorers mission::files::
RUSTC_WRAPPER= cargo test --frozen --bin astral-explorers mission::save::
```

## Live flight timing

```sh
RUSTC_WRAPPER= ASTRAL_EXPLORERS_RELOADS=100 cargo test --frozen --release \
  --bin astral-explorers t09_live_flight_reloads -- --ignored --nocapture
```

The [measurement rows](reloads.csv.gz) are from an M3 Max with 36 GiB
on macOS 27.2.1 (26B131), Rust 1.95.0, release build. A live mission
uses its own temporary directory. In each scene the probe checks the
visible pose, requests a checkpoint back from the new writer and compares
the entire record with the original. All 801 operations matched. These
runs exclude rendering. The test polls for completion without waiting
for a display refresh. A player sees the result on the next menu frame.

Times are milliseconds. Request and publish measure caller work on
opposite sides of the file job. Total elapsed time includes scheduling.

| Operation | Count | Request p99 | Publish p99 | Total p50 | Total p95 | Max total |
|---|---:|---:|---:|---:|---:|---:|
| Save | 300 | 0.0154 | 0.0128 | 3.980 | 4.736 | 7.797 |
| Cached load | 300 | 0.0222 | 0.0144 | 0.127 | 0.198 | 0.283 |
| Impact from disk | 100 | 0.0135 | 0.0159 | 9.800 | 9.949 | 10.193 |
| Avoidance from disk | 100 | 0.0111 | 0.0139 | 0.834 | 0.868 | 0.911 |

One uncached load of the lunar mission took 4,024.757 ms for 1,289,236
ticks. The request took 0.0247 ms and publication took 0.0101 ms.
This is a single observation. The test also repeated 100 warm loads
and saves for that mission. Resident memory started at 8.38 MiB,
reached 11.19 MiB and ended at 11.16 MiB. The readings are process
samples after each verification and exclude transient peaks. These
recordings use default views. The separate menu tests exercise a live
map with two burns, terrain edits, camera switches, stage cuts, a
parked warp and a different craft in the editor.
