//! Wet mass for the assembled vehicle and the thrust line on first ignition.
//! The pad can include hardware that separates on the first activation.
use super::*;
use astral_explorers::flight::Vec3;
use std::f32::consts::PI;

#[derive(Default)]
pub(super) struct Balance {
    mass: bool,
    thrust: bool,
    pub(super) loads: bool,
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

fn mass_center(report: &Report) -> Option<Vec3> {
    if report.mass <= 0. {
        return None;
    }
    let mut sum = Vec3::ZERO;
    let group = report.pad.as_ref().or_else(|| report.groups.last())?;
    for (slot, part) in group.instances.iter().enumerate() {
        let spec = part.part.spec();
        sum = sum + vector(part.center()) * (spec.dry + group.stage.propellant_mass(slot));
    }
    Some(sum * report.mass.recip())
}

fn thrust_line(report: &Report) -> Option<(Vec3, Vec3)> {
    let mut center = Vec3::ZERO;
    let mut direction = Vec3::ZERO;
    let group = report.groups.last()?;
    if group.stage.available_thrust() <= 0. {
        return None;
    }
    for (slot, part) in group.instances.iter().enumerate() {
        let force = group.stage.engine_output(slot, 1.);
        center = center + vector(part.center()) * force;
        direction = direction + vector(part.direction([0., 1., 0.])) * force;
    }
    Some((
        center * group.stage.thrust.recip(),
        direction * group.stage.thrust.recip(),
    ))
}

pub(super) fn mass_icon(g: &mut Canvas, (x, y): (f32, f32), r: f32) {
    g.circle(x, y, r + 2., BLACK);
    g.ring(x, y, r, 1.75, GOLD);
    for a in [0., PI] {
        let point = |t: f32| (x + r * t.cos(), y + r * t.sin());
        let mut prev = point(a);
        for i in 1..=12 {
            let next = point(a + PI * i as f32 / 24.);
            g.triangle((x, y), prev, next, GOLD);
            prev = next;
        }
    }
}
fn arrow(g: &mut Canvas, (x, y): (f32, f32), (u, v): (f32, f32), r: f32) {
    let (dx, dy) = (u - x, v - y);
    let length = dx.hypot(dy);
    if length > r {
        let (nx, ny) = (dx / length, dy / length);
        let point = |a: f32, b: f32| (u - nx * a - ny * b, v - ny * a + nx * b);
        g.line((x, y), point(3., 0.), 5., BLACK);
        g.line((x, y), point(3., 0.), 2.5, BLUE);
        g.triangle(
            (u, v),
            point(r * 1.5, r * 0.78),
            point(r * 1.5, -r * 0.78),
            BLUE,
        );
    }
    g.circle(x, y, r + 1.5, BLACK);
    g.ring(x, y, r, 2., BLUE);
    g.circle(x, y, r * 0.45, BLUE);
}
impl Balance {
    pub(super) fn bounds(h: f32) -> Rect {
        rect(LEFT + 10., h - FOOT - 60., 529., 46.)
    }
    pub(super) fn wind_button(h: f32) -> Rect {
        let r = Self::bounds(h);
        rect(r.x + 340., r.y + 7., 77., 32.)
    }
    pub(super) fn leg_button(h: f32) -> Rect {
        let r = Self::bounds(h);
        rect(r.x + 444., r.y + 7., 77., 32.)
    }
    pub(super) fn switches(&mut self, g: &mut Canvas, report: &Report) {
        let r = Self::bounds(g.h);
        panel(g, r);
        mass_icon(g, (r.x + 18., r.cy()), 7.);
        arrow(g, (r.x + 119., r.cy() + 6.), (r.x + 119., r.cy() - 10.), 5.);
        let a = rect(r.x + 32., r.y + 7., 71., 32.);
        let b = rect(r.x + 132., r.y + 7., 81., 32.);
        let c = rect(r.x + 234., r.y + 7., 78., 32.);
        g.line(
            (c.x - 11., c.cy() - 9.),
            (c.x - 11., c.cy() + 9.),
            3.,
            BLACK,
        );
        g.circle(c.x - 11., c.cy(), 7., BLACK);
        g.ring(c.x - 11., c.cy(), 5., 2., MINT);
        if g.hit(b'M') || g.clicked(a) {
            self.mass = !self.mass;
        }
        if g.hit(b'J') || g.clicked(b) {
            self.thrust = !self.thrust;
        }
        if g.hit(b'U') || g.clicked(c) {
            self.loads = !self.loads;
        }
        key(g, a, "M  Mass", self.mass);
        key(g, b, "J  Thrust", self.thrust);
        key(g, c, "U  Loads", self.loads);
        let wind = Self::wind_button(g.h);
        for (dy, pad) in [(-5., 3.), (0., 0.), (5., 3.)] {
            let x = wind.x - 14.;
            let y = wind.cy() + dy;
            g.line((x - 8. + pad, y), (x + 6., y), 2., BLUE);
        }
        key(g, wind, "N  Wind", false);
        let legs = Self::leg_button(g.h);
        super::legs::icon(g, legs.x - 14., legs.cy(), 8.);
        key(g, legs, "H  Legs", false);
        if !self.loads && (g.over(a) || g.over(b) || g.over(c) || g.over(wind) || g.over(legs)) {
            let hint = if g.over(legs) {
                "Check landing gear travel before and after staging"
            } else if g.over(wind) {
                "Test lift, drag and heating in the wind tunnel"
            } else if g.over(a) {
                "Wet center of mass"
            } else if g.over(c) {
                "Fitting and wall loads at ignition"
            } else if thrust_line(report).is_none() {
                "No thrust at ignition"
            } else {
                "Thrust at ignition"
            };
            g.rounded(rect(r.x, r.y - 27., r.w, 25.), 4., 0x0a141dee);
            g.center(r.cx(), r.y - 22., 12., WHITE, BOLD, hint);
        }
    }

