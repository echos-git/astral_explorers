# T01 coast references

Run from the project root. Cargo reads the frozen [Cartesian states](t01.csv). Rebuilding them only needs Python 3 and its standard library.

```sh
python3 benchmarks/orbit/reference.py | cmp - benchmarks/orbit/t01.csv
python3 -B benchmarks/orbit/epochs.py | cmp - benchmarks/orbit/epochs.csv
cargo test --locked --lib t01_ -- --nocapture
```

## Scene v2

[The generator](reference.py) starts each orbit at periapsis with position `(rp, 0, 0)` and velocity `(0, vp, 0)`. The CSV gives μ in m³/s², signed elapsed seconds and the in-plane position and velocity in m and m/s. The unit circle and Barker control both use μ = 1. Choosing `rp = 2` and `vp = 1` makes the parabola exact in binary64.

The five other cases start at 7,000,000 m with μ = 3.986004418 × 10¹⁴. Nominal eccentricities 0.4, 0.99, 1 ± 2⁻²⁰ and 1.5 set the launch speed. After rounding that speed to binary64, the generator derives the orbit and period from the actual bits. The same rule applies to elapsed time. A rounded query after 10,000 periods can differ from its intended phase by several microseconds.

The `_stress` rows sample both signs of 10,000 revolutions plus 0.375 s on the circle or 120 s on the two ordinary ellipses. For the near-parabolic pair they sample ±10⁹ s. The [T01 error limits](../../design/validation.md#t01--time-coasts-and-patch-transitions) apply throughout.

Version 2 adds ±191,800 s for the near-parabolic ellipse and ±207,800 s for the near-parabolic escape. These cases test subtraction error at small arguments of the Stumpff functions.

## Reference v2

The circle uses a direct angle. For all other nonzero times the generator brackets and bisects the elliptic or hyperbolic Kepler equation or Barker's equation. It differentiates the resulting coordinates analytically for velocity. Reversing time about periapsis negates `y` and `vx`.

Each solve runs at 96 and 128 decimal digits. Both brackets must straddle zero in the time residual, the finer one must lie inside the coarser one, and both Cartesian answers must round identically to binary64. The higher precision pass also checks specific energy and angular momentum before rounding.

## Split epochs v1

[The two queries](epochs.csv) are exactly 1 µs apart at 10¹² s. Combining seconds and nanoseconds in one binary64 value would collapse them to the same time. The [generator](epochs.py) keeps the time exact while evaluating both trajectories at 96 and 128 decimal digits.

The orbiter starts 700,000 m along +Y with +X speed from binary64 division and square root using Vale's μ of 3.5316 × 10¹² m³/s². The slight eccentricity from rounding matters over this many revolutions. Lune follows a 12,000,000 m circle with the binary64 starting phase 5.2 radians measured from +Y towards +X. Its angular speed comes from the high-precision circular orbit equation. The two samples show 2.24614 mm of spacecraft travel and 0.54249 mm of Lune travel.

## Powered flight and moving origin

`cargo test --locked --lib cutoff_fixture -- --nocapture` runs two [cutoff checks](../../src/cutoff_fixture.rs).

- The live T-22 and Pico test starts a burn in orbit and follows both mixture exhaustion and an early throttle cut into the next coast. The comparison uses a separate gravity integrator with rocket equation impulses and a moving mass center.
- The [P3b scene](../../research/reports/P3.md#p3b--find-and-commit-only-the-first-real-event) uses a unit circular path under prescribed thrust. It supplies the force law and a linearly moving second primary to the same integrator, coast sampler and radial event search used by flight and the map. Terrain and warp floors are absent. After cutoff at 1 s the first frame change is at 1.4 s and air entry at 1.428409615548 s. Each time must agree within 1 µs, and transforming back to inertial coordinates must preserve position and velocity. A cutoff at 0.731 s misses the second primary.

## Free precession

Run `cargo test --locked --lib t02_precessing_tank`. A T-22 coasts at 100 km with no thrust or stabilization. Its symmetry axis starts along (0.8, 0, 0.6) and its angular momentum *L* points along +Z. For transverse inertia *A* and axial inertia *C*, the nose circles Z at *|L| / A* = 6 rad/s. The independent comparison constructs the tangent to that circle and measures the additional roll about the nose at *0.6 |L| (1/C − 1/A)*. Each case checks the two basis vectors, kinetic energy, unchanged angular momentum and the retained epoch of the coast.

| Simulated interval | Warp calls | Previous maximum axis error | Analytic maximum axis error |
|---|---:|---:|---:|
| One 60 Hz tick | 1 | 8.15 × 10⁻⁶ | 1.22 × 10⁻¹⁶ |
| 2 s | 1 | 1.50 × 10⁻³ | 2.90 × 10⁻¹⁵ |
| 2 s | 120 | 9.41 × 10⁻⁴ | 2.24 × 10⁻¹⁵ |
| 1,024 s | 1 | 0.871 | 3.18 × 10⁻¹² |

Axis error is the Euclidean distance between unit vectors. After 1,024 s the previous midpoint update had 0.416% relative kinetic energy drift. [Analytic free rotation](../../src/rotation.rs) reduced this to 8.88 × 10⁻¹⁶ on the same M3 Max. Eligibility requires exactly equal transverse moments, zero cross moments and zero external torque. Only a single symmetric part can use the longer [quiet coast](../../src/ground.rs) while tumbling. Multi-part assemblies still sample internal loads. Forced and asymmetric rotations retain the midpoint integrator.
