//! Project attachment axes through the same camera used to pick the mesh.
//! A drag measures from its initial pose. Only mouse-up enters history.
use super::*;
use klone::craft::{Instance, Pose};
use spatial::Camera;
use std::f32::consts::TAU;

const COLORS: [Color; 3] = [RED, MINT, BLUE];
const AXES: [&str; 3] = ["X", "Y", "Z"];
type Point = (f32, f32);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Tool {
    #[default]
    Place,
    Translate,
    Rotate,
}
#[derive(Clone, Copy)]
pub(super) struct Drag {
    axis: usize,
    start: Point,
    // Axis projection in pixels per metre, or a unit ring tangent.
    vector: Point,
}

pub(super) fn keyboard(g: &Canvas) -> Option<(usize, i16)> {
    [(b'S', b'W'), (b'Q', b'E'), (b'D', b'A')]
        .into_iter()
        .enumerate()
        .find_map(|(axis, (negative, positive))| {
            let sign = i16::from(g.hit(positive)) - i16::from(g.hit(negative));
            (sign != 0).then_some((axis, sign))
        })
}
fn wrap(angle: i32) -> i16 {
    ((angle + 180).rem_euclid(360) - 180) as i16
}

impl Grip {
    pub(super) fn rotate_input(&mut self, g: &Canvas) {
        if g.hit(b' ') {
            self.turns = 0;
            self.tilt = [0; 3];
        } else if let Some((axis, sign)) = keyboard(g) {
            let fine = g.i.keys[crate::platform::SHIFT] != 0;
            if axis == 1 && !fine {
                self.turns = (self.turns + if sign < 0 { 23 } else { 1 }) % 24;
            } else {
                self.tilt[axis] = wrap(i32::from(
                    self.tilt[axis] + sign * if fine { 5 } else { 90 },
                ));
            }
        }
    }
    pub(super) fn orient(&self, craft: &mut Craft, index: usize) -> Result<(), &'static str> {
        if self.tilt == [0; 3] {
            return Ok(());
        }
        let mut pose = craft.pose(index).ok_or("Missing part")?;
        for (angle, delta) in pose.rotation.iter_mut().zip(self.tilt) {
            *angle = wrap(i32::from(*angle + delta));
        }
        craft.set_pose(index, pose)
    }
}

fn center(camera: &Camera, part: Instance) -> Point {
    let [x, y, z] = part.center();
    camera.project(x, -y, z)
}
pub(super) fn project_axes(camera: &Camera, v: Instance) -> [Point; 3] {
    let [x, y, z] = v.center();
    let (u, w) = center(camera, v);
    [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|axis| {
        let [a, b, c] = v.mount_direction(axis);
        let (r, s) = camera.project(x + a * 0.1, -y - b * 0.1, z + c * 0.1);
        ((r - u) * 10., (s - w) * 10.)
    })
}
fn unit((x, y): Point) -> Point {
    let length = x.hypot(y).max(0.001);
    (x / length, y / length)
}
fn distance((x, y): Point, (a, b): Point, (c, d): Point) -> f32 {
    let (u, v) = (c - a, d - b);
    let k = (((x - a) * u + (y - b) * v) / (u * u + v * v).max(0.001)).clamp(0., 1.);
    (x - a - u * k).hypot(y - b - v * k)
}

