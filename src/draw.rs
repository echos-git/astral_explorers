//! Coordinates are logical points, positive Y down. Color is straight RGBA.
#[path = "handle.rs"]
pub mod handle;
use crate::platform::{self, Frame, Input, Text, Vertex};
use std::fmt::{Display, Write};
pub type Color = u32;
pub const INK: Color = 0x10161cff;
pub const WHITE: Color = 0xeff4f8ff;
pub const MUTED: Color = 0xa3b2c3ff;
pub const DIM: Color = 0x8293a6ff;
pub const GOLD: Color = 0xffc34eff;
pub const RED: Color = 0xff816bff;
pub const BLUE: Color = 0x74cbffff;
pub const NORMAL: u32 = 0;
pub const BOLD: u32 = 1;
pub const MONO: u32 = 2;
pub const fn alpha(c: Color, a: u8) -> Color {
    (c & !255) | a as Color
}
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let ch = |n: u32| {
        let x = ((a >> n) & 255) as f32;
        let y = ((b >> n) & 255) as f32;
        ((x + (y - x) * t) as u32) << n
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn cx(self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn inset(self, d: f32) -> Self {
        rect(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d)
    }
    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}
#[derive(Clone, Copy)]
pub struct Transform {
    pub x: f32,
    pub y: f32,
    c: f32,
    s: f32,
}
impl Transform {
    pub const ID: Self = Self {
        x: 0.,
        y: 0.,
        c: 1.,
        s: 0.,
    };
    pub fn new(x: f32, y: f32, rotation: f32, scale: f32) -> Self {
        let (s, c) = rotation.sin_cos();
        Self {
            x,
            y,
            c: c * scale,
            s: s * scale,
        }
    }
    pub fn point(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.x + self.c * x - self.s * y,
            self.y + self.s * x + self.c * y,
        )
    }
}
pub struct Canvas<'a> {
    pub f: &'a mut Frame,
    pub i: &'a Input,
    pub w: f32,
    pub h: f32,
    pub mx: f32,
    pub my: f32,
    pub tr: Transform,
    pub scale: f32,
    pub text_count: usize,
}
impl<'a> Canvas<'a> {
    pub fn new(f: &'a mut Frame, i: &'a Input) -> Self {
        let scale = (i.width / 1340.).min(i.height / 850.).clamp(0.25, 1.7);
        let (w, h) = (i.width / scale, i.height / scale);
        f.scene = [0.; 84];
        f.terrain.begin();
        f.scene[0] = w;
        f.scene[1] = h;
        Self {
            f,
            i,
            w,
            h,
            mx: i.mx / scale,
            my: i.my / scale,
            tr: Transform::ID,
            scale,
            text_count: 0,
        }
    }
    pub fn scene(&mut self, mode: u8, r: Rect, t: f32) {
        self.f.scene[2..8].copy_from_slice(&[mode as f32, r.x, r.y, r.w, r.h, t]);
    }
    pub fn over(&self, r: Rect) -> bool {
        r.has(self.mx, self.my)
    }
    pub fn clicked(&self, r: Rect) -> bool {
        self.i.pressed && self.over(r)
    }
    pub fn hit(&self, k: u8) -> bool {
        self.i.hits[k as usize] != 0
    }
    pub fn held(&self, k: u8) -> bool {
        self.i.keys[k as usize] != 0
    }
    #[inline]
    fn vertex(&self, p: (f32, f32), color: u32) -> Vertex {
        let (x, y) = self.tr.point(p.0, p.1);
        Vertex {
            x: x * self.scale,
            y: y * self.scale,
            color,
        }
    }
    pub fn triangle(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32), color: Color) {
        let verts = [
            self.vertex(a, color),
            self.vertex(b, color),
            self.vertex(c, color),
        ];
        self.f.vertices.extend_from_slice(&verts);
    }
    pub fn quad(&mut self, pts: [(f32, f32); 4], colors: [Color; 4]) {
        let [a, b, c, d] = std::array::from_fn(|i| self.vertex(pts[i], colors[i]));
        self.f.vertices.extend_from_slice(&[a, b, c, a, c, d]);
    }
    pub fn fill(&mut self, r: Rect, c: Color) {
        self.gradient(r, c, c)
    }
    pub fn gradient(&mut self, r: Rect, c: Color, d: Color) {
        self.quad(
            [
                (r.x, r.y),
                (r.right(), r.y),
                (r.right(), r.bottom()),
                (r.x, r.bottom()),
            ],
            [c, c, d, d],
        );
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: Color) {
        let x = b.0 - a.0;
        let y = b.1 - a.1;
        let s = 0.5 * w / (x * x + y * y).sqrt().max(1e-6);
        let (dx, dy) = (y * s, -x * s);
        self.quad(
            [
                (a.0 + dx, a.1 + dy),
                (b.0 + dx, b.1 + dy),
                (b.0 - dx, b.1 - dy),
                (a.0 - dx, a.1 - dy),
            ],
            [c; 4],
        );
    }
    pub fn ellipse(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        let mut last = (x + w, y);
        static UNIT: std::sync::LazyLock<[(f32, f32); 24]> = std::sync::LazyLock::new(|| {
            std::array::from_fn(|i| ((i + 1) as f32 * std::f32::consts::TAU / 24.).sin_cos())
        });
        for &(si, co) in UNIT.iter() {
            let p = (x + w * co, y + h * si);
            self.triangle((x, y), last, p, c);
            last = p;
        }
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, c: Color) {
        self.ellipse(x, y, r, r, c)
    }
    pub fn arc(&mut self, (x, y): (f32, f32), r: f32, start: f32, end: f32, w: f32, c: Color) {
        let n = (((end - start).abs() * r.sqrt() * 2.).ceil() as usize).clamp(6, 200);
        let mut prev = (x + r * start.cos(), y + r * start.sin());
        for i in 1..=n {
            let angle = start + (end - start) * i as f32 / n as f32;
            let p = (x + r * angle.cos(), y + r * angle.sin());
            self.line(prev, p, w, c);
            prev = p;
        }
    }
    pub fn ring(&mut self, x: f32, y: f32, r: f32, w: f32, c: Color) {
        self.arc((x, y), r, 0., std::f32::consts::TAU, w, c)
    }
    pub fn rounded(&mut self, r: Rect, radius: f32, c: Color) {
        let d = radius.min(r.h * 0.5).min(r.w * 0.5);
        if d <= 0. {
            return;
        }
        self.fill(rect(r.x + d, r.y, r.w - d * 2., r.h), c);
        for sign in [-1., 1.] {
            let x = r.cx() + sign * (r.w * 0.5 - d);
            self.fill(rect(x + d * sign.min(0.), r.y + d, d, r.h - 2. * d), c);
            for sy in [-1., 1.] {
                let y = r.cy() + sy * (r.h * 0.5 - d);
                let mut prev = (x + d * sign, y);
                for j in 1..=5 {
                    let (sn, cs) = (j as f32 * std::f32::consts::FRAC_PI_2 / 5.).sin_cos();
                    let p = (x + cs * sign * d, y + sn * sy * d);
                    self.triangle((x, y), prev, p, c);
                    prev = p;
                }
            }
        }
    }
    pub fn label(
        &mut self,
        (x, y): (f32, f32),
        size: f32,
        color: Color,
        font: u32,
        align: f32,
        value: impl Display,
    ) {
        let index = self.text_count;
        if self.f.texts.len() <= index {
            self.f.texts.push(Text {
                x: 0.,
                y: 0.,
                size: 0.,
                color: 0,
                font: 0,
                text: String::with_capacity(32),
            });
        }
        let t = &mut self.f.texts[index];
        t.text.clear();
        write!(&mut t.text, "{value}").unwrap();
        t.size = size * self.scale;
        t.y = y * self.scale;
        t.color = color;
        t.font = font;
        t.x = x * self.scale
            - if align == 0. {
                0.
            } else {
                align * platform::measure(&t.text, t.size, font)
            };
        self.text_count += 1;
    }
    pub fn txt(&mut self, x: f32, y: f32, size: f32, c: Color, font: u32, t: impl Display) {
        self.label((x, y), size, c, font, 0., t)
    }
    pub fn right(&mut self, x: f32, y: f32, size: f32, c: Color, font: u32, t: impl Display) {
        self.label((x, y), size, c, font, 1., t)
    }
    pub fn center(&mut self, x: f32, y: f32, size: f32, c: Color, font: u32, t: impl Display) {
        self.label((x, y), size, c, font, 0.5, t)
    }
}

