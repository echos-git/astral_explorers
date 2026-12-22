//! Free positions use a camera-facing plane through the bay. Once dropped,
//! each group stays in that 3D location as the player orbits the camera.
use super::*;
use klone::{
    craft::{Instance, StackSize},
    flight::Vec3,
};
use spatial::Camera;

pub(super) fn draw_bay(
    g: &mut Canvas,
    bay: Rect,
    orbit: &spatial::Orbit,
    craft: &Craft,
    report: &Report,
    size: StackSize,
    lift: f32,
) -> Camera {
    if craft.floating_count() == 0 {
        return spatial::bay(g, bay, orbit, report.instances(), size);
    }
    // Preview raises the tip by lift. Compensate so other parked groups
    // remain stationary while an insertion opens the stack.
    let mut instances = craft.floating_instances(size.axial + lift);
    instances.extend_from_slice(report.instances());
    spatial::bay(g, bay, orbit, &instances, size)
}

fn vec3([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(x), f64::from(y), f64::from(z))
}

/// Reject a failed snap on a piece, even if the previous frame showed a
/// different tentative mesh. Clip the camera ray to the two end planes,
/// then find its closest approach to the cylinder axis in that interval.
fn over_hull(origin: Vec3, ray: Vec3, part: Instance) -> bool {
    let shape = part.transform();
    let axis = vec3(shape.direction([0., 1., 0.]));
    let p = origin - vec3(shape.center());
    let spec = part.part.spec();
    let half = f64::from(spec.height) * 0.5;
    let start = p.dot(axis);
    let rate = ray.dot(axis);
    let (lo, hi) = if rate.abs() < 1e-8 {
        if start.abs() > half {
            return false;
        }
        (0., f64::INFINITY)
    } else {
        let a = (-half - start) / rate;
        let b = (half - start) / rate;
        (a.min(b).max(0.), a.max(b))
    };
    if lo > hi {
        return false;
    }
    let v = ray - axis * rate;
    let lateral = p - axis * start;
    let t = (-lateral.dot(v) / v.dot(v).max(1e-16)).clamp(lo, hi);
    (lateral + v * t).len() <= f64::from(spec.width) * 0.5
}

impl Editor {
    /// Put a duplicate beside the vehicle, within the current camera view.
    pub(super) fn duplicate(&mut self, g: &Canvas, index: usize) {
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        let size = self.report.size;
        let camera = spatial::bay_camera(bay, &self.orbit, size);
        let source = self.focus_part(&self.craft, &self.report, index).unwrap();
        let [x, y, z] = source.center();
        let (u, v) = camera.project(x, -y, z);
        let side = if u > bay.cx() + 80. { -1. } else { 1. };
        let cursor = (
            bay.cx() + side * ((g.w - LEFT - RIGHT) * 0.30),
            v.clamp(bay.y + 156., bay.bottom() - 118.),
        );
        let point = camera.bay_point(cursor.0, cursor.1, size.height() * 0.5);
        let edit = self
            .craft
            .duplicated(index, [0; 3])
            .and_then(|(mut craft, id)| {
                let root = craft
                    .floating_instances(0.)
                    .into_iter()
                    .find(|p| p.index == id)
                    .unwrap();
                let delta = point - vec3(root.center());
                craft.position_floating(
                    id,
                    [delta.x, delta.y, delta.z].map(|n| (n * 100.).round() as i32),
                )?;
                Ok((craft, id))
            });
        self.tools.tool = Tool::Place;
        self.apply(edit);
    }

