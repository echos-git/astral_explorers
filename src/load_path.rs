//! Trace an alternate route through the actual sockets and member
//! centres. Leave socket colours visible inside the blue rings.
use super::*;
use astral_explorers::{
    craft::Group,
    flight::{AttachmentLoad, PartPose, PathLink, Vec3},
};

type Point = (f32, f32);

pub fn trace(
    g: &mut Canvas,
    selected: &AttachmentLoad,
    path: impl Iterator<Item = PathLink>,
    group: &Group,
    poses: &[PartPose],
    project: impl Fn(Vec3) -> Option<Point>,
) {
    let direct = PathLink {
        slots: selected.slots,
        socket: selected.socket,
    };
    for (link, color) in path.map(|p| (p, BLUE)).chain([(direct, GOLD)]) {
        let transforms = link
            .slots
            .map(|slot| poses.get(slot).copied().unwrap_or(PartPose::IDENTITY));
        let joint = (transforms[0].point(link.socket) + transforms[1].point(link.socket)) * 0.5;
        let Some((x, y)) = project(joint) else {
            continue;
        };
        for (slot, pose) in link.slots.into_iter().zip(transforms) {
            let [a, b, c] = group.instances[slot].center().map(f64::from);
            let Some(center) = project(pose.point(Vec3::new(a, b, c))) else {
                continue;
            };
            let dx = center.0 - x;
            let dy = center.1 - y;
            let length = (dx * dx + dy * dy).sqrt();
            if length > 10. {
                let end = (x + 10. * dx / length, y + 10. * dy / length);
                g.line(center, end, 4.5, INK);
                g.line(center, end, 2.2, color);
            }
        }
        if color == BLUE {
            g.ring(x, y, 10., 3.8, INK);
            g.ring(x, y, 10., 1.8, BLUE);
        }
    }
}
