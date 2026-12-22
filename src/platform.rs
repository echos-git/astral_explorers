//! All platform pointers stay inside this module. AppKit drives the event loop on
//! the main thread. Metal copies our slices synchronously before returning.
use std::{
    ffi::{CString, c_char, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::OnceLock,
};
pub const LEFT: usize = 128;
pub const RIGHT: usize = 129;
pub const UP: usize = 130;
pub const DOWN: usize = 131;
pub const SHIFT: usize = 132;
pub const CONTROL: usize = 133;
/// Edge for a period press with Option held at key-down.
pub const OPTION_PERIOD: usize = 134;
pub const OPTION_CLICK: usize = 135;

#[derive(Clone)]
#[repr(C)]
pub struct Input {
    pub width: f32,
    pub height: f32,
    pub dt: f32,
    pub mx: f32,
    pub my: f32,
    pub scroll: f32,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub right_down: bool,
    pub right_pressed: bool,
    pub press_control: bool,
    pub keys: [u8; 256],
    pub hits: [u8; 256],
    /// Input-only callback on loss of keyboard focus. No drawable needed.
    pub focus_lost: bool,
    pub pilot_changed: bool,
    pub pilot_path: [u8; 1024],
}
impl Input {
    pub fn pilot_file(&self) -> Option<&std::path::Path> {
        use std::{ffi::CStr, os::unix::ffi::OsStrExt};
        if self.pilot_path[0] == 0 {
            return None;
        }
        let path = CStr::from_bytes_until_nul(&self.pilot_path).ok()?;
        Some(std::path::Path::new(std::ffi::OsStr::from_bytes(
            path.to_bytes(),
        )))
    }
}
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub color: u32,
}
pub struct Text {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub color: u32,
    pub font: u32,
    pub text: String,
}
pub type Scene = [f32; 92];

