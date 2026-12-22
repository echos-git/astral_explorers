# Encounter benchmark

Run the release timing probe without a display.

```sh
cargo test --locked --release --lib warp_population -- --ignored --nocapture
cargo test --locked --lib t02_fleet -- --nocapture
```

The [fixture](../../src/warp_fixture.rs) starts with a tank and separator and places copies of the separated part on circular coasts. Bodies have live attitude, thermal and collision state. This isolates distant traffic without raising the assembly limit. There is no rendering, networking or input processing in the measurements.

## Clear paths

Use a pilot at 1,800 km radius around Vale. On distinct shells, part *i* is 1,750 *i* metres farther out at a phase of 0.61803398875 *i* turns. On the shared shell, phase is *i* / (*n* + 1) turns. Distinct radii give a lower bound on separation. On the shared shell the angular differences are constant. Repeat in XY and YZ. The latter defeats a fixed X sweep.

The table records the first adaptive sweep at `95954f5` and its baseline. Values are local M3 Max medians of seven independent calls starting with empty search caches. Construction and cloning are outside the timer. The first call advances one 60 Hz tick, including a search as far as the 64 s track horizon. The second requests 64 s at the 1,000× setting, including the actual advance of every body. Each scene has 1,000 distant objects and one pilot. The test also runs 10 and 63 distant objects.

| Scene | Prior tick (µs) | Adaptive tick (µs) | Adaptive seek (µs) | Pairs overlapping the chosen axis |
|---|---:|---:|---:|---:|
| Distinct XY | 545 | 338 | 596 | 7,019 |
| Distinct YZ | 5,067 | 357 | 628 | 7,019 |
| Shared XY | 509 | 336 | 584 | 16,092 |
| Shared YZ | 4,827 | 373 | 612 | 16,092 |

At `1bd66f0` all four long seeks spent the 4,096-interval budget at time zero. The old tick sent 8,462, 500,500, 19,405 and 500,500 pairs respectively to the curved search. With [adaptive screening](../../src/intercept.rs) simultaneous separation excludes the remaining pairs without any curved intervals or casts. Every seek reaches 64 s. The budget is unchanged. The probe prints maximum times as well as medians. These isolated calls do not measure the full FLEET workload or long-run frame percentiles.

## Offscreen crossing

Put the last part on the pilot's orbit in the opposite direction with coincident centres at 32 s. For angular speed *w* and radius *R*, centre separation before the meeting is 2 *R* sin(*w* (32 − *t*)). Their direction of separation stays fixed. The parallel cylinders point along X. Require a hit when their cap intervals first overlap for XY, or when the transverse separation reaches the sum of radii for YZ. Check the first impact time within 50 ns, the closing speed within 1 µm/s and the clock of every body at the event.

Both 1,001-body Vale flights find the correct pair with 31 curved intervals and one detailed cast. A smaller ten-body control repeats the YZ encounter around both primaries. It stops on the first encounter at 31.999054053897 s around Vale and 31.993034799705 s around Lune for strides of 1, 20 and 3,840 ticks. Use the stride to control observation cadence with event stopping enabled. There is no new selectable warp rate. Dynamic powered traffic, articulated motion and full multi-vehicle playback remain separate checks.


## Close formation

The formation row of `warp_population` places the same bodies 10 m apart along one prograde circular track. At `95954f5`, 64 bodies or more exhausted the search budget before advancing. With 1,001 bodies an ordinary tick took 20.72 ms median over five runs, including 610,773 curved intervals. After bounding relative acceleration it took 0.308 ms median over seven runs. The 64 s seek took 0.512 ms. The chosen axis admitted 1,478 pairs. All passed the simultaneous gap check without a curved subdivision.

For conics sharing one primary until the common horizon, the maximum difference in accelerations scales with the distance between the two paths. The [bound](../../src/intercept.rs) includes a curvature allowance between endpoints. Apply it relative to the pilot only when this tightens every sweep. A second bound applies to each surviving pair. The world still advances on its original conics.

`cargo test --locked --lib t02_formation -- --nocapture` puts a separator on a slightly larger orbit inclined by 0.035 radians. At ±32 s from closest approach, both radial Y gaps exceed the tank diameter. The paths with 1 mm of transverse overlap at closest approach touch on the flat ends at 31.9607262668 s. Moving the outer orbit 2 mm farther out leaves the whole 64 s clear.
