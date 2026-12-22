//! Local practice flights with a second, independently assembled craft.
use super::*;

/// Initial conditions only. Once placed, both vehicles are free to
/// drift, make contact or leave the vicinity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Approach {
    Formation,
    #[default]
    Closing,
    Impact,
}

impl Flight {
    /// The target slot is stable. After a fracture it follows the
    /// component containing the first surviving physical member.
    pub fn target(&self) -> Option<&Debris> {
        self.target.map(|slot| &self.debris[slot])
    }

    /// Start the usual 100 km orbit test opposite an unlit vehicle.
    /// Resolve both designs before firing the pilot's first stage.
    pub fn rendezvous_test(&mut self, design: &Craft, mode: Approach) -> Result<(), &'static str> {
        if self.status != Status::Pad {
            return Err("Start rendezvous from the assembly bay");
        }
        let other = Flight::try_new(design)?;
        let mut target = Debris::unfired(
            &other,
            rotation::Basis {
                nose: Vec3::X * -1.,
                right: Vec3::Y,
            },
        );
        let (hull, center) = self.geometry(self.airframe.properties(&self.stages));
        let reach = hull.radius(center) + target.radius();
        let distance = reach + if mode == Approach::Impact { 150. } else { 24. };
        self.orbit_test();
        let r = ORBIT_TEST_RADIUS;
        let speed = (VALE_MU / r).sqrt();
        match mode {
            Approach::Formation => {
                // Place the target ahead by a chord of the requested
                // length. The angular separation on this ring is fixed.
                let (s, c) = (2. * (distance / (2. * r)).asin()).sin_cos();
                target.pos = (Vec3::X * s + Vec3::Y * c) * r;
                target.vel = (Vec3::X * c - Vec3::Y * s) * speed;
            }
            Approach::Closing | Approach::Impact => {
                let closing = if mode == Approach::Impact { 25. } else { 1. };
                target.pos = Vec3::Y * r + Vec3::X * distance;
                target.vel = Vec3::X * (speed - closing);
            }
        }
        self.target = Some(self.debris.len());
        self.debris.push(target);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendezvous_retains_the_assembled_target_across_pilot_staging() {
        let pilot = Craft::decode("KSP6 0 AaEaBaDa").unwrap();
        let cut = Craft::decode("KSP6 1 AaEaBaDa;1,0,0,0,0,0,0,0;3,0,0,0,0,0,0,0").unwrap();
        let yard = Craft::decode(include_str!("../examples/weld-yard.craft")).unwrap();
        let welded = yard
            .with_welds(
                yard.weld_sites()
                    .into_iter()
                    .filter(|w| !w.blocked)
                    .map(|w| w.slots)
                    .collect(),
            )
            .unwrap();
        assert!(!welded.welds().is_empty());
        for design in [&Craft::default(), &cut, &welded] {
            let mut f = Flight::try_new(&pilot).unwrap();
            assert!(
                f.rendezvous_test(&Craft::empty(), Approach::Formation)
                    .is_err()
            );
            assert_eq!(f.status, Status::Pad);
            f.rendezvous_test(design, Approach::Formation).unwrap();
            let target = f.target().unwrap();
            let separation = (target.pos - f.pos).len();
            let n = design.count();
            eprintln!(
                "coast {n} links {} gap {separation} wet mass {} expected {}",
                target.attachment_loads().count(),
                target.mass(),
                design.check().mass
            );
            assert_eq!(target.instances().len(), n);
            assert!((target.mass() - design.check().mass).abs() < 1e-8);
            assert_eq!(
                target.attachment_loads().count(),
                n - 1 + design.welds().len()
            );
            assert!((0..n).all(|id| target.engine_output(id) == 0.));
            f.time_warp_to(180., 50.);
            assert_eq!(f.time, 180.);
            assert!(((f.target().unwrap().pos - f.pos).len() - separation).abs() < 1e-6);
            assert_eq!(f.collision_count, 0);
            let before = f.target().unwrap().pos;
            assert!(f.stage());
            assert!(f.debris.len() > 1);
            assert_eq!(f.target().unwrap().pos, before);
            f.step(CONTROL_DT);
            assert!(f.time > 180.);
            assert_eq!(f.target().unwrap().instances().len(), n);
            assert_eq!(f.target().unwrap().time, f.time);
        }
    }

