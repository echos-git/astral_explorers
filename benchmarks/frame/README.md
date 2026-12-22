# Full-panel frame timing

On macOS, build with `cargo build --release --locked`. The optional profile uses the regular capture arguments for the starting view. Run both tests with the same scene and build.

```sh
KLONE_PROFILE=300 target/release/klone --capture target/ascent.png flight 45 >target/offscreen.csv
KLONE_PROFILE=300 KLONE_PRESENT=1 target/release/klone --capture target/ascent.png flight 45 >target/present.csv
```

Each run advances the simulation by a fixed 1/60 s per callback, discards 30 warmup frames, then records 1–36,000 requested frames. Use `pad`, `flight 300`, or `map 1500` for other views. The logical canvas is 1728 × 1117 points. Each frame checks color, depth and output textures against 3456 × 2234. The serial test waits after every submission, then saves the last frame as a PNG outside the timed region. Presentation opens a temporary borderless window on the built-in display when available, requests 60 Hz, ignores manual flight controls, drains the asynchronous callbacks and closes automatically. Its capture path argument is unused. A stalled run with no progress for five seconds fails.

CSV rows follow submission order. Times are milliseconds. `callback_ms` includes simulation, terrain, forecasts and UI. `submit_ms` covers buffer waits, uploads, encoding and commit. `gpu_ms` measures the command buffer's GPU start to end. `ready_ms` goes from frame start through GPU completion, including drawable acquisition and any queued work. `in_flight` counts submitted frames including this one whose GPU work was unfinished at commit. `patches` counts terrain instances.

Offscreen `end_to_end_ms` runs from callback start through the completed GPU wait. Onscreen it runs from drawable acquisition start to actual presentation, including queue latency. `gpu_end_ms` and `presented_ms` use the first measured frame's start as origin. `interval_ms` measures successive presentations including the last warmup frame. Zero presentation fields mean offscreen or dropped. Count dropped frames separately. `hitch` flags intervals over 33.33 ms or the equivalent serial elapsed time.

Use presentation intervals for cadence. CPU and GPU work overlap, so adding stage percentiles gives misleading frame times. Save stderr for device and attachment details. Record the display mode, OS, driver, power and thermal state alongside the CSV as described in the [validation plan](../../design/validation.md). These single-craft samples cover a subset of that plan.