    pub(super) fn markers(
        &self,
        g: &mut Canvas,
        camera: &spatial::Camera,
        report: &Report,
        lift: f32,
    ) {
        let point = |v: Vec3| camera.project(v.x as f32, -v.y as f32 - lift, v.z as f32);
        if self.thrust
            && let Some((center, axis)) = thrust_line(report)
        {
            let start = point(center);
            let end = point(center + axis * f64::from((report.size.height() * 0.42).max(2.)));
            arrow(g, start, end, 9.);
        }
        if self.mass
            && let Some(c) = mass_center(report)
        {
            mass_icon(g, point(c), 11.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Part, Pose};

    #[test]
    fn balance_uses_wet_mass_and_only_mounted_firing_engines() {
        assert!(mass_center(&Craft::empty().check()).is_none());
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        assert!(thrust_line(&c.check()).is_none());
        c.insert(Part::Main, 1).unwrap();
        c.set_pose(
            1,
            Pose {
                offset: [100, 0, 0],
                rotation: [0, 0, 90],
            },
        )
        .unwrap();
        let report = c.check();
        let p = mass_center(&report).unwrap();
        assert!((p.x - 800. / 16040.).abs() < 1e-7);
        let (center, axis) = thrust_line(&report).unwrap();
        assert!((center.x - 1.).abs() < 1e-7);
        assert!((axis + Vec3::X).len() < 1e-6);
        let mut drained = c.clone();
        drained
            .set_config(
                0,
                astral_explorers::craft::Config {
                    fuel: 0,
                    oxidizer: 0,
                    ..Default::default()
                },
            )
            .unwrap();
        let empty = drained.check();
        assert!((mass_center(&empty).unwrap().x - 800. / 1540.).abs() < 1e-7);
        assert!(thrust_line(&empty).is_none());
        let (copy, _) = c.duplicated(0, [100, 350, 500]).unwrap();
        assert_eq!(mass_center(&copy.check()), Some(p));
        assert!(thrust_line(&copy.insert_stage(1).unwrap().check()).is_none());
    }
}
