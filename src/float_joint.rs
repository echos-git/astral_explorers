//! Calm water and jointed hardware share the same impulse solve.
//! The displacement result is pure until a trial duration is accepted.
use super::{BodyId, Mechanism, Motion, Rigid, Vec3};
use crate::encounter::displacement::{Cell, Flow, Water};

#[derive(Clone, Copy, Debug)]
pub struct FloatId(usize);

#[derive(Clone, Copy, Debug, Default)]
pub struct WaterReading {
    /// Displaced volume at the start of the last accepted interval.
    pub volume: f64,
    pub impulse: Vec3,
    pub angular_impulse: Vec3,
    /// Work removed by drag and work done by buoyancy, measured with
    /// the same mean velocities as motors and spring dampers.
    pub drag_joules: f64,
    pub buoyancy_joules: f64,
}

#[derive(Clone, Copy, Default)]
struct Sample {
    volume: f64,
    force: Vec3,
    torque: Vec3,
    drag_force: Vec3,
    drag_torque: Vec3,
}

#[derive(Clone)]
pub(super) struct Wetted {
    body: usize,
    cells: Box<[Cell]>,
    water: Water,
    sample: Sample,
    pub(super) reading: WaterReading,
}

impl Mechanism {
    /// Register all nonoverlapping closed volumes on one moving body.
    /// Cells are body-relative. Water is fixed in the parent frame.
    pub fn immerse(
        &mut self,
        body: BodyId,
        water: Water,
        cells: impl Into<Box<[Cell]>>,
    ) -> FloatId {
        let cells = cells.into();
        assert!(self.body(body).mass.is_some() && !cells.is_empty());
        assert!(self.floats.iter().all(|f| f.body != body.0));
        let id = FloatId(self.floats.len());
        self.floats.push(Wetted {
            body: body.0,
            water,
            cells,
            sample: Sample::default(),
            reading: WaterReading::default(),
        });
        id
    }
    pub fn water(&self, id: FloatId) -> WaterReading {
        self.floats[id.0].reading
    }
}

impl Wetted {
    pub fn reset(&mut self) {
        self.reading = WaterReading::default();
    }
    pub fn sample(&mut self, bodies: &[Rigid], gravity: Vec3) -> f64 {
        let body = &bodies[self.body];
        let mass = body.mass.unwrap();
        let inv_i = mass.inertia.inverse.norm_bound();
        let local = |r| body.basis.local(r);
        let water = self.water.local(body.center(), local);
        let flow = Flow {
            center: Vec3::ZERO,
            velocity: local(body.velocity),
            spin: local(body.spin),
        };
        let mut sample = Sample::default();
        let mut rate = 0.;
        for cell in &self.cells {
            let load = water.load(cell, flow, gravity.len());
            rate += load.rate(1. / mass.kg, inv_i);
            sample.force = sample.force + load.force;
            sample.torque = sample.torque + load.torque;
            sample.drag_force = sample.drag_force + load.drag_force;
            sample.drag_torque = sample.drag_torque + load.drag_torque;
            sample.volume += load.volume;
        }
        sample.force = body.direction(sample.force);
        sample.torque = body.direction(sample.torque);
        sample.drag_force = body.direction(sample.drag_force);
        sample.drag_torque = body.direction(sample.drag_torque);
        self.sample = sample;
        if rate > 0. {
            0.25 / rate
        } else {
            f64::INFINITY
        }
    }
    pub fn push(&self, motion: &mut [Motion], h: f64) {
        let m = &mut motion[self.body];
        m.vel = m.vel + self.sample.force * (h * m.inv_mass);
        m.spin = m.spin + m.inv_i.apply(self.sample.torque) * h;
    }
    pub fn commit(&mut self, h: f64, bodies: &[Rigid], motion: &[Motion]) {
        let b = &bodies[self.body];
        let m = &motion[self.body];
        let v = (b.velocity + m.vel) * 0.5;
        let w = (b.spin + m.spin) * 0.5;
        let drag = self.sample.drag_force.dot(v) + self.sample.drag_torque.dot(w);
        let r = &mut self.reading;
        r.volume = self.sample.volume;
        r.impulse = r.impulse + self.sample.force * h;
        r.angular_impulse = r.angular_impulse + self.sample.torque * h;
        r.drag_joules -= drag * h;
        r.buoyancy_joules += (self.sample.force.dot(v) + self.sample.torque.dot(w) - drag) * h;
    }
}

