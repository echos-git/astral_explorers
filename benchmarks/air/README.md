# Air load checks

Run from the project root with the default Kestrel.

```sh
cargo test --locked --lib t07_ -- --nocapture
cargo run --release --locked --example wind_tunnel > target/wind.csv
cargo run --release --locked -- --mission
```

## Short fins

A mirrored pair has 1.6 m of exposed span and 1.6 m² of planform after omitting the body gap. This defines an aspect ratio of 1.6 **for this comparison**. Each panel has a 1.2 m root chord, 0.8 m tip chord and 0.4 m leading-edge sweep. A strip gets the air velocity at its own pressure center, including spin and hinge throw.

[NACA RM L52G18](https://ntrs.nasa.gov/api/citations/19930087204/downloads/19930087204.pdf#page=4), printed pp. 3–4 and Fig. 2, reports rectangular NACA 0012 wings at low speed. At a chord Reynolds number of 3 million the smooth wings of aspect ratios 1 and 2 gave lift slopes of 0.029 and 0.044 per degree at zero incidence, at Mach 0.11 and 0.08 respectively. The report includes support interference. The game has tapered panels next to a body, and does not simulate transition or Reynolds effects. This is an approximate scale for attached lift. It provides no validation for the rocket, drag, stall or transonic flight.

The interpolation target for the pair is 0.038 per degree. Project normal and profile forces onto the lift axis and difference at ±0.05°. At both reference Mach values the model gives 0.03806 per degree, down from 0.04950. The normalized angle is the sine of incidence divided by its value at stall. A polynomial in its square lowers the response near trim and preserves the value and zero derivative at the peak. As a separate visual check against the curves in Fig. 2, the model gives lift coefficients of 0.157 at 4° and 0.336 at 8°, within the approximate range spanned by the two wings. The model drops after its authored peak even in regimes where a short wing may continue gaining lift.

## Whole craft

Freeze the launch configuration and the remaining upper stage at full propellant and 10 km above Vale. Use still air, 288 K initial skin, no spin and no thrust. Sweep −20° through +20° every 2°, first clean, then full negative and positive pitch throw where available, then with gear down and fins neutral. Each row of the 756-sample CSV records the flow, wrench about the mass center, pitch derivative, stall bits and absorbed power. Reynolds number is per metre, using the game viscosity. All rows are marked as extrapolations.

| Mach | Re per metre × 10⁻⁶ | Axial drag (N) | Pitch derivative at 0° (N·m/rad) | Peak fin normal coefficient | Peak incidence |
|---:|---:|---:|---:|---:|---:|
| 0.3 | 1.167 | 1,300 | −11,571 | 0.628 | 16° |
| 0.8 | 3.112 | 10,295 | −84,563 | 0.596 | 14° |
| 1.0 | 3.890 | 19,416 | −139,341 | 0.539 | 12° |
| 1.2 | 4.668 | 27,975 | −194,437 | 0.522 | 12° |
| 2.0 | 7.780 | 65,851 | −458,174 | 0.511 | 14° |
| 5.0 | 19.450 | 375,466 | −1,974,751 | 0.377 | 16° |

The drag and derivative columns use the whole launch vehicle with neutral fins, roll zero and folded gear. The last two columns come from the separate `t07_mirrored_fins` sweep in a fin plane at density 1.225 kg/m³ and sound speed 340 m/s. Normal force uses only the fin set and the area of the loaded opposing pair. Its sampled peak can lie between the 2° samples. The complete wet stack restores through 8° in that plane and overturns at 20°. An isolated fin peak does not predict loss of whole-vehicle stability.

`t07_frozen_wind_sweep` adds 45° and 90° roll. Normalizing SI components by dynamic pressure, maximum mirror and per-site reconstruction residuals were below 6 × 10⁻¹⁵. At Mach 0.8 and zero incidence, drag fell to 4,983 N after staging and rose to 12,772 N on the upper stage with gear down. `t07_flexed_stack` compares every site including off-axis couples and absorbed power against a new geometry bake and a direct wake query after moving the fin mount, a booster and the nose.

## Limits

The body uses projected face and side loads. The axial seams, partial shoulder centroids and short lateral wakes approximate shielding. There is no arbitrary closed fairing, recirculation, wing interaction solver or compressible flow field. The pressure rise near Mach 1 and the Mach dependence of fin lift and stall are gameplay curves. Values above Mach 5 hold the final coefficients. The comparison establishes symmetry, force locations and the sign of the low-angle response for this configuration. Other centers of mass, fin layouts and control limits need their own checks.