pub struct Frame {
    pub vertices: Vec<Vertex>,
    pub texts: Vec<Text>,
    pub active_labels: usize,
    pub scene: Scene,
    pub model: crate::spatial::Model,
    pub terrain: crate::landscape::Landscape,
    pub terrain_quality: crate::terrain_quality::TerrainQuality,
}
impl Default for Frame {
    fn default() -> Self {
        Self {
            vertices: Vec::new(),
            texts: Vec::new(),
            active_labels: 0,
            scene: [0.; 92],
            model: Default::default(),
            terrain: Default::default(),
            terrain_quality: Default::default(),
        }
    }
}
#[derive(Clone, Copy)]
#[repr(C)]
struct Glyph {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    color: u32,
}
#[repr(C)]
struct Packet {
    vertices: *const Vertex,
    count: usize,
    letters: *const Glyph,
    letter_count: usize,
    scene: Scene,
    model: *const crate::vehicle::Vertex,
    indices: *const u32,
    model_count: usize,
    index_count: usize,
    active_count: usize,
    revision: u64,
    debris: *const crate::spatial::DebrisDraw,
    debris_count: usize,
    terrain: *const crate::landscape::Vertex,
    patch_count: usize,
    flex: *const [f32; 8],
    flex_count: usize,
    trees: *const crate::landscape::Tree,
    sprites: *const crate::landscape::Tree,
    tree_count: usize,
    sprite_count: usize,
}
// Keep the packet, vertex strides and event layout checked at build time.
const _: () = {
    assert!(size_of::<Input>() == 1568);
    assert!(std::mem::offset_of!(Input, pilot_path) == 544);
    assert!(size_of::<Packet>() == 528);
    assert!(std::mem::offset_of!(Packet, trees) == 496);
    assert!(size_of::<crate::landscape::Tree>() == 32);
    assert!(std::mem::offset_of!(Packet, flex) == 480);
    assert!(klone::craft::MAX_PARTS <= 64);
    assert!(std::mem::offset_of!(Packet, terrain) == 464);
    assert!(size_of::<crate::landscape::Vertex>() == 32);
    assert!(crate::landscape::COUNT == 81);
    assert!(std::mem::offset_of!(Packet, debris) == 448);
    assert!(size_of::<crate::spatial::DebrisDraw>() == 64);
    assert!(size_of::<crate::vehicle::Vertex>() == 32);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, pos) == 0);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, normal) == 12);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, color) == 24);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, part) == 28);
    assert!(std::mem::offset_of!(Packet, model) == 400);
    assert!(size_of::<Vertex>() == 12);
    assert!(std::mem::offset_of!(Vertex, color) == 8);
    assert!(size_of::<Glyph>() == 20);
    assert!(std::mem::offset_of!(Glyph, u) == 8);
    assert!(std::mem::offset_of!(Glyph, color) == 16);
    assert!(std::mem::offset_of!(Input, keys) == 30);
    assert!(std::mem::offset_of!(Input, focus_lost) == 542);
    assert!(std::mem::offset_of!(Packet, scene) == 32);
};
static ADVANCE: OnceLock<[f32; 384]> = OnceLock::new();
fn glyph(b: u8, font: u32) -> usize {
    (font * 128) as usize
        + if (32..127).contains(&b) {
            b as usize
        } else {
            63
        }
}
pub fn measure(text: &str, size: f32, font: u32) -> f32 {
    let a = ADVANCE.get().expect("initialized font atlas");
    text.bytes().map(|b| a[glyph(b, font)]).sum::<f32>() * size / 48.
}
struct Host<F> {
    draw: F,
    frame: Frame,
    glyphs: Vec<Glyph>,
    panic: Option<Box<dyn std::any::Any + Send>>,
}
impl<F: FnMut(&Input, &mut Frame)> Host<F> {
    fn draw(&mut self, input: &Input) -> Packet {
        self.frame.vertices.clear();
        (self.draw)(input, &mut self.frame);
        self.glyphs.clear();
        let adv = ADVANCE.get().unwrap();
        for t in &self.frame.texts[..self.frame.active_labels] {
            let scale = t.size / 48.;
            let mut x = t.x;
            for b in t.text.bytes() {
                let i = glyph(b, t.font);
                if b != b' ' {
                    let uv = (i % 16, i / 16);
                    let make = |u: f32, v: f32| Glyph {
                        x: x + (u * 64. - 6.) * scale,
                        y: t.y + (v * 72. - 6.) * scale,
                        u: (uv.0 as f32 + u) / 16.,
                        v: (uv.1 as f32 + v) / 24.,
                        color: t.color,
                    };
                    let (a, b, c, d) = (make(0., 0.), make(1., 0.), make(1., 1.), make(0., 1.));
                    self.glyphs.extend_from_slice(&[a, b, c, a, c, d]);
                }
                x += adv[i] * scale;
            }
        }
        Packet {
            vertices: self.frame.vertices.as_ptr(),
            count: self.frame.vertices.len(),
            letters: self.glyphs.as_ptr(),
            letter_count: self.glyphs.len(),
            scene: self.frame.scene,
            model: self.frame.model.mesh.vertices.as_ptr(),
            indices: self.frame.model.mesh.indices.as_ptr(),
            model_count: self.frame.model.mesh.vertices.len(),
            index_count: self.frame.model.mesh.indices.len(),
            active_count: if self.frame.scene[68] > 0. {
                self.frame.model.active_count
            } else {
                self.frame.model.opaque_count
            },
            revision: self.frame.model.revision,
            debris: self.frame.model.draws.as_ptr(),
            debris_count: self.frame.model.draws.len(),
            terrain: self.frame.terrain.vertices.as_ptr(),
            patch_count: self.frame.terrain.vertices.len() / crate::landscape::COUNT,
            flex: self.frame.model.flex.as_ptr(),
            flex_count: self.frame.model.active_flex,
            trees: self.frame.terrain.trees.models.as_ptr(),
            sprites: self.frame.terrain.trees.sprites.as_ptr(),
            tree_count: self.frame.terrain.trees.models.len(),
            sprite_count: self.frame.terrain.trees.sprites.len(),
        }
    }
}
type Callback = extern "C" fn(*mut c_void, *const Input, *mut Packet, *const [f32; 384]) -> bool;
// SAFETY: native/host.m mirrors these repr(C) records and uses the macOS C ABI.
// kl_run is synchronous and calls the callback serially on the invoking thread.
unsafe extern "C" {
    #[cfg(test)]
    fn kl_resident_bytes() -> u64;
    fn kl_run(
        host: *mut c_void,
        cb: Callback,
        name: *const c_char,
        w: u32,
        h: u32,
        capture: bool,
        shader: *const c_char,
    ) -> bool;
}
#[cfg(test)]
pub fn resident_bytes() -> u64 {
    // SAFETY: the host reads its own Mach task without borrowing Rust data.
    unsafe { kl_resident_bytes() }
}

