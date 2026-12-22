//! Immutable part definitions. Only the dense, one-based handle travels with a
//! craft. Save codes are resolved at the file boundary, never during physics.
use std::num::NonZeroU16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Part(NonZeroU16);

/// Reusable socket and geometry templates shared by contact and both renderers.
#[derive(Clone, Copy, Debug)]
pub enum Profile {
    Module { radial: bool },
    Pod,
    Tank { banded: bool },
    Legs,
    Engine { cluster: bool },
    Separator,
    Adapter { top_width: f32 },
    Rail,
    Booster,
    Jet,
}
use Profile::*;

// Keep geometry, mass and attachment data together in the first 64 bytes.
// Strings and load coefficients are primarily used by UI or at launch.
#[repr(C)]
pub struct Spec {
    pub dry: f64,
    pub fuel: f64,
    pub thrust: f64,
    pub isp: f64,
    pub height: f32,
    pub width: f32,
    pub profile: Profile,
    pub wall_offset_cm: i16,
    pub code: u16,
    stageable: bool,
    pub solid: bool,
    pub fins: bool,
    pub crush_depth: f32,
    /// Multiplier on the elastic compliance of this member's shell.
    pub flex: f32,
    pub impact: f64,
    pub heat_limit: f64,
    pub face_cd: f64,
    pub side_cd: f64,
    /// Seats, electric charge (EC), EC/s rates, wheel authority (N m) and wall depth (m).
    pub chute_area: f64,
    pub deploy_altitude: f64,
    pub min_pressure: f64,
    pub crew: u16,
    pub probe: bool,
    pub cabin: bool,
    /// Local Z span in metres. The jet socket rotates this axis along the stack.
    pub mount_depth: f32,
    pub charge: f64,
    pub capacity: f64,
    pub drain: f64,
    pub solar: f64,
    pub generator: f64,
    pub alternator: f64,
    pub torque: f64,
    pub roll_torque: f64,
    pub wheel_drain: f64,
    pub model: &'static str,
    pub label: &'static str,
    pub title: &'static str,
    pub kind: &'static str,
    /// Optional alternate display names in liquid and solid modes.
    pub booster_titles: Option<&'static [&'static str; 2]>,
}

impl Spec {
    const DEFAULT: Self = Self {
        chute_area: 0.,
        deploy_altitude: 0.,
        min_pressure: 0.,
        crew: 0,
        probe: false,
        cabin: false,
        mount_depth: 0.,
        charge: 0.,
        capacity: 0.,
        drain: 0.,
        solar: 0.,
        generator: 0.,
        alternator: 0.,
        torque: 0.,
        roll_torque: 0.,
        wheel_drain: 0.,
        model: "",
        code: 0,
        stageable: false,
        solid: false,
        booster_titles: None,
        label: "",
        title: "",
        kind: "",
        profile: Separator,
        dry: 0.,
        fuel: 0.,
        thrust: 0.,
        isp: 0.,
        height: 0.,
        width: 0.,
        wall_offset_cm: 0,
        fins: false,
        crush_depth: 0.,
        flex: 1.,
        impact: 0.,
        heat_limit: 1100.,
        face_cd: 0.82,
        side_cd: 0.45,
    };

