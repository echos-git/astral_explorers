# Live work tracker

[Work plan](WORK_PLAN.md) · [Validation criteria](design/validation.md) · [Playable build](README.md)

One row per work-plan ID. **Active** means someone is implementing a defined slice. **Partial** means a useful subset exists and the stated gap remains. **Open** means no verified implementation of the deliverable yet. **Verified** requires the entire exit check and linked evidence. The MVP can be playable while expanded checks remain open.

## Current queue

1. **11, 12, 20, 21** · Refine curved intercepts and bound the work under warp. Flight now resolves mutual contact between the pilot, wreck and released bodies.
2. **13, 14, 20, 21** · Continue through full intracraft physics, including elastic response, permanent set, welds, loaded cuts and transient response.
3. **22, 42** · Improve aerodynamic loads and heating, including Mach effects, stall, shielding, reentry and detached hardware.
4. Continue the remaining [work plan](WORK_PLAN.md) in dependency order. Keep **23** running and benchmark hot loops throughout. Favor contiguous batches that can use SIMD. Online play and Vulkan remain outside the initial mission.

**Deferred · 14, 22** · Part and mount overload follows from local inertial loads and material strength. Check whether equipment inside a surviving part needs independent acceleration limits. Only add them for failure modes the structural model misses, with much higher tolerances than crew.

## Status and next exit check

| ID | State | Present evidence and next gap |
|---|---|---|
| 00 | Partial | Cargo, headless `--mission`, tests and Metal app. Pin toolchain and record run manifest. |
| 01 | Partial | SI and body transforms in [flight](src/flight.rs), ordered commands and an independent 60 Hz clock. Integer epoch, typed frames, generations and T01a remain. |
| 02 | Partial | Craft save/load and undo. Reusable in-memory flight snapshots survive fracture. Add serialized flight checkpoints, transaction and replay checks T09. |
| 03 | Open | Checkpoint supervisor and exact restart T09. |
| 04 | Partial | AppKit and Metal host with shared frame data and event positions for left presses. A [dedicated flight thread](src/physics_worker.rs) publishes coherent snapshots by atomic exchange. Validate compute, replay and presentation T08. |
| 10 | Partial | Epoch coasts and moving primaries in [flight](src/flight.rs). Lunar projection uses an inert coast fixture. Independent accuracy and cutoff fixtures T01 remain. |
| 11 | Partial | [Simultaneous moving convex casts](src/encounter.rs) for spheres, boxes and tapered cylinders, with inertial spin and explicit unresolved results. [Live contact](src/intercraft.rs) during flight and warp. Full curved tracks and articulations T02 remain. |
| 12 | Partial | Synchronized swept bounds, nearby shape refinement, stop on impact under warp. Add curved windows, revision invalidation and budgeted warp frontier T02. |
| 13 | Partial | [Build-time TOML part definitions](content/parts.toml), [explicit stage actions](src/craft/staging.rs) and [per-part propellant routing](src/craft/routing.rs) with separate radial releases. Complete general weld and resource graphs T03–04. |
| 14 | Partial | [Local attachment reactions and overstress damage](src/structure.rs) for single-path stacks and radial mounts, including local detachment. Full frame, permanent deformation and transient oracle T03 remain. |
| 15 | Partial | Rotating [terrain](src/terrain.rs) drives clearance, contact, warp limits and the impact forecast. The sweep approximates slopes across each hull. Full ridge and revision checks T07 remain. |
| 20 | Partial | [Profile and foot contact](src/contact.rs) on local slopes, friction and [event timing](src/ground.rs). Grazing refinement, localized impact wear, collapsed legs and crushed nozzles. Mutual convex sweeps, face contacts and grounded stacks. Certified sweeps, persistent manifolds and mechanisms T05 remain. |
| 21 | Partial | A finite contact pulse loads the touched members. Unspent loads and damage follow retained hardware through staging and fracture. [Detached assemblies](src/debris.rs) have independent trajectories, local fuel circuits, continuing thrust and ground contact. Full [inertia tensors](src/inertia.rs) preserve momentum across asymmetric cuts. Verify transient strain and energy transfer in the T04 fixture. |
| 22 | Partial | Part-specific drag, impact and heat limits, mixture-limited fuel flow, damage-dependent thrust, surface support and [heat stores](src/thermal.rs). Complete cutoff and heat checks T01, T06, T07. |
| 23 | Partial | Guided ascent through lunar touchdown via `cargo run --release -- --mission`. Add event replay, encounters and checkpoint restore. |
| 30 | Partial | [Flight camera](src/flight_camera.rs) with five modes and smooth staging, Metal geometry, per-instance impact wear and [adaptive map curves](src/map_curve.rs) through solar-system zoom. Shared [terrain LOD](src/landscape.rs) and depth with vehicles. [Frame and physics timings](src/frame_stats.rs) appear in flight and on the map. Interactive rendering is uncapped. [Frame profiling](benchmarks/frame/README.md) covers capture and both paced and uncapped presentation. Full T08 remains. |
| 31 | Partial | Paged catalogue, 3D assembly, symmetry, draggable staging, [perspective transform handles](src/editor/handles.rs), reusable assemblies, [part settings](src/editor/config.rs) and [balance markers](src/editor/balance.rs). Load overlay and weld preview remain. |
| 32 | Partial | [Flight events and maneuver timing](src/instruments/trajectory.rs), localized impact readouts, crew strain and recovery, flight menu with recovery and debug controls, attitude, SAS, [maneuver plans](src/planner.rs), [orbit shifts](src/node_menu.rs), and [physics and time warp](src/mission.rs) with altitude bands. Translation, engine roles and T06 remain. |
| 33 | Open | Coherent reload, save/restart and mission recording. |
| 40 | Open | Joints, wheels, suspension and shared control T05. |
| 41 | Partial | Rotating support, parked warp, wake on thrust, gear change and staging. Buoyancy, drag, support edits and shoreline T07 remain. |
| 42 | Partial | Face shielding, drag, fins, heating, conduction and radiation. Mach response, stall and reentry calibration T07 remain. |
| 43 | Open | Programmable controllers with budgets, leases and faults T06. |
| 44 | Open | Conditional energetic events and thermal interactions T06. |
| 50 | Open | Shared-clock multiplayer, docking and impaired-link T10. |
| 51 | Partial | [Rayleigh sky](native/atmosphere.metal) and [volumetric clouds](native/clouds.metal) share the flight and map view pass with [four cloud settings](src/clouds.rs). [Reference rays, ascent and horizon coverage](benchmarks/sky/README.md) pass. [Surface shading](native/terrain.metal) follows the streamed mesh. Eclipse checks and full T08 remain. |
| 52 | Open | Compare development library swaps with restart T09. |
| M6 | Open | Full-panel workload timings, physics budget and stress evidence. [Origin benchmark](benchmarks/origins/README.md) covers one operation only. |