// Shared hardware controls for assembly, map and flight.
pub fn bevel(g: &mut Canvas, r: Rect, k: f32, top: Color, bottom: Color) {
    let k = k.min(r.h * 0.5).min(r.w * 0.5);
    let (x, y, b, t) = (r.x, r.y, r.right(), r.bottom());
    let c = mix(top, bottom, k / r.h);
    let d = mix(top, bottom, 1. - k / r.h);
    g.quad(
        [(x + k, y), (b - k, y), (b, y + k), (x, y + k)],
        [top, top, c, c],
    );
    g.gradient(rect(x, y + k, r.w, r.h - 2. * k), c, d);
    g.quad(
        [(x, t - k), (b, t - k), (b - k, t), (x + k, t)],
        [d, d, bottom, bottom],
    );
}
const EDGE: Color = 0x070d13ff;
const BRASS: Color = 0xe2b66eff;
pub fn panel(g: &mut Canvas, r: Rect) {
    let k = (r.h * 0.2).min(10.);
    let shadow = rect(r.x + 1., r.y + 3., r.w, r.h);
    bevel(g, shadow, k, 0x00000070, 0x00000070);
    bevel(g, r, k, EDGE, EDGE);
    bevel(g, r.inset(1.), k - 0.5, 0xc9d3d9ff, 0x57636bff);
    bevel(g, r.inset(2.), k - 1., 0x798894ff, 0x101b22ff);
    bevel(g, r.inset(4.), k - 2., 0x43515fff, 0x1a2530ff);
}

