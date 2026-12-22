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
        let t = layer.temperature;
        let ratio = t / 288.;
        let viscosity = 1.79e-5 * ratio * ratio.sqrt() * (288. + 110.) / (t + 110.);
        Some(AirData {
            density: layer.density,
            temperature: t,
            speed,
            pressure: 0.5 * layer.density * speed * speed,
            mach: speed * layer.inverse_sound(),
            reynolds_per_m: layer.density * speed / viscosity,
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