## Verification log

- **32 · Warp altitude bands.** `RUSTC_WRAPPER= cargo test --locked` passed 133 checks. The new cases cover each Vale and Lune altitude boundary, descent through a boundary in one warp slice, and brief crossings with both endpoints above the threshold. The maneuver test arrives at the exact epoch at Vale’s 50× parking-orbit limit. `RUSTC_WRAPPER= cargo run --locked -- --mission` landed on Lune at 1.50 m/s. Translation, engine roles and full T06 remain.

- **30, 32 · Debug frame stats.** `RUSTC_WRAPPER= cargo test --locked --bin klone frame_stats` passed three tests. A 100-frame trace with 150 and 300 ms stalls gave p99 of 150 ms and 68.0 FPS. Two steps of 100 and 400 microseconds averaged 0.250 ms. In `cargo run --release`, launch, press Escape, click **Debug frame stats** or press F, close the menu and ignite. Metal showed 60.0 FPS and 0.079 ms per step during ascent. M then P kept the panel visible and cleared the step value. These are callback intervals and simulation timings. GPU and display pacing checks remain open for T08.

- **04 · Mouse presses.** In a release window, open the flight menu and click a button with the cursor moved away before the next draw. The old host could miss the button. Using the AppKit event position registered the same automated click on the intended row. Hover and subsequent drag frames still poll the cursor. Full T08 remains open.

