# T01 coast references

Run from the project root. Cargo reads the frozen [Cartesian states](t01.csv). Rebuilding them only needs Python 3 and its standard library.

```sh
python3 benchmarks/orbit/reference.py | cmp - benchmarks/orbit/t01.csv
cargo test --locked --lib t01_ -- --nocapture
```

## Scene v1

[The generator](reference.py) starts each orbit at periapsis with position `(rp, 0, 0)` and velocity `(0, vp, 0)`. The CSV gives μ in m³/s², signed elapsed seconds and the in-plane position and velocity in m and m/s. The unit circle and Barker control both use μ = 1. Choosing `rp = 2` and `vp = 1` makes the parabola exact in binary64.

The five other cases start at 7,000,000 m with μ = 3.986004418 × 10¹⁴. Nominal eccentricities 0.4, 0.99, 1 ± 2⁻²⁰ and 1.5 set the launch speed. After rounding that speed to binary64, the generator derives the orbit and period from the actual bits. The same rule applies to elapsed time. A rounded query after 10,000 periods can differ from its intended phase by several microseconds.

The `_stress` rows sample both signs of 10,000 revolutions plus 0.375 s on the circle or 120 s on the two ordinary ellipses. For the near-parabolic pair they sample ±10⁹ s. The [T01 error limits](../../design/validation.md#t01--time-coasts-and-patch-transitions) apply throughout.

## Reference v1

The circle uses a direct angle. For all other nonzero times the generator brackets and bisects the elliptic or hyperbolic Kepler equation or Barker's equation. It differentiates the resulting coordinates analytically for velocity. Reversing time about periapsis negates `y` and `vx`.

Each solve runs at 96 and 128 decimal digits. Both brackets must straddle zero in the time residual, the finer one must lie inside the coarser one, and both Cartesian answers must round identically to binary64. The higher precision pass also checks specific energy and angular momentum before rounding.
