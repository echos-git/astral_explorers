//! Assembly-time travel of all gear rings in one stage layout.
//! Use the same convex members and relative hinge motion as flight.
//! A symmetry copy has its own slot even when it shares an edit ID.
use super::{Gear, LINK_ACCELERATION, LINK_SPEED, SECONDS, SWING_RADIUS};
use crate::{
    craft::Group,
    encounter::{self, Sweep},
    flight::{
        Vec3,
        contact::{Hull, Solid},
    },
};

#[derive(Debug, Clone, Copy)]
pub struct Clearance {
    pub rings: usize,
    pub travel: Travel,
}

#[derive(Debug, Clone, Copy)]
pub enum Travel {
    Clear,
    /// First touch, relative to the craft's origin, in local metres.
    Contact {
        seconds: f64,
        slots: [usize; 2],
        point: Vec3,
    },
    /// The solver only certified the prefix. Never show this as clear.
    Unresolved {
        seconds: f64,
        slots: [usize; 2],
    },
}

impl Travel {
    pub fn until(self) -> f64 {
        match self {
            Self::Clear => SECONDS,
            Self::Contact { seconds, .. } | Self::Unresolved { seconds, .. } => seconds,
        }
    }
}

impl Gear {
    /// Free travel from stowed for inspection. The vehicle's command,
    /// damage and brake state are independent of the preview.
    pub fn preview(seconds: f64) -> Self {
        if seconds > 0. {
            Self::Stowed.reverse().after(seconds.min(SECONDS))
        } else {
            Self::Stowed
        }
    }
}

impl Clearance {
    /// Return None when this layout has no landing gear.
    pub fn check(group: &Group) -> Option<Self> {
        let rings = group.instances.iter().filter(|v| v.part.gear()).count();
        if rings == 0 {
            return None;
        }
        let hull = Hull::new(&group.instances);
        Some(Self {
            rings,
            travel: trace(&hull),
        })
    }
}

fn trace(hull: &Hull) -> Travel {
    let mut first = Travel::Clear;
    for (i, a) in hull.solids().iter().enumerate() {
        if !a.leg() {
            continue;
        }
        let origin = hull.member(a.slot).1;
        for (j, b) in hull.solids().iter().enumerate() {
            // The strut, bearing and shoe are one mechanism. Other
            // moving rings need only one simultaneous pair query.
            if a.slot == b.slot || (b.leg() && j < i) {
                continue;
            }
            let (center, radius) = if b.leg() {
                (hull.member(b.slot).1, SWING_RADIUS)
            } else {
                b.piece.bounds()
            };
            let delta = center - origin;
            if delta.dot(delta) > (radius + SWING_RADIUS).powi(2) {
                continue;
            }
            if let Some(event) = pair(hull, a, b, first.until()) {
                first = event;
                if first.until() == 0. {
                    return first;
                }
            }
        }
    }
    first
}

fn pair(hull: &Hull, a: &Solid, b: &Solid, until: f64) -> Option<Travel> {
    let slots = [a.slot, b.slot];
    let count = if b.leg() { 2. } else { 1. };
    let mut start = 0.;
    // A full stroke spans 144 flight ticks. For a nearly parallel
    // face the first search can exhaust its plane budget. Continue
    // from its certified frontier, without a blind forward step.
    for _ in 0..8 {
        let hit = encounter::articulated(
            Vec3::ZERO,
            Vec3::ZERO,
            until - start,
            count * LINK_SPEED,
            count * LINK_ACCELERATION,
            |dt| {
                let gear = Gear::preview(start + dt);
                [hull.member_piece(a, gear), hull.member_piece(b, gear)]
            },
        );
        match hit {
            Sweep::Clear => return None,
            Sweep::Hit(h) => {
                return Some(Travel::Contact {
                    seconds: start + h.time,
                    slots,
                    point: h.arm_a,
                });
            }
            Sweep::Unresolved(dt) if start + dt > start => start += dt,
            Sweep::Unresolved(_) => break,
        }
    }
    Some(Travel::Unresolved {
        seconds: start,
        slots,
    })
}

#[test]
fn t02_tank_in_the_middle_of_the_swing_clears_after_staging() {
    use crate::craft::{Craft, Pose};
    // A tank on a radial separator. The closest wall is 3.465 m
    // from the axis. Both the stowed shoe and the deployed shoe
    // (outer edge at 3.18 m) clear it. The sweep reaches the top face.
    let mut c = Craft::decode("KSP6 0 AaCaBaDa 2,45,0,1,1,0,Ba").unwrap();
    let moved = |z| Pose {
        offset: [0, 0, z],
        ..Pose::default()
    };
    c.set_pose(5, moved(180)).unwrap();
    let r = c.check();
    let read = |g: &Group| Clearance::check(g).unwrap().travel;
    let Travel::Contact {
        seconds,
        slots,
        point,
    } = read(&r.groups[1])
    else {
        panic!("missed the top of the tank")
    };
    assert_eq!(slots, [1, 5]);
    assert!((seconds - 1.41085231).abs() < 1e-6);
    assert!((point.y + 3.9).abs() < 1e-6);
    assert!((Gear::preview(seconds).pose().depth + 0.14 - 0.65).abs() < 1e-6);
    assert!(matches!(read(&r.groups[0]), Travel::Clear));
    c.set_pose(5, moved(310)).unwrap();
    assert!(matches!(read(&c.check().groups[1]), Travel::Clear));
}
