# Vale sky checks

From the project root on a Mac with Metal, run

```sh
mkdir -p target
clang -O3 -Wall -Wextra -fobjc-arc -framework Foundation -framework Metal benchmarks/sky/check.m -o target/check-sky
target/check-sky
```

The probe dispatches the production optical table and tests 196 rays. The mask covers 10 m to 300 km, seven elevations relative to the geometric horizon and four solar elevations. The reference integrates each view segment and its sunlight in double precision with 512 midpoint samples each. The check repeats at 256 to estimate convergence. It compares linear single scattering before exposure, sky filtering, stars or clouds. The luminance floor is 0.0001 per unit solar irradiance. Limits are 0.25 stops at p95, 0.02 stops for reference refinement and 0.02 maximum absolute RGB transmittance error.

A white 3D texture forces a solid cloud layer for the same rays. Check that rays ending below the layer and those missing it from space see no cloud. Rays through the full layer should transmit under 2%. This tests shell clipping and extinction independently of the noise pattern.

Three additional rays at 1 km check horizon filtering. Below the horizon the ground hides the far cloud layer. The tangent ray should transmit about half the light, and the ray above the horizon should transmit under 2%.

The ascent regression uses the baked 96³ volume. It follows 288 grazing directions through eight 10 m climbs starting at 12.6 km. A second integrator samples the same density with 50 m steps from the eye. RMS errors must be below 0.02 for transmission and 0.01 for its change between adjacent frames. The comparison separates real changes in cloud coverage from sampling artifacts.

## Visual checks

```sh
cargo build --release --locked
target/release/klone --capture target/below.png flight 22
target/release/klone --capture target/inside.png flight 29
target/release/klone --capture target/above.png flight 45
target/release/klone --capture target/limb.png flight 300
target/release/klone --capture target/dusk.png flight 370
target/release/klone --capture target/globe.png map 540
```

Follow cloud bases through the ascent, check the blue limb against the stars and inspect the terminator. The 3.1–5.8 km cloud shell rotates with Vale. A 96³ periodic two-channel texture stores broad features and cellular detail with mipmaps. The march clips each step to its own shell interval, uses deterministic midpoints and filters the noise by distance from the eye. Spacing grows from 125 to 350 m with the width of a sky texel. The march stops below 1% transmission. Three sunward probes estimate self-shadow. Foreground haze is evaluated at the opacity-weighted mean cloud distance. Ground shadows use the reference sphere. Thin clouds at grazing angles are the hardest case for the bounded step count.

The sky pass reruns without history or camera-cut dependencies. At 3456 × 2234 its two outputs are 1152 × 745, about 7.4 MiB together. The static 256 × 128 optical table and noise volume with mipmaps take about 2 MiB total. The main scene stays at drawable resolution.

## Reading

The [project atmosphere notes](../../research/reports/P6.md#p6b--atmosphere-view-scale-and-temporal-quality) compare table layouts. Sebastian Lague’s [Atmosphere](https://www.youtube.com/watch?v=DxfEbulyFcY) and [Clouds](https://www.youtube.com/watch?v=4QOcCGI6xOU) point to [O’Neil on optical depth and single scattering](https://developer.nvidia.com/gpugems/gpugems2/part-ii-shading-lighting-and-shadows/chapter-16-accurate-atmospheric-scattering) and [Schneider and Vos on spherical cloud layers, density and lighting](https://www.guerrilla-games.com/read/the-real-time-volumetric-cloudscapes-of-horizon-zero-dawn).

## Full-panel timing procedure

Use identical game code and replay the same capture with the old and new renderer. In a disposable release build set the screenshot size in `src/main.rs` to 3456 × 2234. In `Renderer.capture` reuse the offscreen render pass for 35 calls to `render:drawable:` before the PNG readback. The capture input has zero elapsed time. Record `1000 * (cmd.GPUEndTime - cmd.GPUStartTime)` after each offscreen completion in `native/host.m`, skip the first five frames and compare the remaining 30. Alternate renderer order between scenes. These times cover the whole submitted GPU frame, including MSAA and UI. They exclude simulation, startup bakes, presentation and PNG encoding. Other GPU workloads can affect both samples.

To time the sky compute pass alone, commit the command buffer immediately after `encodeSky`, wait for completion and record its GPU timestamps. Use a fresh buffer for the remaining passes. This diagnostic adds a synchronization point and excludes the full-resolution composite.