extern "C" fn callback<F: FnMut(&Input, &mut Frame)>(
    ptr: *mut c_void,
    i: *const Input,
    out: *mut Packet,
    adv: *const [f32; 384],
) -> bool {
    // SAFETY: kl_run holds the unique borrow of this exact Host<F> for the call.
    // The main-thread delegate prevents re-entry. No code outside this module
    // can obtain this private callback. All passed records are disjoint.
    let h = unsafe { &mut *ptr.cast::<Host<F>>() };
    if h.panic.is_some() {
        return false;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the renderer owns an initialized 384-element metrics table
        // and a valid immutable Input for the duration of this callback.
        ADVANCE.get_or_init(|| unsafe { *adv });
        // SAFETY: i points to a live C Input. No reference escapes draw().
        h.draw(unsafe { &*i })
    }));
    match result {
        Ok(packet) => {
            // SAFETY: the host supplies one aligned writable Packet. It copies
            // the uploaded slices before the next callback or the destruction of Host.
            unsafe { out.write(packet) }
            true
        }
        Err(e) => {
            h.panic = Some(e);
            false
        }
    }
}
#[cfg(test)]
#[path = "metal_contract.rs"]
mod metal_contract;

const SHADER: &str = concat!(
    include_str!("../native/atmosphere.metal"),
    "\n",
    include_str!("../native/clouds.metal"),
    "\n",
    include_str!("../native/sky.metal"),
    "\n",
    include_str!("../native/scenery.metal"),
    "\n",
    include_str!("../native/navball.metal"),
    "\n",
    include_str!("../native/pipeline.metal"),
    "\n",
    include_str!("../native/terrain.metal"),
    "\n",
    include_str!("../native/trees.metal")
);

fn invoke<F: FnMut(&Input, &mut Frame)>(
    name: &str,
    w: u32,
    h: u32,
    capture: bool,
    draw: F,
) -> bool {
    let Ok(name) = CString::new(name) else {
        return false;
    };
    let code = CString::new(SHADER).unwrap();
    let mut host = Host {
        frame: Frame::default(),
        draw,
        glyphs: Vec::new(),
        panic: None,
    };
    // SAFETY: host and both C strings live until kl_run detaches its delegate
    // and returns. The GPU receives independent buffer copies, never Rust refs.
    // callback<F> agrees with the concrete type hidden behind the context.
    let ok = unsafe {
        kl_run(
            (&raw mut host).cast(),
            callback::<F>,
            name.as_ptr(),
            w,
            h,
            capture,
            code.as_ptr(),
        )
    };
    if let Some(panic) = host.panic {
        std::panic::resume_unwind(panic)
    }
    ok
}
pub fn run<F: FnMut(&Input, &mut Frame)>(title: &str, w: u32, h: u32, draw: F) {
    assert!(
        invoke(title, w, h, false, draw),
        "Metal window initialization failed"
    )
}
pub fn screenshot<F: FnMut(&Input, &mut Frame)>(path: &str, w: u32, h: u32, draw: F) -> bool {
    invoke(path, w, h, true, draw)
}

/// Input fixture for exercising the UI without a window or CoreText.
#[cfg(test)]
pub(crate) fn test_input() -> Input {
    ADVANCE.get_or_init(|| [24.; 384]);
    Input {
        width: 1340.,
        height: 850.,
        dt: 1. / 60.,
        mx: 0.,
        my: 0.,
        scroll: 0.,
        down: false,
        pressed: false,
        released: false,
        right_down: false,
        right_pressed: false,
        press_control: false,
        keys: [0; 256],
        hits: [0; 256],
        focus_lost: false,
        pilot_changed: false,
        pilot_path: [0; 1024],
    }
}
