//! T08. The Mac helper transports the production host bytes to the GPU.
//! Keep the expected math and pixel coverage independent of its code.
use super::{SHADER, Vertex};
use crate::vehicle;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

const COUNT: usize = 65_537;
const SIDE: usize = 64;
const STRIDE: usize = 16 * 4;

#[repr(C)]
struct Instance {
    hull: vehicle::Vertex,
    // Contiguous columns, with different row and column increments.
    basis: [[f32; 4]; 4],
    tags: [u32; 4],
}

fn instance(i: u32) -> Instance {
    let a = i as f32;
    Instance {
        hull: vehicle::Vertex {
            pos: [a, a + 1., a * 2.],
            normal: [a + 10., a * 3., a + 15.],
            color: 0xd234_0000 ^ i,
            part: 0x10ab_0000 + i,
        },
        basis: std::array::from_fn(|column| {
            std::array::from_fn(|row| a + (column * 21 + row * 5) as f32)
        }),
        tags: [
            !i,
            i.rotate_left(17),
            i.wrapping_mul(0x9e37_79b9),
            i ^ 0x5a5a_5a5a,
        ],
    }
}

fn validate_compute(bytes: &[u8], swapped: bool) {
    assert_eq!(bytes.len(), COUNT * STRIDE);
    let mut rejected = 0;
    for (id, row) in bytes.chunks_exact(STRIDE).enumerate() {
        let i = ((COUNT - id) % COUNT) as u32;
        // (1,2,4,8) sums to 15, and 0 + 2 + 8 + 24 = 34.
        let dot = i * 15 + 34 * 21;
        let mut expected = [
            i,
            i + 1,
            i * 2,
            0xd234_0000 ^ i,
            i + 10,
            i * 3,
            i + 15,
            0x10ab_0000 + i,
            dot,
            dot + 75,
            dot + 150,
            dot + 225,
            !i,
            i.rotate_left(17),
            i.wrapping_mul(0x9e37_79b9),
            i ^ 0x5a5a_5a5a,
        ];
        let actual =
            std::array::from_fn(|k| u32::from_ne_bytes(row[4 * k..4 * k + 4].try_into().unwrap()));
        if swapped && i != 0 {
            assert_ne!(expected, actual, "undetected layout change at {id}");
            expected.swap(3, 7);
            rejected += 1;
        }
        assert_eq!(actual, expected, "record {id}");
    }
    assert_eq!(rejected, if swapped { COUNT - 1 } else { 0 });
}

const fn point(x: f32, y: f32, color: u32) -> Vertex {
    Vertex { x, y, color }
}

// No edge passes through a pixel center. Draw the nearer face first.
static TRIANGLES: [Vertex; 6] = [
    point(4., 6., 0xf51b_3780),
    point(56., 11., 0x11ef_218c),
    point(12., 54., 0x2529_fd61),
    point(7., 23., 0xf498_3caa),
    point(47., 5., 0xf498_3caa),
    point(55., 59., 0xf498_3caa),
];

fn shade(t: &[Vertex], x: f64, y: f64) -> Option<[u8; 4]> {
    let edges: [f64; 3] = std::array::from_fn(|i| {
        let a = t[(i + 1) % 3];
        let b = t[(i + 2) % 3];
        f64::from(b.x - a.x) * (y - f64::from(a.y)) - f64::from(b.y - a.y) * (x - f64::from(a.x))
    });
    assert!(!edges.contains(&0.));
    if edges.iter().any(|&e| e < 0.) {
        return None;
    }
    let area: f64 = edges.iter().sum();
    Some(std::array::from_fn(|channel| {
        let mut sum = 0.;
        for i in 0..3 {
            sum += edges[i] * f64::from(t[i].color.to_be_bytes()[channel]);
        }
        (sum / area).round() as u8
    }))
}