- **32 · Physics and time warp.** `RUSTC_WRAPPER= cargo test --locked` passed 122 checks in a checkout with the warp changes. The warp cases cover both ladders, Option-period, 100,000× coasting, atmosphere entry, liquid and solid thrust, and exact maneuver arrival. `RUSTC_WRAPPER= cargo run --locked -- --mission` landed on Lune at 1.50 m/s. Metal captures with `--capture target/warp-pad.png pad`, `--capture target/warp-coast.png map 540 0 20 1 248 57` and `--capture target/warp-burn.png map 170 0 20 1 248 57` showed five physics rates, eight time rates and the thrust limit. Translation, engine roles and full T06 remain.

- **30, 51 · Terrain rendering.** `cargo test --release --bin klone landscape -- --include-ignored --nocapture` passed cache, culling and mixed-resolution seam checks including a three-face corner. Across ten views, mesh preparation averaged 0.002–0.40 ms over 120 moving frames per view. The slowest cold view took 11.42 ms. Lune used 29,160 vertices at 90 km and 486 at 12,000 km. After `cargo build --release`, run `target/release/klone --capture target/view.png pad`, then replace `pad` with `map 540 42 60 1.5`, `map 21200 42 65 0.5`, `flight 21420 --camera free 1` and `flight 22000`. Captures show rolling hills, coastlines, scattered lunar rims and touchdown. [Full-panel timing](benchmarks/sky/README.md#full-panel-timing-procedure) gave 5.99 / 6.23 / 4.11 / 1.35 ms median GPU time for pad / flight 300 / lunar descent / map 540, including sky and UI. Camera cuts, temporal stability and sustained frame pacing remain open for T08.

- **15, 20 · Terrain contact.** `cargo test --lib flight::ground` passed eight checks, including a 20 km/s lunar graze with both endpoints clear and a tilted strike within 1 mm of the forecast. `cargo run --release -- --mission` landed on Lune at 1.50 m/s with 48% fuel. The solver fits one local slope per hull. Short features under a long hull and arbitrary terrain revisions remain outside these checks.

- **15, 30 · Terrain field.** `cargo test --lib terrain` passed both checks for the [body-fixed sampler](src/terrain.rs). The launch apron is level, rotating samples match, and 4,096 directions per hemisphere find ocean, highlands, crater bowls and raised rims. Mesh LOD, terrain contact and T07 remain.

- **14, 21 · Pad bounce.** `cargo test pad_bounce` reproduces the 0.75 s liquid-engine hop. Around 9 m/s the Atlas mount fails. The tank contacts the pad, the upper stage stays fueled, and staging and relaunch work. Manual probes at 30, 60, 120 and 240 Hz all settled. The first failing attachment limits the load interval. Separation occurs at the end of the physics step. T04 fragment accounting remains open.

- **32 · Flight menu.** Recovery is explicit. Esc, R and B open the menu without replacing the flight. Pause and incident reports never reset a vehicle. Checked the menu controls and reset path with simulated input.

- **10, 30 · Lunar apsis projection.** `cargo test tilted_lunar_apsides` passes. A capsule without motors keeps the test on a single conic even when the demonstration vehicle carries solid boosters. The test still checks opposite apsides and alignment in both map frames at all four tilts.

- **32 · Touchdown controls.** `cargo test` passed 78 checks and `cargo run -- --mission` landed at 1.50 m/s. Metal captures of the Vale drop fixture at 4, 9 and 14 m/s showed the thrust penalty, failed engine and collapsed legs respectively. The landing readout keeps usable controls available. It lists up to three damaged parts in pilot view. Full actuator diagnostics remain open.

- **30 · Visible impact damage.** `cargo test --bin klone -- spatial::tests vehicle::tests` passes all five checks. A crushed booster loses 0.4 m while its twin stays intact. Repeated display of the same damage reuses the mesh. Failed nozzles emit no plume. Wear is shaded per part and broken legs leave their mounting ring.

- **Baseline · 73b1aba** — The original single-craft build landed on Lune at 1.50 m/s. This establishes the playable route, without qualifying the expanded work-plan checks.

- **13, 31 · Stage editing and separation.** `cargo test` exercises independent booster pairs, blank stages, launch cuts, dragging, undo and save. All 35 tests passed. `cargo run -- --mission` landed at 1.50 m/s. Automatic staging remains the default. General resource graphs and weld loads remain open.

- **14 · Attachment loads.** `cargo test structure::tests` checks inertial relief, spin, off-axis bending, fuel change, symmetry and stage retention. Uniform acceleration gives zero internal load. A 16 N localized force on the 1 kg member of a 1 + 3 kg pair transfers 12 N. `cargo run -- --mission` still lands at 1.50 m/s. The JOINT gauge shows yield utilization separately from vehicle acceleration. Strengths are gameplay values.

- **31 · Placement and poses.** `cargo test` covers keyboard and pointer input, undo, save, transformed tank hits and attachment alignment. Rotated sockets follow their parents. Fine adjustments allow clipping. T03 load visualization remains open.

- **15, 20, 22 · Ground.** `cargo test flight::ground` checks a tilted 20 km/s strike against its projected footprint within 1 mm and a bare tank settling on rotating Vale. `cargo test flight::contact` checks local spin, slip, support and release. `cargo test guided_landing` still reaches Lune. The launch pad holds the craft until thrust can lift it. Fin deflection does not change contact shapes.

- **32 · Instrument styling.** Checked Metal captures with `--capture target/pad.png pad`, `--capture target/ascent.png flight 42` and `--capture target/coast.png flight 1500`. Labels and indicators remain visible at both throttle limits. Control behavior and flight content are unchanged by this pass. T06 remains open.

- **21 · Load transfer.** `cargo test bare_tank_supports` observes the payload joint reaction during settling without spurious damage. In `cargo run -- --mission` touchdown stays at 1.50 m/s and peak acceleration rises from 4.69 to 4.93 g when the gauge includes contact. The 25 ms filter approximates short impacts. A simultaneous loaded cut and full transient solve remain open.

- **22, 42 · Heat.** `cargo test thermal::tests` checks heat balance, conduction after staging, separate radial copies, cooling and persistent damage. The guided mission still lands. The model deposits 8% of local drag work and uses gameplay material limits and an effective 288 K background. Reentry accuracy is unverified.

- **31 · Detached hardware.** `cargo test floating` passed nine tests including picking after orbit, reattachment, parked stage edits, persistence, rejection of invalid records and exclusion from launch. A Metal frame confirmed the grey material. Side groups display one representative while parked.

- **31, 32 · Shared instrument finish.** Built with `cargo build` and checked a Metal bay frame with two radial pairs and a parked adaptor. The selected tool, symmetry and snap state use the same amber keys as flight. The staging list keeps action icons and copy counts visible. No new flight controls.

- **15, 20, 41 · Surface rest and relaunch.** `cargo test guided_landing` now advances a landed craft through a quarter lunar rotation with less than 1 µm of position error. A 1% throttle command preserves contact while consuming fuel. Full throttle lifts the same vehicle. Releasing a leg or stage wakes contact resolution. The spherical surface has no editable support tiles.

- **31 · Assembly copies.** `cargo test copy` and `cargo test floating` check source independence, undo, mounted children, persistence and physical part limits. The copied branch stays out of flight mass until attached. Cross-design libraries remain outside this slice.

- **20 · Grazing impacts.** `cargo test high_speed_graze` previously missed a 20 km/s pass whose endpoints both cleared the surface by over 0.2 mm. The impact now stops on approach. Raising the path by 50 µm preserves the original coast even when sampled at closest approach. Refinement uses an estimated curvature and at most 64 subdivisions. Extremely shallow grazes can still escape detection.

- **31 · Balance markers.** `cargo test balance` passed with a 1 m offset and a 90° engine rotation. Wet mass includes fuel, parked copies have no effect and a blank first event draws no thrust vector. The markers describe the pad and first activation. Dynamic load overlays and weld previews remain open.

- **21 · Staging during a contact pulse.** `cargo test cutting_a_loaded_rail` passes. A retained booster moves into a released assembly’s slot and transfers 60 N·s and 4 N·m·s over the next half-life. The discarded rail’s 300 N·s contributes zero. This supersedes the earlier reset of all residual loads. Dropped hardware still leaves the simulation.

- **30, 32 · Impact indication.** `cargo test --lib forecast_records` passes. A 100 m drop registers contact with the craft center still more than a metre above Vale. Reusing the forecast for a circular orbit clears the event. The map now uses the solver's contact result. Future attitude changes and powered flight remain outside this prediction.

- **30 · Flight camera.** `cargo test --bin klone flight_camera` passed three tests covering reference frames, surface clearance, unchanged coast, tip continuity and smooth stage refitting. Metal captures at `--capture target/camera-wide.png flight 540 --camera auto 0.000007`, `flight 42 --camera chase 1` and `flight 115 --camera locked 1` show the whole planet, level horizon and aft view. Zoom reaches 30 Mm. T08 timings and reference rays remain open.

- **32 · Maneuver orbit controls.** `cargo test --bin klone node_menu` passed three tests. Right-click selects a hub and cancels warp without starting a camera drag. A round trip of one incoming period preserves all burn components. Tests cover deletion, blocked shifts, intervening burns and lunar encounter. Metal capture `--capture target/node-menu-both.png map 540 0 20 1 780 547 --right-click --node 2895 72 25 4` shows both choices. Orbit shifts require a reachable uninterrupted vacuum arc. T06 remains open.

- **20, 21, 22 · Local impact damage.** `cargo test --lib flight::ground` passes. The same 3,850 kg lander on Vale landed on the bare engine at 1, 4 and 9 m/s with 0%, 20% and 100% damage. The first two relaunched. At 14 m/s the legs collapsed and the engine took a second hit. Both 20 km/s fixtures still detect destruction. Energy budgets are gameplay values. Fragment release and progressive joint separation remain open.

- **30 · Map readability and scale.** `cargo test --bin klone chart::` passed eight tests. Fading, occlusion, resolved escapes and zoom from path, primary and system framing are covered. Metal captures with `--capture target/mapFinal.png map 540`, `map 1500` and `map 1500 27 35 0.0000001` show the parking orbit, entry and impact marks and a 2 Tm scale bar. The 20 Tm camera range adds no new bodies. T08 remains open.

- **32 · Flight events and burns.** `cargo test --bin klone trajectory::` passed both tests. The flight deck refreshes the map's forecast without visiting the map, rolls a node countdown into elapsed time, and matches the map's lunar impact time. Rendering does not change mass, time, state vectors or coast epoch. Metal captures with `--capture target/trajectory-orbit.png flight 540 --node 980 72 25 4`, `flight 115` and `flight 1500` show a burn estimate, a negative periapsis with no passage, and separate entry and impact times. Estimated burn length assumes steady full thrust and does not track execution or model staging.

- **13, 31 · Propellant settings.** `cargo test --lib craft::config` passes both cases. Side boosters start solid, decouplers start closed and customized parts retain settings through parking, saving and reattachment. Routing and editor controls remain in progress.

- **13, 22, 31 · Shared fuel routing.** `cargo test --lib craft::routing` covers same-row ignition and release, independent radial feeds, mixture starvation, priorities, throttling and exact solid cutoff. `cargo run -- --mission` landed on Lune at 1.50 m/s with 47.9% fuel. Manual staging can depart from the full-power estimate. General plumbing and full T03, T04 and T06 checks remain.

- **31 · VAB part settings.** `cargo test editor::config` passed five cases including right-click versus orbit, live adjustment, undo, symmetry, parking and decoupler settings. Inspected Metal captures of the solid, liquid, tank and stack panels. Load overlay and weld preview remain open.

- **22 · Motor exhaust.** `cargo test throttle_uses_uniforms` passes. Metal flight captures at 42 s and 121 s show three lit engines followed by core thrust alone. Cutting the throttle at 42 s leaves only the two solid plumes. Wider T06 checks remain open.

- **30, 32 · Camera controls.** `cargo test --bin klone flight_camera` passed four cases. A paused flight accepts a mode click and edge zoom, releases the drag on map entry and retains the bearing on return. V cycles modes, C restores Auto and B returns to assembly. `make app` succeeded and `target/release/klone --mission` landed at 1.50 m/s. Full T06 and T08 checks remain open.

- **22, 32 · Burn timing.** `cargo test maneuver_timing_matches_flight` checks a two-second burn that runs out of solid fuel partway through. The predicted time, mass and Δv match flight. The node timer assumes full throttle without staging. Coupled guidance and the wider T06 checks remain open.

- **13, 22, 31 · Part catalogue.** `cargo test` passed 105 tests including data-only tank and rail placement, saved codes, staging, crossfeed and catalogue pages. The [README](README.md#add-a-part) tank also passed in a separate build. Against 99b82cb with the same [benchmark](examples/parts_perf.rs), `cargo run --release --example parts_perf` measured median Kestrel scans of 4.08 → 5.26 ns, craft checks of 2.26 → 2.28 µs and flight setup of 7.88 → 5.94 µs. Handles stayed at one byte and instances at 104 bytes. `cargo run --release -- --mission` printed an identical trace with a 1.50 m/s landing. New profiles still need code. Wider T03–04 and T06–07 checks remain open.

- **22, 32 · Crew acceleration.** The two-mass spin check verifies capsule acceleration away from the mass center. `cargo test crew_tolerates` compares a 25 ms jolt at 40 g with five seconds at 10 g and checks recovery. A test flight with an Aster pod, T-22, adaptor and Atlas in vacuum reached blackout by 9 s. Manual pilot and SAS toggles stayed locked. X cut thrust and Z restored full power after a 7.2 s coast. The signed build completed the guided Lune landing at 1.50 m/s. One crew meter covers all capsules. Equipment-specific limits remain conditional on the structural model.

- **30 · Adaptive map paths.** `cargo test zoomed_orbit` measured under 0.08 logical pixels of midpoint error at 48× at three tilts. Picking ahead of and behind the ship returned the correct revolution within 0.01 s after 20 s of cached motion. `cargo test planned_transfer_and_lunar_capture` reproduced vacuum endpoints within 1 mm across burns and primary changes. Metal captures with `--capture target/curve-after.png map 540 0 0 48` and `map 540 88 55 48 --node 546 72 25 4` show smooth coast and maneuver arcs. History and lunar outlines remain to check.

- **30 · Trail and orbital outlines.** `cargo test --bin klone map_camera::curve` covers an inclined orbit, uninterrupted dash gaps, a parabolic history and culling behind the camera. Metal captures with `--capture target/curve-lunar.png map 1500 21 60 1.9` and `map 1500 0 20 22` show the transfer at system and close range. The full suite passed 109 tests and the signed build landed at 1.50 m/s. Recorded paths without a shared coast epoch use cubic interpolation. Full T08 timing and reference checks remain open.

- **13 · TOML part definitions.** `cargo test --offline --locked` passed 109 tests. The README example built from TOML alone, and rebuilding rejected a duplicate code, unknown fields, non-finite fuel and invalid tank dimensions. All 12 generated stock and test definitions match the previous records. Against 6c7588f, `cargo run --release --example parts_perf` yielded median ten-part scans of 5.13 → 5.12 ns and flight setup of 6.38 → 6.37 µs over six alternating runs. `cargo run --release -- --mission` produced the same 1.50 m/s landing trace. The parser is a build dependency. General weld and resource graphs T03–04 remain open.

- **51 · Rayleigh sky.** After `cargo build --release`, use `target/release/klone --capture target/limb.png flight 300` and repeat with `flight 45`, `flight 370` and `map 540`. Metal captures showed blue daylight, a continuous limb after filtering grazing rays, and a warm twilight edge. The 256 × 128 optical table is baked once. The sky updates at up to half width and height, capped at 1,152 texels on the long side. Full T08, eclipses and multiple scattering remain open.

- **20, 21 · Released components.** `cargo test pad_bounce` follows an 800 kg Atlas through mount failure, ground impact, 1,024 seconds on rotating Vale and another stage cut. `cargo test radial_release_preserves` checks the mass, spin and velocities of two fueled rail assemblies. `cargo test nested_cuts` separates simultaneous pad and fracture cuts. The release mission reached Lune at 1.50 m/s. Detached bodies retain impact wear. Further fracture, thermal evolution and mutual contacts remain open.

- **21, 30 · Detached hardware in the flight view.** `cargo test released_stage_moves` checks mesh reuse and continuity at the cut. An early Metal fixture dropped unpowered boosters onto the pad. Use empty boosters to repeat it now that lit motors continue burning. In orbit, stage at 540 s and burn for 1.1 s to see the assemblies diverge. Debris has no map markers or separate camera target yet.

- **51 · Cloud transport.** The [Metal check](benchmarks/sky/README.md) passed 196 rays with 0.0065 stops p95 clear-sky error and 0.0015 maximum transmittance error. The solid-shell fixture blocked rays through the layer and left misses clear. Flight captures at 22, 29 and 45 s showed cloud bases, an in-layer horizon and tops. On the M3 Max at 3456 × 2234 with 4× MSAA, paired offscreen median GPU times for pad / flight 29 / 45 / 300 were 18.88 / 21.94 / 20.56 / 24.44 ms before and 17.76 / 17.57 / 17.22 / 20.52 ms after. These isolated renderer checks used the original spherical terrain. Timing varied with other GPU loads and did not meet the full-frame target. Check grazing-angle shimmer, exposure and eclipses in T08.

- **21, 22 · Powered separation.** `cargo test --lib routing::tests` checks independent motor cutoffs, an interrupted crossfeed, unlit boosters and a dropped stage that burns down to liftoff mass. The mixed-stage check sees a 144 kN liquid engine outlast two 130 kN solids. A throttle change on the upper stage leaves all three outputs alone. Released assemblies coast from actual cutoff. The controller on the active vehicle still owns future staging commands.

- **21, 30 · Released engine plumes.** `cargo test released_stage_moves` checks thrust settings on the released mesh and reuse while the parent cuts throttle. A Metal capture with a solid and a liquid side booster on separate rails showed both still firing at T+4.05 s. Launch at full power, set 40% at T+3 s, release the rails and cut the core. The liquid booster produced 52 kN and the solid 130 kN. The active craft showed 0%.

- **51 · Horizon coverage.** The [Metal probe and timing procedure](benchmarks/sky/README.md) measured cloud transmission of 1.000 / 0.505 / 0.005 below, at and above the horizon. The 196 clear-air rays still passed. On the M3 Max at 3456 × 2234, medians over 30 frames for the sky pass alone were 1.32 ms on the pad, 1.54 / 1.19 / 0.75 ms at 22 / 29 / 45 s, 1.81 ms at 300 s and 0.68 ms on the map at 540 s. This excludes composition and uses the spherical terrain build. Moving-camera shimmer and full-frame T08 remain open.

- **31 · Shared grip projection.** `cargo test --bin klone` checks the map controls and bay camera projection after extracting the [perspective grip renderer](src/handle.rs). VAB geometry and drag alignment are in progress.

- **14, 20, 21 · Asymmetric rotation.** `cargo test spinning_one_sided_cut` releases a single offset rail and booster during three-axis spin. Check spin, summed linear momentum within 10⁻⁷ kg·m/s, angular momentum about the old center within 10⁻⁶ kg·m²/s and kinetic energy within 10⁻⁷ J. This is the unloaded cut. Strain energy at a loaded cut remains open.

- **31 · Perspective transform handles.** `cargo test --bin klone editor::` passed 24 tests. A tilted quarter turn commits 90° once and undoes cleanly. Both ends of each axis track signed metre offsets on symmetric boosters at 0.4×, 1× and 3×. Checked Metal views of both tools on the upper tank, core and side booster at two camera angles. Load overlay and weld preview remain open.

- **30 · Native frame timings.** Run the [serial and presented profiles](benchmarks/frame/README.md) with `flight 28`. On the M3 Max at 3456 × 2234 with 4× MSAA the original render path at 34edd92 averaged 60.0 fps over 300 presentations but alternated 37 short (8.33 ms) and 37 long (25 ms) intervals among 226 regular frames. GPU p95 was 9.68 ms. Test presentation pacing separately from GPU throughput. Large workloads and sustained validation remain open.

- **02, 04 · Reusable flight states.** `cargo test pad_bounce` holds an earlier view through fracture, refreshes the same buffer and advances both copies to the same parked positions. `cargo run --release --example physics_perf` measured about 0.19 µs per Kestrel ascent refresh and 5.0 µs for 64 parts with 33 baked rows on this machine. Copying every baked array cost 0.38 µs and 21 µs respectively. These are local CPU timings before inter-thread publication.

- **51 · Cloud stability.** The [Metal reference test](benchmarks/sky/README.md) passed 2,304 ascent rays against uniform 50 m samples. RMS transmission error fell from 0.09888 to 0.00739 and RMS error in the change between frames fell from 0.05005 to 0.00558 (previous shader at midpoint jitter). The 196 air rays still passed at 0.0065 stops p95. Native `flight 22`, `flight 29` and `flight 45` captures show continuous edges through the climb. Profile the cost of the longer grazing march and check lower settings separately.

- **30, 51 · Cloud quality.** `cargo test clouds::tests` passed setting changes in flight and on the map, retry and assembly. The [GPU tests and preset comparison](benchmarks/sky/README.md) passed 2,304 moving rays per mode. Balanced had 0.01303 RMS transmission error and 0.00907 RMS change error. The full GPU frame took 0.92 / 1.29 / 1.88 / 2.40 ms at the median in Off / Fast / Balanced / High over the same 150-frame native offscreen climb. This is a short 1× Kestrel sample. Check the presented cadence separately.

- **30 · Star field.** Skip zero-intensity cells before calculating star centers and falloff. Compare `map 1500` and `flight 300` in the [native profile](benchmarks/frame/README.md) against b911644. Two 150-frame frozen map runs in alternating order with the high-quality cloud shader gave GPU medians of 1.10 ms before and 0.82 ms after. The orbit medians moved from 2.16–2.19 to 2.00–2.02 ms. Small rounding differences remained in the captures. These are isolated GPU measurements, not presented cadence.

- **01, 04, 30 · Independent live physics.** `cargo test --release --bin klone physics_worker -- --nocapture` matched the synchronous position, velocity, mass and throttle through held input and pause. A reader held an old state during multiple ticks. 200,000 Kestrel publications with a concurrent reader averaged 0.30 µs each locally, without mixed or replayed frames. This measures publication including the atomic exchange, excluding thread wakeup and display latency. The guided mission landed at 1.50 m/s with 48.0% fuel. Full input replay and GPU timing under fleet load remain open.

- **30, 51 · Frame pacing.** Run the [native frame checks](benchmarks/frame/README.md). A 300-frame High trial in orbit on the 120 Hz panel averaged 60.0 fps with p99 presentation interval 16.67 ms and median presentation latency 36.54 ms. The final Balanced offscreen launch had p99 end-to-end 5.73 ms and one frame over budget in 10,000. Six more 600-frame samples covered pad, ascent, orbit, twilight and map with zero over budget. Display sleep prevented the final Balanced presentation run. Verify live simulation, larger workloads and sustained T08 separately.

- **04, 30 · Uncapped interactive Metal.** `KLONE_PROFILE=360 KLONE_PRESENT=uncapped target/release/klone --capture target/ascent.png flight 45` drove the live worker and actual drawables at 3456 × 2234 with 4× MSAA. GPU completion rate was 119.97 frames/s with at most two commands in flight. Mission time advanced by 3.283 s over 3.287 s of wall time. The display was asleep, so onscreen presentation cadence remains unmeasured.

- **11 · Convex sweeps.** `cargo test --lib encounter` checks a 20 km/s encounter at 0.95 ms, a 2 mm target at 0.49945 ms, large offsets, shared velocity, a tangent, a crossing at different times, a rotating tip over a full turn, tapered walls and crossed cylinders. `cargo run --release --example encounter_perf` agreed with closed-form results in 120,000 casts with worst travel error below 4 µm. Direct parallel-cylinder sweeps cost about 43 ns here, down from 3,017 ns using the general support solver. The query assumes linear center motion over its interval. Full T02 includes curves and warp.

- **11, 12, 20, 21 · Mutual contact.** The piloted body, wreck and detached assemblies screen simultaneous spans, refine using per-part shapes, exchange friction and angular impulse, and carry local damage. The landing solver shares the terrain footprint for stacked loads. `cargo test --lib intercraft` checks the 20 km/s off-center warp stop, energy and both momenta, a 2 mm near miss and isolated debris impacts. The pad-bounce case now settles on the shed engine through 1,024 s of rotation before another release and lift-off. A sliding pair of rail-mounted boosters exposed 133,779 trial spans over 48 s. Recognizing slow normal motion reduced this to 1,818 trials in the same fixture. The full suite passed 141 checks, with one optional benchmark ignored. Guided landing reached 1.50 m/s and 48.0% fuel. Body-center paths are piecewise linear over close-approach queries. Long-span certification, independently launched vehicles, docking and self-contact remain.