    #[test]
    fn rendezvous_contacts_advance_both_frames() {
        let pilot = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let target = Craft::decode("KSP6 0 AaBaDa").unwrap();
        for mode in [Approach::Closing, Approach::Impact] {
            let mut f = Flight::try_new(&pilot).unwrap();
            f.rendezvous_test(&target, mode).unwrap();
            let relative = (f.vel - f.target().unwrap().vel).len();
            let mut direct = f.clone();
            direct.time_warp_to(60., 10.);
            eprintln!("seek {:?} at {} {:?}", mode, direct.time, direct.encounters);
            assert!(!direct.encounters.limited);
            assert!(direct.encounters.trials < 16);
            assert!(direct.last_collision.is_some());
            for tick in 1..=360 {
                let end = tick as f64 / 6.;
                f.time_warp_to(end, 10.);
                if f.last_collision.is_some() {
                    break;
                }
                assert_eq!(f.time, end, "{:?}", f.encounters);
            }
            eprintln!(
                "{mode:?} t={} {:?} {:?}",
                f.time, f.last_collision, f.encounters
            );
            let hit = f.last_collision.unwrap();
            assert!((direct.time - hit.time).abs() < 1e-6);
            assert!(
                (direct.last_collision.unwrap().closing_speed - hit.closing_speed).abs() < 1e-6
            );
            assert_eq!(hit.bodies, [0, 1]);
            assert_eq!(f.time, hit.time);
            assert_eq!(f.target().unwrap().time, f.time);
            assert!((hit.closing_speed - relative).abs() < 0.1);
            let at = f.target().unwrap().pos;
            for _ in 0..120 {
                let start = f.time;
                f.step(CONTROL_DT);
                assert!(f.time > start, "{:?} at {start} {:?}", mode, f.encounters);
                assert!(f.debris().iter().all(|b| b.time == f.time));
            }
            eprintln!(
                "{mode:?} advanced to {} parts retained {} pieces {} impacts {}",
                f.time,
                f.target().unwrap().instances().len(),
                f.debris.len(),
                f.collision_count
            );
            let struck = f.target().unwrap();
            assert_eq!(f.collision_count, 1);
            assert_eq!(f.status, Status::Flying);
            for wear in [f.impact_damage()[0], struck.impact_damage()[0]] {
                if mode == Approach::Closing {
                    assert_eq!(wear, 0);
                } else {
                    assert!((1..100).contains(&wear));
                }
            }
            assert!((f.target().unwrap().pos - at).len() > 4000.);
        }

        // The same close approach can be avoided with a lateral pulse
        // issued after the intercept solver has cached the approach.
        let mut f = Flight::try_new(&pilot).unwrap();
        f.rendezvous_test(&target, Approach::Closing).unwrap();
        f.time_warp_to(1., 10.);
        f.time_warp_to(2., 10.);
        assert_eq!(f.encounters.cache_hits, 1);
        let wet = f.mass();
        f.translate(Vec3::Z);
        f.step_to(3.);
        assert!(f.mass() < wet && f.under_thrust());
        assert_eq!(f.encounters.cache_hits, 0);
        f.translate(Vec3::ZERO);
        f.step_to(4.);
        assert!(!f.under_thrust());
        assert_eq!(f.coast_epoch(), Some(3.));
        f.time_warp_to(60., 10.);
        eprintln!("avoid {} z {} {:?}", f.time, f.pos.z, f.encounters);
        assert_eq!(f.time, 60.);
        assert!(f.pos.z.abs() > 20.);
        assert_eq!(f.collision_count, 0);
    }
}