#[cfg(test)]
mod tests {
    use super::super::JointKind;
    use super::*;
    use crate::encounter::{Piece, displacement::Plane};

    #[test]
    fn t07_water_settles_then_clears_the_surface() {
        let up = Vec3::Y;
        let water = Water::new(Plane::new(up, 0.), None, 1000.);
        let gravity = up * -9.81;
        let mut rig = Mechanism::default();
        let size = Vec3::new(2., 1., 1.);
        let car = rig.insert(Rigid::block(up * -0.15, size, 1000.));
        let cell = Piece::cuboid(up * 0.2, Vec3::X, up, size * 0.5);
        let id = rig.immerse(car, water, [Cell::new(cell).unwrap()]);
        let mut loss = 0.;
        let mut work = 0.;
        let h = 1. / 240.;
        for _ in 0..12 * 240 {
            let v0 = rig.body(car).velocity();
            rig.step(h, gravity).unwrap();
            let wet = rig.water(id);
            loss += wet.drag_joules;
            work += wet.buoyancy_joules + gravity.dot(v0 + rig.body(car).velocity()) * (500. * h);
        }
        let b = rig.body(car);
        let wet = rig.water(id);
        eprintln!(
            "12s  y={:.7} m  v={:.7} m/s  volume={:.7} m³  loss={loss:.5} J  residual={:.3e} J",
            b.center().y,
            b.velocity().len(),
            wet.volume,
            work - loss - b.energy()
        );
        assert!((b.center().y + 0.2).abs() < 0.0002 && b.velocity().len() < 0.001);
        assert!((wet.volume - 1.).abs() < 0.0004);
        assert!(loss > 0. && (work - loss - b.energy()).abs() < 1e-8);

        rig.bodies[car.0].velocity = up * 12.;
        rig.step(0.15, gravity).unwrap();
        assert!(rig.body(car).center().y > 0.3 && rig.water(id).volume == 0.);
        let v = rig.body(car).velocity();
        rig.step(h, gravity).unwrap();
        let dry = rig.water(id);
        assert!(dry.impulse.len() == 0. && dry.drag_joules == 0.);
        assert!((rig.body(car).velocity() - v - gravity * h).len() < 1e-11);
    }

    // Independent scalar reference. The guide locks rotation, so use
    // vertical drop as the independent variable and solve for kinetic
    // energy and elapsed time up to the first corner touching the bed.
    // No geometry, time integration or impulse code from the solver.
    fn ramp_reference() -> (f64, f64, f64) {
        let speed = 208_f64.sqrt(); // (12, -8) m/s
        let (dx, dy) = (12. / speed, 8. / speed);
        let area = 0.02 * dx + 0.04 * dy;
        let g = 9.81;
        // 8 kg, starting with 832 J. Dry fall to first immersion,
        // then 0.1 m of partial wetting. Full displacement is 4 kg.
        let mut energy: f64 = 832. + 8. * g;
        let mut time = ((energy / 4.).sqrt() - speed) / (dy * g);
        let power_per_drop = |h: f64, e: f64| {
            let fraction = (10. * (h - 1.)).min(1.);
            let u = (e / 4.).sqrt();
            let drag = (410. * area * u + 4.6) * u * fraction;
            g * (8. - 4. * fraction) - drag / dy
        };
        let stop = (1.75 - 0.25 * 0.1) * 8. / 11.;
        for (a, b) in [(1., 1.1), (1.1, stop)] {
            let dh = (b - a) / 4096.;
            for j in 0..4096 {
                let h = a + j as f64 * dh;
                let mid = energy + 0.5 * dh * power_per_drop(h, energy);
                energy += dh * power_per_drop(h + 0.5 * dh, mid);
                time += dh / (dy * (mid / 4.).sqrt());
            }
        }
        let loss = 832. + g * (8. * stop - 4. * (stop - 1.05)) - energy;
        // Inelastic impact followed by support until 0.5 s. The guide
        // can supply no impulse along its own axis.
        let normal = (0.25 * dx + dy) / 1.0625_f64.sqrt();
        let impulse = (8. * (energy / 4.).sqrt() + 4. * g * dy * (0.5 - time)) / normal;
        (time, loss, impulse)
    }

