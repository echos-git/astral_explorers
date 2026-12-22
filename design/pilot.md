# Flight programs

[The Vernier example](../examples/vernier.pilot) moves right under jet power, then brakes. It asks for half a metre per second squared. Each tick reads the new wet mass so that the requested force drops as the tanks drain.

```
wait until 5
if elapsed >= 9
    stop
end
priority turn
let push = mass * 0.5
if elapsed < 7
    fx = push
else
    fx = -push
end
```

## Timing and storage

The whole file runs from the top on each active control tick. All sensors and memory reads see the same start-of-tick state. Commands start neutral. Later writes to the same channel replace earlier ones. A successful tick can publish one complete command and eight new numbers. An error publishes neither. No file access, network, graphics, system clock or random generator is available to the script.

| Statement | Effect |
|---|---|
| `# text` | Comment to end of line |
| `let gain = 0.4` | Name a calculated value for this tick. Define it once, outside branches, before use. |
| `m0 = m0 + 1` | Set memory for the next tick. Registers `m0` through `m7` start at zero. |
| `if condition`, optional `else`, `end` | One statement per line. Zero is false. |
| `wait until seconds` | While `elapsed` is below the given value, send neutral controls and sleep. On wake the file runs from the top. Use a fixed time in the range 0 to 10⁹ seconds from activation. |
| `stop` | Clear the program's demand and give control back to the pilot. |

Use decimal numbers, scientific notation, lowercase names, `pi`, parentheses and `+ - * /`. Comparisons `< <= == != >= >` return 1 or 0. Logical `!`, `&&` and `||` work on numbers. Both sides are evaluated. Put operations that might fail, such as reading an apoapsis on an escape trajectory, inside an `if` block. Functions include `abs(x)`, `sqrt(x)`, `min(a, b)`, `max(a, b)`, `clamp(x, low, high)`, `sin(x)`, `cos(x)` and `atan2(y, x)`.

## Commands

| Control | Values |
|---|---|
| `throttle = 0.75` | 0 to 1 for active main and shared engines |
| `pitch`, `yaw`, `roll` | −1 to 1 like W/S, D/A, E/Q. Steering overrides a pointing target. |
| `sas damp` | Also `off` (default), `upright`, `prograde`, `retrograde`. Prograde and retrograde use the selected flight reference. |
| `assist` | Allow reaction jets to help with steering and damping |
| `fx`, `fy`, `fz` | Additional force in N, in vehicle axes. +X points right, +Y through the nose, +Z follows the right-hand rule. |
| `tx`, `ty`, `tz` | Desired total propulsive moment in N·m about the current mass center, in the same axes |
| `priority turn` | Meet moment first (default). Use `priority move` for force first. |

Any force or moment assignment requests a full jet command. Omitted components are zero. Explicit commands take precedence over jet assistance. The motors still share physical valves, fuel limits and failure states. Keep individual force and moment requests within ±10¹². The allocator reports unmet demand for infeasible commands. Use `clamp` for bounded feedback.

## Sensors

All distances are in metres, times in seconds, masses in kilograms and angles in radians.

| Names | Meaning |
|---|---|
| `elapsed time lune` | Seconds since activation, flight clock, 1 when Lune is primary |
| `mass fuel power g` | Wet mass, fuel fraction, current throttle, load in standard gravities |
| `parts stages has_jets jet_flow` | Physical slots, remaining stages, reaction capability, last jet flow in kg/s |
| `altitude clearance tilt` | Center height over reference radius, clearance under the hull, nose angle from local up |
| `vertical horizontal speed` | Climb rate, horizontal ground speed, orbital speed |
| `vx vy vz` | Surface-relative velocity in vehicle axes |
| `wx wy wz` | Body angular rates in rad/s |
| `mach pressure drag` | Mach number, dynamic pressure in Pa, drag force in N |
| `bound apoapsis periapsis` | Closed orbit flag and apsis heights. Check `bound` before reading `apoapsis`. |

`sum(expression)` evaluates once per physical slot in the current stage. A nested sum has its own slot. Only inside sums, `slot` gives the zero-based index, `jet` and `jammed` are flags, `propellant` is the remaining mass, `thrust` is the current motor output in N, `temperature` is in kelvin and `damage` is the impact damage fraction. For example, `sum(jet)` counts fitted reaction motors and `sum(temperature > 900)` counts hot parts.

## Work limits

A source file can contain 8,192 bytes, 384 compiled instructions and 16 local names. Expression nesting and the value stack are limited to 24, nested sums to four. Per tick the interpreter permits 1,024 work units, 160 sensor reads, 96 slot visits and 16 output or register writes. Instructions cost one unit plus the cost of the sensor, slot or math function. Cached reads count. Loop bodies and each repeated slot count again. Arithmetic must stay finite. The interpreter reports the first failing line and exposes no partially updated command.
