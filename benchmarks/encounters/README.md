# Encounter benchmark

Run the release timing probe without a display.

```sh
cargo test --locked --release --lib warp_population -- --ignored --nocapture
cargo test --locked --lib t02_fleet -- --nocapture
```

The [fixture](../../src/warp_fixture.rs) starts with a tank and separator and places copies of the separated part on circular coasts. Bodies have live attitude, thermal and collision state. This isolates distant traffic without raising the assembly limit. There is no rendering, networking or input processing in the measurements.

## Clear paths

Use a pilot at 1,800 km radius around Vale. On distinct shells, part *i* is 1,750 *i* metres farther out at a phase of 0.61803398875 *i* turns. On the shared shell, phase is *i* / (*n* + 1) turns. Distinct radii give a lower bound on separation. On the shared shell the angular differences are constant. Repeat in XY and YZ. The latter defeats a fixed X sweep.

The table reports local M3 Max medians of seven independent calls starting with empty search caches. Construction and cloning are outside the timer. The first call advances one 60 Hz tick, including a search as far as the 64 s track horizon. The second requests 64 s at the 1,000× setting, including the actual advance of every body. Each scene has 1,000 distant objects and one pilot. The test also runs 10 and 63 distant objects.

| Scene | Prior tick (µs) | Adaptive tick (µs) | Adaptive seek (µs) | Pairs overlapping the chosen axis |
|---|---:|---:|---:|---:|
| Distinct XY | 545 | 338 | 596 | 7,019 |
| Distinct YZ | 5,067 | 357 | 628 | 7,019 |
| Shared XY | 509 | 336 | 584 | 16,092 |
| Shared YZ | 4,827 | 373 | 612 | 16,092 |

At `1bd66f0` all four long seeks spent the 4,096-interval budget at time zero. The old tick sent 8,462, 500,500, 19,405 and 500,500 pairs respectively to the curved search. With [adaptive screening](../../src/intercept.rs) simultaneous separation excludes the remaining pairs without any curved intervals or casts. Every seek reaches 64 s. The budget is unchanged. The probe prints maximum times as well as medians. These isolated calls do not measure the full FLEET workload or long-run frame percentiles.

## Offscreen crossing

Put the last part on the pilot's orbit in the opposite direction with coincident centres at 32 s. For angular speed *w* and radius *R*, centre separation before the meeting is 2 *R* sin(*w* (32 − *t*)). Their direction of separation stays fixed. The parallel cylinders point along X. Require a hit when their cap intervals first overlap for XY, or when the transverse separation reaches the sum of radii for YZ. Check the first impact time within 50 ns, the closing speed within 1 µm/s and the clock of every body at the event.

Both 1,001-body Vale flights find the correct pair with 37 curved intervals and one detailed cast. A smaller ten-body control repeats the YZ encounter around both primaries. It stops on the first encounter at 31.999054053897 s around Vale and 31.993034799705 s around Lune for strides of 1, 20 and 3,840 ticks. Use the stride to control observation cadence with event stopping enabled. There is no new selectable warp rate. Dynamic powered traffic, articulated motion and full multi-vehicle playback remain separate checks.
