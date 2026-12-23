//! Inspect a single captured draw without a window, graphics libraries or
//! simulation. Build with --no-default-features on the checking machine.
use astral_explorers::render::{ALBEDO_BYTES, PATCH_VERTICES, RecordedFrame, THUMBNAIL_BYTES};
use std::{env, io, time::Instant};

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let path = args
        .next()
        .filter(|_| args.next().is_none())
        .ok_or_else(|| io::Error::other("usage: frame_info FRAME.kfr"))?;
    let start = Instant::now();
    let f = RecordedFrame::load(path)?;
    let loaded = start.elapsed();
    let start = Instant::now();
    let bytes = f.encode()?;
    let encoded = start.elapsed();
    let h = &f.header;
    println!(
        "KFR4 pixels={}x{} viewport={}x{} mode={} shader_time={} revision={}",
        h.pixels[0], h.pixels[1], h.viewport[0], h.viewport[1], h.scene[2], h.scene[7], h.revision
    );
    println!(
        "shapes={} glyphs={} hull_vertices={} indices={} active_indices={} subdraws={} poses={}",
        f.shapes.len() / 3,
        f.glyphs.len() / 6,
        f.vertices.len(),
        f.indices.len(),
        h.active_count,
        f.draws.len(),
        f.poses.len()
    );
    println!(
        "thumbnails={} thumbnail_pages={}",
        f.thumbnails.len(),
        f.thumbnail_pixels.len() / THUMBNAIL_BYTES,
    );
    println!(
        "patches={} trees={} sprites={} effects={} textures={} bytes={} load_us={} encode_us={}",
        f.terrain.len() / PATCH_VERTICES,
        f.trees.len(),
        f.sprites.len(),
        f.effects.len(),
        f.albedo.len() / ALBEDO_BYTES,
        bytes.len(),
        loaded.as_micros(),
        encoded.as_micros()
    );
    Ok(())
}