fn validate_draw(bytes: &[u8]) {
    assert_eq!(bytes.len(), SIDE * SIDE * 8);
    let (rgba, depth) = bytes.split_at(SIDE * SIDE * 4);
    let mut regions = [0; 4];
    let mut worst = 0;
    for (p, pixel) in rgba.chunks_exact(4).enumerate() {
        let x = (p % SIDE) as f64 + 0.5;
        let y = (p / SIDE) as f64 + 0.5;
        let front = shade(&TRIANGLES[..3], x, y);
        let back = shade(&TRIANGLES[3..], x, y);
        regions[usize::from(front.is_some()) + 2 * usize::from(back.is_some())] += 1;
        let (color, z) = match (front, back) {
            (Some(c), _) => (c, 0.75),
            (_, Some(c)) => (c, 0.25),
            _ => ([7, 17, 27, 255], 0.),
        };
        let actual = f32::from_ne_bytes(depth[p * 4..p * 4 + 4].try_into().unwrap());
        assert_eq!(actual, z, "depth at ({x},{y})");
        for (v, expected) in pixel.iter().zip(color) {
            let delta = v.abs_diff(expected);
            assert!(delta <= 1, "RGBA at ({x},{y}) {pixel:?} expected {color:?}");
            worst = worst.max(delta);
        }
    }
    assert!(regions.iter().all(|&n| n > 100));
    eprintln!("background, front, back, overlap = {regions:?}, maximum channel error {worst}");
}

fn metal_helper(name: &str, extra_shader: &str) -> (Command, PathBuf) {
    let dir = std::env::temp_dir().join(format!("klone-t08-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let program = dir.join("check");
    let shader = dir.join("shader.metal");
    fs::write(&shader, [SHADER, "\n", extra_shader].concat()).unwrap();
    let mut compiler = Command::new("clang");
    compiler.args(["-O3", "-Wall", "-Wextra", "-Werror", "-fobjc-arc"]);
    compiler.args(["-framework", "Foundation", "-framework", "Metal"]);
    if name == "turnover" {
        // This fixture also compiles the AppKit host and its callbacks.
        compiler.args(["-fblocks", "-Wno-unused-parameter"]);
        for framework in [
            "Cocoa",
            "QuartzCore",
            "MetalKit",
            "CoreText",
            "CoreGraphics",
            "ImageIO",
        ] {
            compiler.args(["-framework", framework]);
        }
    }
    let compiled = compiler
        .arg(format!("benchmarks/frame/{name}.m"))
        .arg("-o")
        .arg(&program)
        .status()
        .unwrap();
    assert!(compiled.success());
    let mut command = Command::new(program);
    command.arg(shader);
    (command, dir)
}

#[test]
#[ignore = "needs a Metal device and the macOS SDK"]
fn t08_metal_resource_turnover() {
    let (mut helper, dir) = metal_helper("turnover", "");
    let status = helper.status().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(
        status.success(),
        "Metal turnover helper exited with {status}"
    );
}

#[test]
#[ignore = "needs a Metal device and the macOS SDK"]
fn t08_metal_draw_and_layout() {
    let (mut helper, dir) = metal_helper(
        "contract",
        include_str!("../benchmarks/frame/contract.metal"),
    );
    let records: Vec<_> = (0..COUNT as u32).map(instance).collect();
    const {
        assert!(size_of::<Instance>() == 112);
        assert!(size_of::<Vertex>() == 12);
    }
    // SAFETY: repr(C) records consist entirely of initialized 4-byte
    // words. The size checks rule out all padding. Both arrays stay live
    // and immutable until the bytes have been written to the pipe.
    let (draw, inputs) = unsafe {
        (
            std::slice::from_raw_parts(TRIANGLES.as_ptr().cast::<u8>(), size_of_val(&TRIANGLES)),
            std::slice::from_raw_parts(records.as_ptr().cast::<u8>(), size_of_val(&records[..])),
        )
    };
    let mut child = helper
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let written = input.write_all(draw).and_then(|()| input.write_all(inputs));
    drop(input);
    let result = child.wait_with_output().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(
        result.status.success(),
        "Metal helper exited with {}",
        result.status
    );
    written.unwrap();
    let (ok, rest) = result.stdout.split_at(COUNT * STRIDE);
    let (wrong, pixels) = rest.split_at(COUNT * STRIDE);
    validate_compute(ok, false);
    validate_compute(wrong, true);
    validate_draw(pixels);
}
