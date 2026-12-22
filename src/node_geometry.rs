//! Maneuver markers share the trajectory camera. Only the scale of the
//! whole assembly is bounded for readability as the map zooms.
use super::{Point, Tags, Vec3, distance_sq, map_camera::Projection};
use crate::draw::*;
use klone::flight::NodeState;

const LENGTH: f64 = 51.;
pub(super) const TRAVEL: f32 = 16.;
const CAP: f64 = 10.5;
const EDGE: Color = 0x06111bff;

#[derive(Clone, Copy)]
pub(super) struct Ball {
    view: Vec3,
    radius: f64,
    pub p: Point,
    pub r: f32,
}

impl Ball {
    fn new(map: &Projection, view: Vec3, radius: f64) -> Self {
        Self {
            view,
            radius,
            p: map.screen(view),
            r: (radius * map.view_scale(view.z)) as f32,
        }
    }

    pub fn depth(self) -> f64 {
        self.view.z
    }

    pub fn contains(self, cursor: Point, padding: f32) -> bool {
        distance_sq(self.p, cursor) <= (self.r + padding).powi(2)
    }

    // Project the visible hemisphere into the existing triangle batch.
    // Each latitude has a lit side, a shaded side and a dark outer lip.
    pub fn draw(self, map: &Projection, g: &mut Canvas, color: Color) {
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
                let p = map.screen(center + (right * c + up * s) * radius);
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

pub(super) struct Marker<'a> {
    pub map: &'a Projection,
    pub hub: Ball,
    unit: f64,
    axes: [Vec3; 3],
}

impl<'a> Marker<'a> {
    pub fn new(
        map: &'a Projection,
        position: Vec3,
        state: &NodeState,
        selected: bool,
    ) -> Option<Self> {
        map.project(position)?;
        let view = map.view_point(position);
        let scale = map.view_scale(view.z);
        let unit = (scale / map.scale).clamp(0.78, 1.12) / scale;
        let hub = Ball::new(map, view, unit * if selected { 8.5 } else { 7. });
        let axes = [state.prograde, state.normal, state.radial].map(|v| map.view_vector(v) * unit);
        Some(Self {
            map,
            hub,
            unit,
            axes,
        })
    }

    pub fn cap(&self, axis: usize, sign: f32, travel: f32) -> Ball {
        let end = self.hub.view + self.axes[axis] * (sign as f64 * (LENGTH + travel as f64));
        Ball::new(self.map, end, self.unit * CAP)
    }

    pub fn reserve(&self, tags: &mut Tags) {
        // Both extrema of a pull project onto the same line through the
        // hub. Keep the swept area clear so labels stay still while editing.
        let (x, y) = self.hub.p;
        for axis in 0..3 {
            for sign in [-1., 1.] {
                let end = self.cap(axis, sign, TRAVEL);
                let pad = end.r.max(self.hub.r) + 4.;
                let (u, v) = end.p;
                tags.reserve(rect(
                    x.min(u) - pad,
                    y.min(v) - pad,
                    (x - u).abs() + 2. * pad,
                    (y - v).abs() + 2. * pad,
                ));
            }
        }
    }

    pub fn shaft(&self, g: &mut Canvas, end: Ball, color: Color) {
        let a = self.hub.view;
        let b = end.view;
        // Offset both edges perpendicular to the plane through the eye
        // and the two endpoints. The near end is wider in projection.
        let n = a.cross(b).normalized() * (self.unit * 1.9);
        let shade = mix(EDGE, color, 0.15);
        for side in [n, n * -1.] {
            g.quad(
                [
                    self.hub.p,
                    end.p,
                    self.map.screen(b + side),
                    self.map.screen(a + side),
                ],
                [color, color, shade, shade],
            );
        }
    }
}