    // Check authored data once at compile time, including the bounds assumed
    // by the procedural meshes and their matching collision envelopes.
    const fn checked(mut self) -> Self {
        assert!(!self.label.is_empty() && !self.title.is_empty() && !self.kind.is_empty());
        assert!(self.dry.is_finite() && self.dry > 0.);
        assert!(self.impact.is_finite() && self.impact > 0.);
        assert!(self.flex.is_finite() && self.flex > 0.);
        assert!(self.heat_limit.is_finite() && self.heat_limit > 288.);
        assert!(self.face_cd.is_finite() && self.face_cd >= 0.);
        assert!(self.side_cd.is_finite() && self.side_cd >= 0.);
        assert!(self.width.is_finite() && self.width > 0.);
        assert!(self.height.is_finite() && self.height > 0.);
        let local = !self.model.is_empty();
        if matches!(self.profile, Tank { .. })
            || matches!(self.profile, Booster) && (!local || self.solid || self.fuel != 0.)
        {
            assert!(self.fuel.is_finite() && self.fuel > 0.);
        } else {
            assert!(self.fuel == 0.);
        }
        if matches!(self.profile, Engine { .. } | Booster | Jet) {
            assert!(self.thrust.is_finite() && self.thrust > 0.);
            assert!(self.isp.is_finite() && self.isp > 0.);
            let base = if local {
                0.
            } else if matches!(self.profile, Jet) {
                0.2
            } else {
                0.51
            };
            assert!(self.crush_depth >= 0. && self.crush_depth < self.height - base);
        } else {
            assert!(self.thrust == 0. && self.isp == 0. && self.crush_depth == 0.);
        }
        assert!(self.wall_offset_cm == 0 || matches!(self.profile, Tank { .. }));
        assert!(!self.fins || matches!(self.profile, Engine { cluster: true }));
        assert!(!(self.solid || self.booster_titles.is_some()) || matches!(self.profile, Booster));
        assert!(self.charge >= 0. && self.charge <= self.capacity);
        assert!(self.alternator == 0. || self.thrust > 0.);
        assert!(
            self.drain >= 0. && self.solar >= 0. && self.generator >= 0. && self.alternator >= 0.
        );
        assert!(self.wheel_drain >= 0. && self.torque >= 0. && self.roll_torque >= 0.);
        assert!((self.torque > 0.) == (self.wheel_drain > 0.));
        if self.roll_torque == 0. {
            self.roll_torque = self.torque;
        }
        assert!(self.mount_depth >= 0.);
        assert!(
            self.mount_depth == 0.
                || matches!(
                    self.profile,
                    Module { radial: true } | Rail | Jet | Booster | Tank { .. }
                )
        );
        if self.mount_depth == 0. {
            self.mount_depth = if matches!(self.profile, Rail) {
                super::RAIL_DEPTH
            } else {
                self.width
            };
        }
        assert!(!self.probe || self.crew == 0);
        assert!(!self.cabin || self.crew > 0);
        match self.profile {
            // Local meshes supply their own measured bounds. The shapes
            // below have fixed dimensions only for procedural stock meshes.
            Module { .. }
            | Booster
            | Jet
            | Engine { cluster: false }
            | Rail
            | Separator
            | Tank { .. }
                if local =>
            {
                assert!(self.height >= 0.05 && self.height <= 650.);
                assert!(self.width >= 0.05 && self.width <= 650.);
                assert!(self.mount_depth >= 0.05 && self.mount_depth <= 650.);
            }
            Module { .. } => assert!(self.height <= 650.),
            Pod => assert!(self.height == 3.25 && self.width == 2.65),
            Legs => assert!(self.height == 0.65 && self.width == 2.65),
            Booster => {
                assert!(self.height == 6.86 && self.width == 1.42);
                assert!(self.crush_depth < 0.90);
            }
            Tank { .. } => {
                // Leave room for the VAB's cm offsets and tank fittings.
                assert!(self.height >= 0.5 && self.height <= 650. && self.width > 0.14);
                assert!((self.wall_offset_cm as f32).abs() <= self.height * 50. - 5.);
            }
            Engine { cluster } => {
                assert!(self.width >= if cluster { 2.55 } else { 1.56 });
                assert!(!self.fins || self.height >= 1.82 && self.width == 3.4);
            }
            Separator => assert!(self.height >= 0.32 && self.width > 0.08),
            Adapter { top_width } => {
                assert!(self.height > 0.24 && top_width > 0. && top_width <= self.width);
            }
            Rail => assert!(self.height >= 1. && self.width >= 0.44),
            Jet => assert!(self.height == 0.52 && self.width == 0.52),
        }
        assert!(self.chute_area >= 0. && self.deploy_altitude >= 0. && self.min_pressure >= 0.);
        assert!(
            self.chute_area == 0.
                || self.deploy_altitude > 0. && matches!(self.profile, Module { .. })
        );
        self.stageable = self.chute_area > 0.
            || matches!(
                self.profile,
                Engine { .. } | Booster | Jet | Rail | Separator
            );
        self
    }
}

