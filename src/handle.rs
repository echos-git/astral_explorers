//! Projected grips shared by the maneuver planner and the assembly bay.
//! Camera coordinates are right, up, depth. Keep the perspective divide
//! until the last step, including the edges of the shaded grip.
use super::*;
use astral_explorers::flight::Vec3;
type Point = (f32, f32);
const EDGE: Color = 0x06111bff;

pub trait Perspective {
    fn screen(&self, p: Vec3) -> Point;
    fn view_scale(&self, depth: f64) -> f64;
}

#[derive(Clone, Copy)]
pub struct Ball {
    pub view: Vec3,
    radius: f64,
    pub p: Point,
    pub r: f32,
}

impl Ball {
    pub fn new(camera: &impl Perspective, view: Vec3, radius: f64) -> Self {
        Self {
            view,
            radius,
            p: camera.screen(view),
            r: (radius * camera.view_scale(view.z)) as f32,
        }
    }

    pub fn depth(self) -> f64 {
        self.view.z
    }

    pub fn contains(self, cursor: Point, padding: f32) -> bool {
        (self.p.0 - cursor.0).powi(2) + (self.p.1 - cursor.1).powi(2) <= (self.r + padding).powi(2)
    }

    // Project the visible hemisphere into the existing triangle batch.
    // Each latitude has a lit side, a shaded side and a dark outer lip.
    pub fn draw(self, camera: &impl Perspective, g: &mut Canvas, color: Color) {
        static RING: std::sync::LazyLock<[(f64, f64); 20]> = std::sync::LazyLock::new(|| {
            std::array::from_fn(|i| (i as f64 * std::f64::consts::TAU / 20.).sin_cos())
        });
        let front = self.view.normalized() * -1.;
        let right = front.cross(Vec3::Y).normalized();
        let up = right.cross(front);
        let mut prev = [(self.p, mix(color, WHITE, 0.14)); 20];
        let mut next = prev;
        for (latitude, brightness) in [
            (0.84, 0.9),
            (0.5, 0.72),
            (0.28, 0.55),
            (self.radius / self.view.len(), 0.),
        ] {
            let center = self.view + front * (self.radius * latitude);
            let radius = self.radius * (1. - latitude * latitude).sqrt();
            for (i, &(s, c)) in RING.iter().enumerate() {
                let p = camera.screen(center + (right * c + up * s) * radius);
                let light = brightness * (1. + 0.32 * (s - c) as f32);
                let tint = if light > 1. {
                    mix(color, WHITE, light - 1.)
                } else {
                    mix(EDGE, color, light)
                };
                next[i] = (p, tint);
            }
            for i in 0..20 {
                let j = (i + 1) % 20;
                let corners = [prev[i], prev[j], next[j], next[i]];
                g.quad(corners.map(|v| v.0), corners.map(|v| v.1));
            }
            std::mem::swap(&mut prev, &mut next);
        }
    }
}