    #[test]
    fn t07_water_guide_on_a_wet_ramp() {
        let up = Vec3::Y;
        let gravity = up * -9.81;
        let surface = Plane::new(up, 0.);
        let n = Vec3::new(-0.25, 1., 0.).normalized();
        let bed = Plane::new(n, -0.75 * n.y);
        let water = Water::new(surface, Some(bed), 1000.);
        let v = Vec3::new(12., -8., 0.);
        assert_eq!(water.entry(up, v), Some(0.125));
        assert!((bed.crossing(up, v).unwrap() - 1.75 / 11.).abs() < 1e-12);
        assert_eq!(water.entry(up + Vec3::X * 3., v), None);
        assert_eq!(water.entry(Vec3::Y * 1e-6, Vec3::X * 2000.), None);
        assert_eq!(water.entry(Vec3::Y * (-1.), up * 1000.), None);

        // A guided mass must still reach the ramp while submerged.
        // Compare work and normal impulse independently under refinement.
        let pass = |hz: usize| {
            let mut rig = Mechanism::default();
            let at = up * 1.05;
            let half = Vec3::new(0.1, 0.05, 0.1);
            let car = rig.insert(Rigid::block(at, half * 2., 8.).moving(v, Vec3::ZERO));
            let support = rig.insert(Rigid::fixed(Vec3::ZERO));
            let slider = rig.connect([support, car], JointKind::Slider, at, v, 0.);
            let tangent = Vec3::new(1., 0.25, 0.).normalized();
            let ramp = Piece::cuboid(up * (-0.75) - n * 0.2, tangent, n, Vec3::new(8., 0.2, 2.));
            let hull = Piece::cuboid(Vec3::ZERO, Vec3::X, up, half);
            let touch = rig.collide([support, car], [ramp, hull], 0.);
            let fluid = rig.immerse(car, water, [Cell::new(hull).unwrap()]);
            let mut work = 0.;
            let mut impulse = 0.;
            let mut first = 0;
            for i in 1..=hz / 2 {
                rig.step(1. / hz as f64, gravity).unwrap();
                let wet = rig.water(fluid);
                let contact = rig.contact(touch);
                work += wet.drag_joules;
                impulse += n.dot(contact.impulse);
                if contact.touching {
                    if first == 0 {
                        first = i;
                    }
                    assert!(wet.volume > 0.00399 && wet.impulse.y > 0.);
                }
                assert!(contact.penetration < 0.0002);
                assert!(rig.reading(slider).error < 0.0002);
            }
            let velocity = rig.body(car).velocity();
            eprintln!(
                "{hz} Hz  work {work:.5} J  ramp {impulse:.5} N s  first {:.6} s  end {velocity:?}",
                first as f64 / hz as f64
            );
            assert!(first > 0 && work > 0. && impulse > 0. && velocity.len() < 0.001);
            (first as f64 / hz as f64, work, impulse)
        };
        let (time, loss, reaction) = ramp_reference();
        eprintln!("reference {time:.9} s, {loss:.6} J, {reaction:.6} N s");
        for hz in [240, 480, 960, 1920, 3840, 7680] {
            let (first, work, impulse) = pass(hz);
            let dt = 1. / hz as f64;
            assert!((first - time).abs() <= dt);
            // First-order error envelope. Partial wetting need not
            // align with a step, so individual errors may oscillate.
            assert!((work / loss - 1.).abs() < 0.5 * dt);
            assert!((impulse / reaction - 1.).abs() < 0.5 * dt);
        }
    }
}