macro_rules! catalog {
    ($($(#[$attr:meta])* $name:ident ($code:literal) {
        profile: $profile:expr, $($field:ident: $value:expr,)*
    })+) => {
        static SPECS: &[Spec] = &[$(
            $(#[$attr])*
            Spec { code: $code, profile: $profile, $($field: $value,)* ..Spec::DEFAULT }.checked(),
        )+];

        // Names are conveniences for presets, historical migrations and tests.
        // Catalogue traversal and gameplay never need a list of these names.
        #[allow(non_upper_case_globals)]
        impl Part {
            $($(#[$attr])* pub const $name: Self = Self::from_code($code).unwrap();)+
        }
        #[allow(non_upper_case_globals)]
        pub mod stock {
            use super::Part;
            $($(#[$attr])* pub const $name: Part = Part::$name;)+
        }
    };
}
include!(concat!(env!("OUT_DIR"), "/parts.rs"));

pub static PARTS: [Part; SPECS.len()] = {
    assert!(SPECS.len() <= u16::MAX as usize);
    let mut parts = [Part(NonZeroU16::MIN); SPECS.len()];
    let mut i = 0;
    while i < parts.len() {
        parts[i] = Part(NonZeroU16::new((i + 1) as u16).unwrap());
        i += 1;
    }
    parts
};

static BY_CODE: [Option<Part>; 65536] = {
    let mut slots = [None; 65536];
    let mut i = 0;
    while i < SPECS.len() {
        let code = SPECS[i].code as usize;
        assert!(slots[code].is_none(), "duplicate part code");
        slots[code] = Some(PARTS[i]);
        i += 1;
    }
    slots
};

impl Part {
    pub const fn from_code(code: u16) -> Option<Self> {
        BY_CODE[code as usize]
    }

    #[inline]
    pub const fn spec(self) -> &'static Spec {
        &SPECS[self.0.get() as usize - 1]
    }

    pub fn motor(self) -> bool {
        matches!(self.spec().profile, Engine { .. })
    }
    pub fn crush_depth(self) -> f32 {
        self.spec().crush_depth
    }
    pub fn tank(self) -> bool {
        matches!(self.spec().profile, Tank { .. })
    }
    pub fn rail(self) -> bool {
        matches!(self.spec().profile, Rail)
    }
    pub fn separator(self) -> bool {
        matches!(self.spec().profile, Separator)
    }
    pub fn booster(self) -> bool {
        matches!(self.spec().profile, Booster)
    }
    pub fn jet(self) -> bool {
        matches!(self.spec().profile, Jet)
    }
    pub fn pod(self) -> bool {
        matches!(self.spec().profile, Pod)
    }
    pub fn gear(self) -> bool {
        matches!(self.spec().profile, Legs)
    }
    pub fn chute(self) -> bool {
        self.spec().chute_area > 0.
    }
    pub fn command(self) -> bool {
        let s = self.spec();
        s.probe || (s.crew > 0 && !s.cabin)
    }
    pub fn radial_module(self) -> bool {
        matches!(self.spec().profile, Module { radial: true })
    }
    pub(super) fn wall_depth(self) -> f32 {
        if self.jet() {
            self.spec().height
        } else {
            self.spec().mount_depth
        }
    }
    pub(super) fn wall_box(self) -> bool {
        self.rail()
            || self.radial_module()
            || ((self.booster() || self.jet()) && !self.spec().model.is_empty())
    }
    pub fn radial_host(self) -> bool {
        self.spec().height >= 0.1
            && (self.tank()
                || self.booster()
                || self.pod()
                || matches!(self.spec().profile, Module { radial: false }))
    }
    pub fn surface(self) -> bool {
        self.radial_module() || matches!(self.spec().profile, Tank { .. } | Booster | Jet | Rail)
    }
    pub fn inline(self) -> bool {
        matches!(
            self.spec().profile,
            Tank { .. } | Legs | Separator | Adapter { .. } | Module { radial: false }
        )
    }
    pub fn axial(self) -> bool {
        !self.radial_module() && !matches!(self.spec().profile, Booster | Jet | Rail)
    }
    pub fn stageable(self) -> bool {
        self.spec().stageable
    }
}

#[cfg(test)]
mod tests {
    use super::{
        PARTS, Part,
        stock::{Engine, TestRail, TestTank},
    };
    use crate::{
        craft::{Config, Craft},
        flight::Flight,
    };

    #[test]
    fn handles_stay_compact_and_save_codes_round_trip() {
        assert_eq!(size_of::<Part>(), 2);
        assert_eq!(size_of::<Option<Part>>(), 2);
        for &part in &PARTS {
            assert_eq!(Part::from_code(part.spec().code), Some(part));
        }
        // The stock wire codes predate the catalogue. Tile order may change.
        assert_eq!(
            Craft::default().encode(),
            "KSP7 0 AaBaCaDaEaIaFaHa 6,90,152,2,0,0,Ga"
        );
    }

    #[test]
    #[ignore = "requires an installed ASTRAL_KSP_PARTS catalogue"]
    fn installed_parts_assemble_save_and_fly() {
        use super::stock::Tank;
        let mut count = 0;
        for &part in PARTS.iter().filter(|p| !p.spec().model.is_empty()) {
            let mut craft = Craft::empty();
            craft.insert(Tank, 0).unwrap();
            if !part.surface() {
                craft.insert(part, 1).unwrap();
                if part.separator() {
                    craft.insert(Tank, 2).unwrap();
                }
            } else {
                let index = craft
                    .attach(part, 0, 90, 0, 1)
                    .unwrap_or_else(|e| panic!("{}: {e}", part.spec().title));
                let center = craft.check().instances()[1].center();
                let gap = if part.rail() { 0. } else { 0.01 };
                let radius = (Tank.spec().width + part.wall_depth()) * 0.5 + gap;
                assert!((center[0] - radius).abs() < 1e-5);
                if part.rail() {
                    craft.mount(Tank, index).unwrap();
                }
                if part.booster() {
                    let mut config = Config::for_part(part);
                    config.solid = !config.solid;
                    assert!(craft.set_config(index, config).is_err());
                }
            }
            assert_eq!(Craft::decode(&craft.encode()), Ok(craft.clone()));
            let mut f = Flight::try_new(&craft)
                .unwrap_or_else(|err| panic!("{}: {err}", part.spec().title));
            f.orbit_test();
            let (s, bus) = (part.spec(), f.electricity());
            assert_eq!(bus.seats, u32::from(s.crew));
            assert_eq!(bus.probes, usize::from(s.probe));
            assert_eq!(bus.capacity, s.capacity);
            assert_eq!(bus.wheels.x, s.torque);
            assert_eq!(bus.wheels.y, s.roll_torque);
            let before = f.mass();
            f.set_throttle(1.);
            f.step(1. / 60.);
            assert!(f.altitude().is_finite() && f.mass() > 0.);
            if s.thrust > 0. && !part.jet() {
                assert!(f.mass() < before, "{} failed to ignite", s.title);
            }
            count += 1;
        }
        assert!(count > 0, "set ASTRAL_KSP_PARTS to the converted catalogue");
        eprintln!("assembled, saved and flew {count} installed parts");
    }

    #[test]
    fn data_only_parts_keep_their_geometry_and_feed_across_edits_and_staging() {
        let mut craft = Craft::empty();
        craft.insert(TestTank, 0).unwrap();
        craft.insert(Engine, 1).unwrap();
        let rail = craft.attach(TestRail, 0, 90, 0, 2).unwrap();
        craft.mount(TestTank, rail).unwrap();
        let text = "KSP7 0 ~00FEaDa 0,90,0,2,~00FF,0,~00FEa";
        assert_eq!(craft.encode(), text);
        assert_eq!(Craft::decode(text), Ok(craft.clone()));
        let report = craft.check();
        assert_eq!(report.mass, 3. * 1350. + 520. + 2. * 25.);
        assert_eq!(report.instances()[2].part, TestRail);
        assert_eq!(report.instances()[2].depth, 0.375);
        assert_eq!(report.groups[0].instances.len(), 2);
        assert_eq!(report.groups[1].stage.fuel, 1100.);

        craft
            .set_config(
                rail,
                Config {
                    crossfeed: true,
                    ..Config::default()
                },
            )
            .unwrap();
        let (parked, id) = craft.parked(rail, [0, 300, 0], 0).unwrap();
        let restored = Craft::decode(&parked.encode()).unwrap();
        assert_eq!(restored, parked);
        assert_eq!(restored.floating_part(id), Some(TestRail));

        let mut flight = Flight::try_new(&craft).unwrap();
        flight.launch();
        let core = flight.propellants(0);
        flight.step(0.1);
        assert_eq!(flight.propellants(0), core);
        assert!(flight.stages()[1].propellant_mass(3) < 1100.);
        assert!(flight.stage());
        assert_eq!(flight.mass(), 1350. + 520.);
        assert_eq!(flight.propellants(3), None);
    }
}