    pub(super) fn park_candidate(
        &self,
        g: &Canvas,
        bay: Rect,
        index: usize,
        turns: u8,
    ) -> Result<Candidate, &'static str> {
        let camera = spatial::bay_camera(bay, &self.orbit, self.report.size);
        let (origin, ray) = camera.ray(g.mx, g.my);
        if self
            .report
            .instances()
            .iter()
            .any(|&part| over_hull(origin, ray, part))
            || self
                .craft
                .floating_instances(self.report.size.axial)
                .into_iter()
                .any(|v| v.index != index && over_hull(origin, ray, v))
        {
            return Err("Drag into clear space to detach");
        }
        let (mut craft, index) = self.craft.parked(index, [0; 3], turns)?;
        let report = craft.check();
        let size = report.size;
        // Recompute the camera after detaching. Shortening the main stack
        // changes the framing and mustn't move the drop away from the mouse.
        let camera = spatial::bay_camera(bay, &self.orbit, size);
        let point = camera.bay_point(g.mx, g.my, size.height() * 0.5);
        let origin = craft
            .floating_instances(0.)
            .into_iter()
            .find(|v| v.index == index)
            .expect("detached group has a root");
        let center = point - vec3(origin.center());
        craft.position_floating(
            index,
            [center.x, center.y, center.z].map(|x| (100. * x).round() as i32),
        )?;
        Ok(Candidate {
            craft,
            index,
            report,
            lift: 0.,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    fn camera(e: &Editor) -> Camera {
        let i = test_input();
        spatial::bay_camera(
            rect(0., TOP, i.width, i.height - TOP - FOOT),
            &e.orbit,
            e.report.size,
        )
    }

    fn drag(e: &mut Editor, from: (f32, f32), to: (f32, f32), ctrl: bool) {
        let mut frame = Frame::default();
        for ((mx, my), pressed, released) in
            [(from, true, false), (to, false, false), (to, false, true)]
        {
            let mut input = Input {
                mx,
                my,
                pressed,
                released,
                down: !released,
                release_control: ctrl,
                ..test_input()
            };
            input.keys[crate::platform::CONTROL] = u8::from(ctrl);
            e.draw(&mut Canvas::new(&mut frame, &input), 0.);
            if pressed {
                assert!(e.grip.is_some(), "nothing picked at {from:?}");
            }
        }
    }

    #[test]
    fn parked_parent_and_children_follow_a_single_pick_and_undo() {
        let mut e = Editor::default();
        let c = e.craft.clone();
        let core = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Part::Core)
            .unwrap();
        let start = camera(&e).socket((core.depth + core.bottom()) * 0.5);
        let drop = (937., 315.);
        drag(&mut e, start, drop, false);
        let i = e.selected.unwrap();
        assert_eq!(e.craft.floating_part(i), Some(Part::Core));
        assert_eq!(e.craft.floating_count(), 3);
        assert_eq!(e.report.mass, 4960.);
        // After a camera orbit a child still selects the whole parked group.
        e.orbit.yaw = 0.;
        let group = e.craft.floating_instances(e.report.size.axial);
        let [x, y, z] = group
            .iter()
            .find(|v| v.part == Part::Booster && v.x > group[0].x)
            .unwrap()
            .center();
        let child = camera(&e).project(x, -y, z);
        let moved = (370., 400.);
        drag(&mut e, child, moved, false);
        assert_eq!(e.selected, Some(i));
        let parked = e.craft.clone();
        let [x, y, z] = e.craft.floating_instances(e.report.size.axial)[0].center();
        let p = camera(&e).project(x, -y, z);
        assert!((p.0 - moved.0).hypot(p.1 - moved.1) < 1.);
        let seam = camera(&e).socket(
            e.report
                .instances()
                .iter()
                .find(|v| v.part == Part::Main)
                .unwrap()
                .depth,
        );
        drag(&mut e, moved, seam, true);
        assert_eq!(e.craft, c);
        e.history(true);
        assert_eq!(e.craft, parked);
        e.history(false);
        assert_eq!(e.craft, c);
    }

    #[test]
    fn a_blocked_joint_does_not_park_and_a_catalogue_drop_discards() {
        let mut e = Editor::default();
        let pod = camera(&e).socket(2.1);
        let occupied = camera(&e).socket(7.35);
        drag(&mut e, pod, occupied, false);
        assert_eq!(e.craft, Craft::default());
        assert!(e.undo.is_empty());
        let parked = (375., 340.);
        drag(&mut e, pod, parked, false);
        assert_eq!(e.craft.floating_count(), 1);
        drag(&mut e, parked, (75., 195.), false);
        assert_eq!(e.craft, Craft::default().removed(0).unwrap());
        e.history(true);
        assert_eq!(e.craft.floating_count(), 1);
    }

    #[test]
    fn lone_root_can_move_twice_before_restarting_the_stack() {
        let mut e = Editor::default();
        let mut c = Craft::empty();
        c.insert(Part::Tank, 0).unwrap();
        e.replace(c.clone());
        let center = camera(&e).socket(Part::Tank.spec().height * 0.5);
        let left = (345., 274.);
        let right = (955., 301.);
        drag(&mut e, center, left, false);
        assert!(e.craft.is_empty() && e.report.stages().is_err());
        drag(&mut e, left, right, false);
        assert_eq!(e.craft.floating_count(), 1);
        assert_eq!(e.report.mass, 0.);
        let pad = camera(&e).socket(0.);
        drag(&mut e, right, pad, false);
        assert_eq!(e.craft, c);
    }

    #[test]
    fn a_parked_single_rail_can_retrofit_a_pair_via_ctrl() {
        let mut c = Craft::default();
        let rail = c.attach(Part::Radial, 6, 0, 0, 1).unwrap();
        let (parked, id) = c.parked(rail, [-900, 740, 250], 0).unwrap();
        let mut e = Editor::default();
        e.replace(parked);
        let project = |v: &Instance| {
            let [x, y, z] = v.center();
            camera(&e).project(x, -y, z)
        };
        let start = project(&e.craft.floating_instances(e.report.size.axial)[0]);
        let booster = project(
            e.report
                .instances()
                .iter()
                .find(|v| v.part == Part::Booster)
                .unwrap(),
        );
        drag(&mut e, start, booster, true);
        assert!(!e.craft.is_floating(id));
        let inserted = e.selected.unwrap();
        assert_eq!(e.craft.part(inserted), Some(Part::Radial));
        assert_eq!(e.craft.copies(inserted), 2);
        assert_eq!(e.report.mass, 30090.);
    }
}
