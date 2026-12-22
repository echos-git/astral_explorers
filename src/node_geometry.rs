//! Maneuver markers share the trajectory camera. Only the scale of the
//! whole assembly is bounded for readability as the map zooms.
use super::{Point, Tags, Vec3, map_camera::Projection};
use crate::draw::*;
use astral_explorers::flight::NodeState;

const LENGTH: f64 = 51.;
pub(super) const TRAVEL: f32 = 16.;
const CAP: f64 = 10.5;
const EDGE: Color = 0x06111bff;

pub(super) use handle::Ball;

impl handle::Perspective for Projection {
    fn screen(&self, p: Vec3) -> Point {
        self.screen(p)
    }
    fn view_scale(&self, depth: f64) -> f64 {
        self.view_scale(depth)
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
