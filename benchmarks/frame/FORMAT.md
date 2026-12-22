# KFR v1

A [recording](../../src/render.rs) describes one complete draw at the point
where the client hands its geometry to the renderer. It has no pointers,
GPU objects, native integer widths or simulation dependencies. Use the same
scene shader revision, procedural textures, fonts and font atlas layout for
image comparisons. The record contains glyph corners and atlas coordinates,
so replay does not need text shaping, UI layout or input devices.

Decode a file without a window or Metal on the checking machine.

```sh
cargo run --frozen --release --no-default-features --example frame_info -- target/scene.kfr
```

All scalars are little endian. Every floating-point value is IEEE binary32
and must be finite. There is no padding. The first four bytes are ASCII
`KFR` and a binary version byte (1). The last four bytes hold IEEE CRC-32
of all preceding bytes. The fixed header begins at offset 4.

| File offset | Field | Representation |
|---|---|---|
| 4 | Color and depth output size in pixels | width, height as two u32 |
| 12 | UI viewport in points | width, height as two floats |
| 20 | Retained mesh revision local to this draw | u64 |
| 28 | Main mesh prefix to draw | u32 index count |
| 32 | Main pose block prefix | u32 record count |
| 36 | Scene uniforms in [shader order](../../native/pipeline.metal) | 92 floats |

Nine counted batches follow at offset 404. Each starts with its own u32
element count, even when empty. Entries have the following field order.
Colors are packed u32, red in bits 24–31 and alpha in bits 0–7.

| Batch | Stride | Fields |
|---|---:|---|
| Shapes | 12 | x, y, color |
| Glyphs | 20 | x, y, u, v, color |
| Hull vertices | 32 | local position (3), normal (3), color, u32 part and movement flags |
| Indices | 4 | u32 vertex index |
| Subdraws | 64 | u32 first index and count, origin (3), axis columns (9), u32 first pose and count |
| Member poses | 32 | quaternion xyzw, translation (3), member count and effects tag |
| Terrain | 32 | view position (3), normal (3), material, signed i16 biome and u16 cover |
| Trees | 32 | view position (3), up (3), height, u32 style |
| Tree sprites | 32 | same layout as trees |

Positions are metres, except screen coordinates in points with top-left
origin, +X right and +Y down. The scene's first two floats give its own
layout extent before UI scaling. Local axes are right-handed. Projection
uses camera-relative offsets, +Z forward and reversed depth with a clear
value of zero. Hull draws use indexed triangle lists. Each 9 × 9 terrain
grid uses the same 384 indices. Shapes use triples and glyph quads use six
vertices. The low seven integer bits of the first member tag count the
members. Moving landing gear also needs the stroke record after them.

The reader limits files to 128 MiB and checks sizes before reserving each
batch. It verifies indices, draw and pose spans, extra shader reads for fins
and gear, and expanded instance work before submission. The same checks run
on encoding. An incompatible version or a nonempty trailing payload fails.