impl Editor {
    fn increment(&self, g: &Canvas) -> i32 {
        if g.i.keys[crate::platform::SHIFT] != 0 || !self.tools.snap {
            1
        } else if self.tools.tool == Tool::Translate {
            10
        } else {
            15
        }
    }
    fn adjusted(&self, index: usize, axis: usize, delta: i32) -> Pose {
        let mut pose = self.craft.pose(index).unwrap();
        if self.tools.tool == Tool::Translate {
            pose.offset[axis] = (i32::from(pose.offset[axis]) + delta).clamp(-1000, 1000) as i16;
        } else {
            pose.rotation[axis] = wrap(i32::from(pose.rotation[axis]) + delta);
        }
        pose
    }
    pub(super) fn step(&mut self, g: &Canvas, index: usize, axis: usize, sign: i16) {
        let pose = self.adjusted(index, axis, i32::from(sign) * self.increment(g));
        self.pose_edit(index, pose);
    }
    fn pose_edit(&mut self, index: usize, pose: Pose) {
        if self.craft.pose(index) == Some(pose) {
            return;
        }
        let mut c = self.craft.clone();
        self.apply(c.set_pose(index, pose).map(|()| (c, index)));
    }
    pub(super) fn drag_handle(&mut self, g: &mut Canvas, bay: Rect) -> Option<Candidate> {
        let drag = self.handle?;
        let index = self.selected?;
        let (x, y) = drag.vector;
        let pixels = (g.mx - drag.start.0) * x + (g.my - drag.start.1) * y;
        let units = if self.tools.tool == Tool::Translate {
            pixels * 100. / (x * x + y * y).max(1.)
        } else {
            pixels * 0.75
        };
        let increment = self.increment(g);
        let delta = (units / increment as f32).round() as i32 * increment;
        let pose = self.adjusted(index, drag.axis, delta);
        if g.i.released {
            self.handle = None;
            self.pose_edit(index, pose);
            return None;
        }
        let mut craft = self.craft.clone();
        craft.set_pose(index, pose).ok()?;
        let report = craft.check();
        let camera = floating::draw_bay(g, bay, &self.orbit, &craft, &report, self.report.size, 0.);
        self.balance.markers(g, &camera, &report, 0.);
        spatial::highlight(g, Some(index), None);
        if let Some(part) = self.focus_part(&craft, &report, index) {
            self.handles(g, &camera, part, false);
        }
        Some(Candidate {
            craft,
            index,
            report,
            lift: 0.,
        })
    }
    pub(super) fn focus_part(
        &self,
        craft: &Craft,
        report: &Report,
        index: usize,
    ) -> Option<Instance> {
        if craft.is_floating(index) {
            return craft
                .floating_instances(report.size.axial)
                .into_iter()
                .find(|v| v.index == index);
        }
        let mut copies = report
            .instances()
            .iter()
            .copied()
            .filter(|v| v.index == index);
        copies.clone().nth(self.copy).or_else(|| copies.next())
    }
    pub(super) fn closest_copy(&self, g: &Canvas, camera: &Camera, index: usize) -> usize {
        self.report
            .instances()
            .iter()
            .filter(|v| v.index == index)
            .enumerate()
            .min_by_key(|(_, v)| {
                let (x, y) = center(camera, **v);
                (g.mx - x).hypot(g.my - y) as u32
            })
            .map_or(0, |(i, _)| i)
    }
    /// Return true when a handle owns this press, so mesh picking and
    /// orbit never compete with the manipulator.
    pub(super) fn handles(
        &mut self,
        g: &mut Canvas,
        camera: &Camera,
        v: Instance,
        active: bool,
    ) -> bool {
        let origin = center(camera, v);
        let axes = project_axes(camera, v);
        let cursor = (g.mx, g.my);
        let mut nearest = 10.;
        let mut hit = None;
        let mut test = |axis: usize, a: Point, b: Point, vector: Point| {
            let d = distance(cursor, a, b);
            if d < nearest {
                nearest = d;
                hit = Some(Drag {
                    axis,
                    start: cursor,
                    vector,
                });
            }
        };
        let scale = axes.iter().map(|(x, y)| x.hypot(*y)).fold(1., f32::max);
        for (axis, &color) in COLORS.iter().enumerate() {
            let highlight = self.handle.is_some_and(|h| h.axis == axis);
            let tint = if highlight { WHITE } else { color };
            let end = if self.tools.tool == Tool::Translate {
                let (x, y) = unit(axes[axis]);
                let p = |n: f32| (origin.0 + x * n, origin.1 + y * n);
                if axes[axis].0.hypot(axes[axis].1) < 0.08 * scale {
                    continue;
                }
                test(axis, p(14.), p(93.), axes[axis]);
                g.line(origin, p(66.), 6., BLACK);
                g.line(origin, p(66.), 3., tint);
                let (a, b) = p(58.);
                g.triangle(
                    (a + 6. * y, b - 6. * x),
                    (a - 6. * y, b + 6. * x),
                    p(75.),
                    tint,
                );
                p(90.)
            } else {
                let (a, b) = (axes[(axis + 1) % 3], axes[(axis + 2) % 3]);
                let radius = (72. + axis as f32 * 6.) / scale;
                let p = |t: f32| {
                    let (s, c) = t.sin_cos();
                    (
                        origin.0 + radius * (c * a.0 + s * b.0),
                        origin.1 + radius * (c * a.1 + s * b.1),
                    )
                };
                let mut last = p(0.);
                for i in 1..=64 {
                    let next = p(TAU * i as f32 / 64.);
                    test(axis, last, next, unit((next.0 - last.0, next.1 - last.1)));
                    g.line(last, next, 4., 0x08121ca0);
                    g.line(last, next, if highlight { 3. } else { 2. }, tint);
                    last = next;
                }
                p([0.36, 2.16, 3.64][axis])
            };
            g.circle(end.0, end.1, 11., BLACK);
            g.ring(end.0, end.1, 10., 1.5, tint);
            g.center(end.0, end.1 - 7., 12., tint, BOLD, AXES[axis]);
        }
        g.circle(origin.0, origin.1, 6., BLACK);
        g.ring(origin.0, origin.1, 5., 2., WHITE);
        if active && let Some(d) = hit {
            g.ring(g.mx, g.my, 7., 2., COLORS[d.axis]);
            if g.i.pressed {
                if g.i.down {
                    self.handle = Some(d);
                }
                return true;
            }
        }
        false
    }

    pub(super) fn inspector(&mut self, g: &mut Canvas, index: usize, pose: Pose) {
        let r = rect(g.w - RIGHT + 4., TOP + 14., RIGHT - 16., 194.);
        panel(g, r);
        let move_tool = self.tools.tool == Tool::Translate;
        let (values, unit) = if move_tool {
            (pose.offset, "cm")
        } else {
            (pose.rotation, "deg")
        };
        lamp(g, r.x + 17., r.y + 20., MINT);
        g.txt(
            r.x + 31.,
            r.y + 11.,
            14.,
            WHITE,
            BOLD,
            self.craft.part(index).unwrap().spec().title,
        );
        for axis in 0..3 {
            let y = r.y + 38. + axis as f32 * 36.;
            let x = r.x + 10.;
            well(g, rect(x, y, 132., 32.));
            g.txt(x + 9., y + 7., 14., COLORS[axis], BOLD, AXES[axis]);
            g.right(
                x + 123.,
                y + 7.,
                14.,
                WHITE,
                MONO,
                format_args!("{:+} {unit}", values[axis]),
            );
            for (j, (label, sign)) in [("-", -1), ("+", 1)].into_iter().enumerate() {
                if key(
                    g,
                    rect(x + 136. + 39. * j as f32, y, 37., 32.),
                    label,
                    false,
                ) {
                    self.step(g, index, axis, sign);
                }
            }
        }
        if key(
            g,
            rect(r.x + 10., r.y + 150., 103., 32.),
            "Reset pose",
            false,
        ) {
            self.pose_edit(index, Pose::default());
        }
        if key(g, rect(r.x + 118., r.y + 150., 104., 32.), "Place", false) {
            self.tools.tool = Tool::Place;
        }
    }
}