pub fn well(g: &mut Canvas, r: Rect) {
    bevel(g, r, 4., 0x020507ff, 0x92a1aaff);
    bevel(g, r.inset(1.5), 3., EDGE, 0x050d10ff);
    bevel(g, r.inset(3.), 2., 0x0a171cff, 0x142d2cff);
    g.gradient(
        rect(r.x + 5., r.y + 3., r.w - 10., r.h * 0.34),
        0xb3e9f21c,
        0xb3e9f205,
    );
}

pub fn screw(g: &mut Canvas, x: f32, y: f32) {
    g.circle(x, y + 1., 4.4, 0x788790ff);
    g.circle(x, y, 4.5, EDGE);
    g.circle(x, y, 3.3, 0x8a5d2eff);
    g.circle(x, y - 0.7, 2.8, BRASS);
    g.line((x - 1.8, y + 1.), (x + 1.8, y - 1.6), 1.3, 0x342311ff);
}

pub fn lamp(g: &mut Canvas, x: f32, y: f32, c: Color) {
    g.circle(x, y + 0.6, 6., 0x54697bff);
    g.circle(x, y, 5.8, EDGE);
    if c != 0x54697bff {
        g.circle(x, y, 8., alpha(c, 29));
        g.circle(x, y, 5., alpha(c, 68));
    }
    g.circle(x, y, 3.8, c);
    g.circle(x - 1., y - 1.2, 1.5, mix(c, WHITE, 0.78));
}

pub fn key(g: &mut Canvas, r: Rect, title: impl Display, active: bool) -> bool {
    let hot = g.over(r);
    let (edge, top, base, label) = if active {
        (0xffe5acff, 0xffcf69ff, 0xef9425ff, EDGE)
    } else if hot {
        (0xffb844ff, 0x637686ff, 0x384e5eff, WHITE)
    } else {
        (0x90a3b0ff, 0x526473ff, 0x263541ff, WHITE)
    };
    bevel(g, r, 5., EDGE, 0x080e14ff);
    bevel(
        g,
        r.inset(1.5),
        4.,
        edge,
        if active { 0x885021ff } else { 0x0c141bff },
    );
    let cap = r.inset(3.);
    bevel(g, cap, 3., if hot && active { WHITE } else { top }, base);
    g.fill(rect(cap.x + 3., cap.y, cap.w - 6., 1.), 0xffffff54);
    g.center(r.cx(), r.cy() - 7.5, 12., label, BOLD, title);
    g.clicked(r)
}
