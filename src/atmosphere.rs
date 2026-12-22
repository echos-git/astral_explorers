//! Vale's still, rotating atmosphere. These are authored game curves.
//! Sampling the environment is independent of vehicle shape and motion.
use super::{ATMOSPHERE, Body, Flight};

pub(super) fn air_density(height: f64) -> f64 {
    if height >= ATMOSPHERE {
        return 0.;
    }
    let h = height.max(0.);
    1.225 * (-h / 5500.).exp() * (1. - (h / ATMOSPHERE).powi(2)).powi(2)
}

#[derive(Clone, Copy)]
pub(super) struct Layer {
    pub density: f64,
    pub temperature: f64,
    sound: f64,
}

impl Layer {
    pub fn at(height: f64) -> Option<Self> {
        let density = air_density(height);
        if density <= 0. {
            return None;
        }
        let h = height.max(0.);
        let temperature = 288. - 0.006 * h.min(12000.) + 0.0015 * (h - 18000.).clamp(0., 26000.)
            - 0.003 * (h - 44000.).max(0.);
        Some(Self {
            density,
            temperature,
            sound: (1.4 * 287. * temperature).sqrt(),
        })
    }
    pub fn inverse_sound(self) -> f64 {
        self.sound.recip()
    }

    pub fn reynolds_per_m(self, speed: f64) -> f64 {
        let ratio = self.temperature / 288.;
        let viscosity = 1.79e-5 * ratio * ratio.sqrt() * (288. + 110.) / (self.temperature + 110.);
        self.density * speed / viscosity
    }
}

/// Local flight conditions at the center of mass. The force solver
/// additionally accounts for each physical site's velocity around it.
#[derive(Clone, Copy, Debug)]
pub struct AirData {
    pub density: f64,
    pub temperature: f64,
    pub speed: f64,
    pub mach: f64,
    /// Dynamic pressure in Pa.
    pub pressure: f64,
    /// Multiply by the local chord in metres to compare reference curves.
    pub reynolds_per_m: f64,
    /// Total off-axis angle in radians. Zero at rest, π when tail first.
    pub incidence: f64,
}
impl Flight {
    pub fn air_data(&self) -> Option<AirData> {
        if self.body != Body::Vale {
            return None;
        }
        let layer = Layer::at(self.center_altitude())?;
        let v = self.surface_velocity();
        let speed = v.len();
        let nose = self.attitude.basis.nose;
        let incidence = if speed < 1e-8 {
            0.
        } else {
            v.cross(nose).len().atan2(v.dot(nose))
        };
        Some(AirData {
            density: layer.density,
            temperature: layer.temperature,
            speed,
            pressure: 0.5 * layer.density * speed * speed,
            mach: speed * layer.inverse_sound(),
            reynolds_per_m: layer.reynolds_per_m(speed),
            incidence,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::Craft,
        flight::{VALE_RADIUS, Vec3},
    };
    #[test]
    fn t07_directional_top_grazes_and_brief_entries() {
        use crate::flight::{Arc, Boundary, Burn, Coast, Shell, State, VALE_MU};
        let f = Flight::try_new(&Craft::default()).unwrap();
        let props = f.airframe.properties(&f.stages);
        let sweep = f.sweep(props, None);
        let idle = Burn {
            immersed: None,
            air: f.attitude.air(&f.airframe, props, f.gear),
            direction: Vec3::ZERO,
            force: 0.,
            mass: f.mass(),
            flow: 0.,
        };
        let top = VALE_RADIUS + ATMOSPHERE;
        let speed = (VALE_MU / top).sqrt();
        let at = |v| Arc::new(Body::Vale, 0., Vec3::Y * top, v, None);
        assert!(at(Vec3::Y * -1.).in_air());
        assert!(!at(Vec3::Y).in_air());
        assert!(at(Vec3::X * (speed * 0.9)).in_air()); // apogee
        assert!(!at(Vec3::X * (speed * 1.1)).in_air()); // perigee
        let mut circular = at(Vec3::X * speed);
        for _ in 0..1000 {
            assert_eq!(
                circular
                    .advance_to(circular.time + 2., idle, 2., &sweep, None)
                    .unwrap(),
                None
            );
            assert!(!circular.in_air());
        }
        assert_eq!(circular.coast.unwrap().epoch, 0.);

        // Reflect an outbound ellipse across the line of apsides.
        // Positive e starts at periapsis. Negative e starts at apoapsis.
        for (e, offset, half) in [(0.8, 0., 1.), (0.8, -0.05, 1.), (-0.1, 0.0001, 0.1)] {
            let r = top + offset;
            let turn = Coast {
                epoch: 0.,
                mu: VALE_MU,
                initial: State {
                    r: Vec3::Y * r,
                    v: Vec3::X * (VALE_MU * (1. + e) / r).sqrt(),
                },
            };
            let p = turn.at(half).unwrap();
            let start = Arc::new(
                Body::Vale,
                0.,
                Vec3::new(-p.r.x, p.r.y, 0.),
                Vec3::new(p.v.x, -p.v.y, 0.),
                None,
            );
            assert_eq!(start.in_air(), e < 0.);
            let mut arc = start;
            let limit = half * 2.;
            let first = arc.advance_to(limit, idle, limit, &sweep, None).unwrap();
            if offset == 0. {
                assert_eq!(first, None);
                assert_eq!(arc.time, limit);
                assert_eq!(arc.coast.unwrap().epoch, 0.);
                continue;
            }
            // Independent elliptical time of flight from r=a(1-e cos E).
            let a = r / (1. - e);
            let anomaly = 2. * (-offset / (2. * e * a)).sqrt().asin();
            let span = (anomaly - e * anomaly.sin()) * (a.powi(3) / VALE_MU).sqrt();
            let shell = Some(Boundary::Radial(Shell::Air));
            assert_eq!(first, shell);
            assert_ne!(start.in_air(), arc.in_air());
            assert!((arc.time - half + span).abs() < 1e-7);
            let t1 = arc.time;
            assert_eq!(
                arc.advance_to(limit, idle, limit, &sweep, None).unwrap(),
                shell
            );
            assert_eq!(start.in_air(), arc.in_air());
            assert!((arc.time - half - span).abs() < 1e-7);
            eprintln!(
                "at {offset:+.4} m crossed at {t1:.9} s and {:.9} s (reference ±{span:.9} s)",
                arc.time
            );
            assert_eq!(
                arc.advance_to(limit, idle, limit, &sweep, None).unwrap(),
                None
            );
            assert_eq!(arc.time, limit);
        }
    }

    #[test]
    fn air_data_tracks_surface_velocity_and_stops_at_the_exosphere() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        assert!(f.air_data().unwrap().speed < 1e-7);
        let sea = Layer::at(0.).unwrap();
        assert!(sea.sound > 339. && sea.sound < 341.);
        let h = 12000.;
        let cold = Layer::at(h).unwrap();
        assert!(cold.sound < sea.sound);
        f.pos = Vec3::Y * (VALE_RADIUS + h);
        f.vel = f.body.surface_velocity(f.pos) + Vec3::X * cold.sound;
        let a = f.air_data().unwrap();
        assert!((a.mach - 1.).abs() < 1e-12);
        assert!((a.incidence - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!(
            a.reynolds_per_m > 1e6
                && (a.pressure - 0.5 * a.density * cold.sound * cold.sound).abs() < 1e-8
        );
        f.pos = Vec3::Y * (VALE_RADIUS + ATMOSPHERE);
        assert!(f.air_data().is_none());
    }
}
