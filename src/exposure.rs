//! Axial face exposure for two neighbours in one column. Precompute
//! the adjacency and radii. Only off-center exposed shoulders need extra
//! force sites. A sealed stack keeps the common one-site-per-part path.
use super::{Flow, Loads, Readings, Site, Vec3, wave_drag};
use std::f64::consts::PI;

pub(super) const BASE_DRAG: f64 = 0.73;

#[derive(Clone, Copy, Debug)]
pub(super) struct Face {
    slot: usize,
    half: f64,
    radius: f64,
    disk: f64,
    cd: f64,
}
impl Face {
    pub fn new(slot: usize, height: f64, radius: f64, cd: f64) -> Self {
        Self {
            slot,
            half: 0.5 * height,
            radius,
            disk: PI * radius * radius,
            cd,
        }
    }
}
#[derive(Debug)]
pub(super) struct Seam(pub Face, pub Face);

/// Off-axis exposed centroid, relative to a member center. The axial
/// distance cancels in both the axial velocity and the pressure moment.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shoulder {
    pub slot: usize,
    offset: Vec3,
    area: f64,
    front: bool,
}

impl Shoulder {
    pub fn apply(
        &self,
        site: &Site,
        center: Vec3,
        flow: Flow,
        total: &mut Loads,
        parts: Option<&mut Readings<'_>>,
    ) {
        let arm = site.center - center + self.offset;
        let v = flow.velocity + flow.omega.cross(arm);
        let vn = v.dot(site.axis);
        if (vn > 0.) != self.front || vn == 0. {
            return;
        }
        let k = -0.5 * flow.density * self.area * wave_drag(v.len() * flow.inverse_sound);
        let force = site.axis * (k * vn * vn.abs());
        total.apply(arm, force);
        if let Some(out) = parts {
            out.sites[self.slot].apply(self.offset, force);
            out.watts[self.slot] -= force.dot(v);
        }
    }
}

/// Split the lens at the common chord. The first moments of the two
/// segments about their own centers are ±2h³/3, so they cancel. About
/// center A the overlap moment is just area(segment B) times B−A.
fn segments(a: Face, b: Face, d: f64) -> (f64, f64) {
    if d >= a.radius + b.radius {
        return (0., 0.);
    }
    if d <= (a.radius - b.radius).abs() {
        return if a.radius <= b.radius {
            (a.disk, 0.)
        } else {
            (0., b.disk)
        };
    }
    let x = (d * d + (a.radius - b.radius) * (a.radius + b.radius)) / (2. * d);
    let half = (a.radius * a.radius - x * x).max(0.).sqrt();
    let area = |r: f64, s: f64| r * r * (s / r).clamp(-1., 1.).acos() - s * half;
    (area(a.radius, x), area(b.radius, d - x))
}

impl Seam {
    pub fn update(&self, sites: &mut [Site], open: &mut Vec<Shoulder>) {
        let Self(a, b) = *self;
        let x = &sites[a.slot];
        let y = &sites[b.slot];
        let delta = (y.center - x.center) + x.axis * a.half + y.axis * b.half;
        let turn = y.axis - x.axis;
        let r = a.radius.min(b.radius);
        // A submillimetre compression or slip leaves a fitting sealed.
        // This also avoids lens trigonometry on aligned flexing columns.
        let (covered, ma, mb, offset) = if delta.dot(delta) + r * r * turn.dot(turn) < 1e-6 {
            (a.disk.min(b.disk), 0., 0., Vec3::ZERO)
        } else if x.axis.dot(y.axis) <= 0. {
            (0., 0., 0., Vec3::ZERO)
        } else {
            let mid = (x.axis + y.axis).normalized();
            let gap = -delta.dot(mid);
            let offset = delta + mid * gap;
            // A gap or tilt admits flow around the rim. The ratio of
            // exposed skirt to disk area is a gameplay approximation.
            let seal =
                (1. - 2. * ((gap.max(0.) + r * turn.len()) - 0.001).max(0.) / r).clamp(0., 1.);
            let (ca, cb) = segments(a, b, offset.len());
            (
                (seal * (ca + cb)).clamp(0., a.disk.min(b.disk)),
                seal * cb,
                seal * ca,
                offset,
            )
        };
        let mut set = |f: Face, first: Vec3, cd: f64, front: bool| {
            let area = f.disk - covered;
            if area < 1e-12 {
                return 0.;
            }
            if first.dot(first) < 1e-20 {
                return cd * area;
            }
            let axis = sites[f.slot].axis;
            let offset = (first - axis * first.dot(axis)) * area.recip();
            open.push(Shoulder {
                slot: f.slot,
                offset,
                area: cd * area,
                front,
            });
            0.
        };
        let aft = set(a, offset * (-ma), BASE_DRAG, false);
        let fore = set(b, offset * mb, b.cd, true);
        sites[a.slot].aft = aft;
        sites[b.slot].fore = fore;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        airframe::Airframe,
        craft::{Craft, Part},
        flight::Gear,
    };

    #[test]
    fn t07_shoulder_area_center_and_heat_follow_the_current_seam() {
        let mut craft = Craft::empty();
        for i in 0..2 {
            craft.insert(Part::TestTank, i).unwrap();
        }
        let report = craft.check();
        let stages = report.stages().unwrap();
        let mut a = Airframe::new(&report);
        let original = a.stacks[0].sites[1].center;
        let mut loads = [Loads::default(); 2];
        let mut watts = [0.; 2];
        let cd = Part::TestTank.spec().face_cd;
        // Unit disks at one radius of lateral separation have an
        // overlap lens with two 120-degree sectors, centered midway.
        let lens = 2. * PI / 3. - 3_f64.sqrt() / 2.;
        for (x, y, blocked) in [
            (0., 0., PI),
            (1., 0., lens),
            (2., 0., 0.),
            (0., -1., 0.),
            (0., 0., PI),
        ] {
            a.reposition(
                0,
                1,
                Part::TestTank,
                original + Vec3::new(x, y, 0.),
                Vec3::Y,
                Vec3::X,
            );
            a.refresh_exposure(0);
            let p = a.properties(&stages);
            for forward in [true, false] {
                let (slot, sign, k) = if forward {
                    (1, 1., cd)
                } else {
                    (0, -1., BASE_DRAG)
                };
                let flow = Flow {
                    density: 2.,
                    inverse_sound: 1. / 340.,
                    velocity: Vec3::Y * sign,
                    omega: Vec3::ZERO,
                    fins: Vec3::ZERO,
                };
                loads.fill(Loads::default());
                watts.fill(0.);
                let w = a.loads(
                    p,
                    Gear::Stowed,
                    flow,
                    Some(Readings {
                        sites: &mut loads,
                        watts: &mut watts,
                        stalled: &mut 0,
                    }),
                );
                let expected = (PI - blocked) * k;
                assert!((loads[slot].force.y + sign * expected).abs() < 1e-10);
                assert!((watts[slot] - expected).abs() < 1e-10);
                assert!((loads[slot].torque.z + 0.5 * blocked * x * k).abs() < 1e-10);
                // The union of two equal disks is symmetric about the
                // stack center even when the individual loads are not.
                assert!(
                    w.torque.len() < 1e-10
                        && (w.force.y.abs() - k * (2. * PI - blocked)).abs() < 1e-10
                );
            }
        }
    }
}
