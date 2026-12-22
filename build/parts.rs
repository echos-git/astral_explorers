//! Compile the authoring format into the same static tables used by the game.
use serde::Deserialize;
use std::{collections::HashSet, error::Error, fmt::Write, fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalogue {
    parts: Vec<Definition>,
    #[serde(default)]
    test_parts: Vec<Definition>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    name: String,
    model: Option<String>,
    code: Code,
    profile: Profile,
    height: f32,
    width: f32,
    dry: f64,
    impact: f64,
    label: String,
    title: String,
    kind: String,
    heat_limit: Option<f64>,
    flex: Option<f32>,
    face_cd: Option<f64>,
    side_cd: Option<f64>,
    chute_area: Option<f64>,
    deploy_altitude: Option<f64>,
    min_pressure: Option<f64>,
    crew: Option<u16>,
    probe: Option<bool>,
    cabin: Option<bool>,
    mount_depth: Option<f32>,
    charge: Option<f64>,
    capacity: Option<f64>,
    drain: Option<f64>,
    solar: Option<f64>,
    generator: Option<f64>,
    alternator: Option<f64>,
    torque: Option<f64>,
    roll_torque: Option<f64>,
    wheel_drain: Option<f64>,
    fuel: Option<f64>,
    thrust: Option<f64>,
    isp: Option<f64>,
    crush_depth: Option<f32>,
    wall_offset_cm: Option<i16>,
    solid: Option<bool>,
    fins: Option<bool>,
    booster_titles: Option<[String; 2]>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Code {
    Character(String),
    Number(u16),
}

impl Code {
    fn number(&self) -> Option<u16> {
        match self {
            Self::Character(s) => match s.as_bytes() {
                [b] if b.is_ascii() => Some(u16::from(*b)),
                _ => None,
            },
            Self::Number(b) => Some(*b),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
enum Profile {
    // Empty struct variants reject unexpected keys in the profile table.
    Module {
        #[serde(default)]
        radial: bool,
    },
    Pod {},
    Tank {
        #[serde(default)]
        banded: bool,
    },
    Legs {},
    Engine {
        #[serde(default)]
        cluster: bool,
    },
    Separator {},
    Adapter {
        top_width: f32,
    },
    Rail {},
    Booster {},
    Jet {},
}

impl Profile {
    fn rust(&self) -> String {
        match *self {
            Self::Module { radial } => format!("Module {{ radial: {radial} }}"),
            Self::Pod {} => "Pod".into(),
            Self::Tank { banded } => format!("Tank {{ banded: {banded} }}"),
            Self::Legs {} => "Legs".into(),
            Self::Engine { cluster } => format!("Engine {{ cluster: {cluster} }}"),
            Self::Separator {} => "Separator".into(),
            Self::Adapter { top_width } => format!("Adapter {{ top_width: {top_width:?} }}"),
            Self::Rail {} => "Rail".into(),
            Self::Booster {} => "Booster".into(),
            Self::Jet {} => "Jet".into(),
        }
    }
}

impl Definition {
    fn emit(&self, out: &mut String, code: u16) -> Result<(), String> {
        if let Profile::Adapter { top_width } = self.profile
            && !top_width.is_finite()
        {
            return Err(format!("{}: profile.top_width must be finite", self.name));
        }
        writeln!(out, "    {}({code}) {{", self.name).unwrap();
        writeln!(out, "        profile: {},", self.profile.rust()).unwrap();

        // Debug formatting supplies Rust literals, including escapes for authored text.
        macro_rules! field {
            ($name:ident, $value:expr) => {
                writeln!(out, "        {}: {:?},", stringify!($name), $value).unwrap()
            };
        }
        // Non-finite floats have no Rust literal. Diagnose them before emission.
        macro_rules! floats {
            ($($name:ident = $value:expr),+ $(,)?) => {
                $(if let Some(value) = $value {
                    if !value.is_finite() {
                        return Err(format!("{}: {} must be finite", self.name, stringify!($name)));
                    }
                    field!($name, value);
                })+
            };
        }
        floats!(
            height = Some(self.height),
            width = Some(self.width),
            dry = Some(self.dry),
            impact = Some(self.impact),
            heat_limit = self.heat_limit,
            flex = self.flex,
            face_cd = self.face_cd,
            side_cd = self.side_cd,
            mount_depth = self.mount_depth,
            chute_area = self.chute_area,
            deploy_altitude = self.deploy_altitude,
            min_pressure = self.min_pressure,
            charge = self.charge,
            capacity = self.capacity,
            drain = self.drain,
            solar = self.solar,
            generator = self.generator,
            alternator = self.alternator,
            torque = self.torque,
            roll_torque = self.roll_torque,
            wheel_drain = self.wheel_drain,
            fuel = self.fuel,
            thrust = self.thrust,
            isp = self.isp,
            crush_depth = self.crush_depth,
        );
        if let Some(v) = self.crew {
            field!(crew, v);
        }
        if let Some(v) = self.probe {
            field!(probe, v);
        }
        if let Some(v) = self.cabin {
            field!(cabin, v);
        }
        if let Some(model) = &self.model {
            field!(model, model);
        }
        field!(label, self.label);
        field!(title, self.title);
        field!(kind, self.kind);
        if let Some(offset) = self.wall_offset_cm {
            field!(wall_offset_cm, offset);
        }
        if let Some(solid) = self.solid {
            field!(solid, solid);
        }
        if let Some(fins) = self.fins {
            field!(fins, fins);
        }
        if let Some(titles) = &self.booster_titles {
            writeln!(out, "        booster_titles: Some(&{titles:?}),").unwrap();
        }
        out.push_str("    }\n");
        Ok(())
    }
}

pub fn compile(source: &str, output: &Path, local: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let mut catalogue: Catalogue = toml::from_str(&fs::read_to_string(source)?)?;
    // Keep model data outside the binary. Only opt-in builds know the
    // absolute location of the owner's converted files.
    let mut manifest = String::new();
    if let Some(path) = local {
        println!("cargo:rerun-if-changed={}", path.display());
        let path = path
            .canonicalize()
            .map_err(|e| format!("ASTRAL_KSP_PARTS {}: {e}", path.display()))?;
        let root = path.parent().ok_or("expected a local parts.toml file")?;
        manifest = fs::read_to_string(&path)?;
        let mut extra: Catalogue = toml::from_str(&manifest)?;
        if !extra.test_parts.is_empty() || extra.parts.is_empty() {
            return Err("expected playable parts only in ASTRAL_KSP_PARTS".into());
        }
        for part in &mut extra.parts {
            if !matches!(part.code, Code::Number(256..)) {
                return Err(format!("{}: local part codes must be above 255", part.name).into());
            }
            let relative = Path::new(part.model.as_deref().ok_or("missing local part model")?);
            if !relative
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                return Err(format!("{}: expected a relative model path", part.name).into());
            }
            let model = root
                .join(relative)
                .canonicalize()
                .map_err(|e| format!("{}: {e}", relative.display()))?;
            if !model.starts_with(root) || !model.is_file() {
                return Err(
                    format!("{}: model must be inside the import directory", part.name).into(),
                );
            }
            part.model = Some(model.to_str().ok_or("non-UTF8 model path")?.to_owned());
        }
        catalogue.parts.append(&mut extra.parts);
    }
    fs::write(output.with_file_name("local-parts.toml"), manifest)?;
    if catalogue.parts.is_empty() || catalogue.parts.len() + catalogue.test_parts.len() > 65535 {
        return Err(
            "expected 1–65535 parts, including test fixtures, with at least one playable part"
                .into(),
        );
    }
    let mut seen_names = HashSet::new();
    let mut seen_codes = HashSet::new();
    let mut rust = String::from("// Generated from content/parts.toml by build.rs.\ncatalog! {\n");
    for (part, test_only) in catalogue
        .parts
        .iter()
        .map(|p| (p, false))
        .chain(catalogue.test_parts.iter().map(|p| (p, true)))
    {
        let name = part.name.as_str();
        if !name.starts_with(|c: char| c.is_ascii_uppercase())
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || matches!(name, "Self" | "Part")
        {
            return Err(format!(
                "{name:?}: expected a Rust identifier starting with an uppercase ASCII letter"
            )
            .into());
        }
        if !seen_names.insert(name) {
            return Err(format!("duplicate part name {name}").into());
        }
        let code = part.code.number().ok_or_else(|| {
            format!("{name}: code must be a single ASCII character or an integer (0–65535)")
        })?;
        if !seen_codes.insert(code) {
            return Err(format!("{name}: duplicate part code 0x{code:02X}").into());
        }
        if test_only {
            rust.push_str("    #[cfg(test)]\n");
        }
        part.emit(&mut rust, code)?;
    }
    rust.push_str("}\n");
    fs::write(output, rust)?;
    Ok(())
}
