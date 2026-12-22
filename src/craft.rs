//! A design consists of a central stack and rings attached to its tank walls.
//! One logical part can have several physical instances. Stage geometry is
//! baked once so the bay, flight, mass properties and drag agree after a cut.
mod assembly;
mod config;
pub use config::Config;
mod floating;
pub(crate) mod routing;
mod save;
mod sequence;
mod staging;
#[path = "structure.rs"]
pub(crate) mod structure;
mod transform;
use floating::Floating;
pub use transform::{Mount, Pose};
pub const MAX_STAGES: usize = 32;
use crate::flight::{G0, Stage, VALE_G};
pub use assembly::{Placement, Source};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Capsule,
    Tank,
    Gear,
    Engine,
    Split,
    Core,
    Booster,
    Main,
    Adapter,
    Radial,
}
use Part::*;
pub const PARTS: [Part; 10] = [
    Capsule, Tank, Gear, Engine, Split, Core, Booster, Main, Adapter, Radial,
];
pub const SYMMETRY: [u8; 6] = [1, 2, 3, 4, 6, 8];
pub const MAX_PARTS: usize = 64;
pub const RAIL_DEPTH: f32 = 0.34;
#[derive(Clone, Copy)]
pub struct Spec {
    pub title: &'static str,
    pub kind: &'static str,
    pub dry: f64,
    pub fuel: f64,
    pub thrust: f64,
    pub isp: f64,
    pub height: f32,
    pub width: f32,
}
impl Part {
    pub fn spec(self) -> Spec {
        let (title, kind, dry, fuel, thrust, isp, height, width) = match self {
            Capsule => (
                "Aster pod",
                "Command / bottom node",
                690.,
                0.,
                0.,
                0.,
                3.25,
                2.65,
            ),
            Tank => (
                "T-22 tank",
                "Fuel / nodes + surface",
                440.,
                2200.,
                0.,
                0.,
                3.45,
                2.65,
            ),
            Gear => (
                "Landing gear",
                "Deployable / stack",
                150.,
                0.,
                0.,
                0.,
                0.65,
                2.65,
            ),
            Engine => (
                "Pico engine",
                "Vacuum / top node",
                520.,
                0.,
                65000.,
                330.,
                1.65,
                2.65,
            ),
            Split => (
                "Stack decoupler",
                "Stage break / straight",
                65.,
                0.,
                0.,
                0.,
                0.40,
                2.65,
            ),
            Core => (
                "T-145 tank",
                "Fuel / nodes + surface",
                740.,
                14500.,
                0.,
                0.,
                5.8,
                3.4,
            ),
            Booster => (
                "Side booster",
                "Motor / surface or rail",
                400.,
                4500.,
                130000.,
                335.,
                6.86,
                1.42,
            ),
            Main => (
                "Atlas engine",
                "Lift / top node",
                800.,
                0.,
                360000.,
                335.,
                2.05,
                3.4,
            ),
            Adapter => (
                "Stack adaptor",
                "2.65 to 3.40 m / fixed",
                95.,
                0.,
                0.,
                0.,
                0.8,
                3.4,
            ),
            Radial => (
                "Radial decoupler",
                "Drop rail / tank surface",
                45.,
                0.,
                0.,
                0.,
                1.6,
                0.58,
            ),
        };
        Spec {
            title,
            kind,
            dry,
            fuel,
            thrust,
            isp,
            height,
            width,
        }
    }
    pub fn motor(self) -> bool {
        matches!(self, Main | Engine)
    }
    /// Metres lost from an exposed nozzle when its bell collapses.
    pub fn crush_depth(self) -> f32 {
        match self {
            Main | Engine => 0.55,
            Booster => 0.4,
            _ => 0.,
        }
    }
    pub fn tank(self) -> bool {
        matches!(self, Tank | Core)
    }
    pub fn surface(self) -> bool {
        self.tank() || matches!(self, Booster | Radial)
    }
    pub fn inline(self) -> bool {
        self.tank() || matches!(self, Gear | Split | Adapter)
    }
    pub fn axial(self) -> bool {
        self.inline() || self.motor() || self == Capsule
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    part: Part,
    turn: u8,
    pose: Pose,
    stage: Option<u8>,
    config: Config,
}
impl Piece {
    fn new(part: Part) -> Self {
        Self {
            part,
            turn: 0,
            pose: Pose::default(),
            stage: None,
            config: Config::for_part(part),
        }
    }
    fn angle(self) -> f32 {
        f32::from(self.turn) * (TAU / 24.)
    }
}

// Height and azimuth are stored relative to the parent, in cm from its
// midpoint and degrees from +Z. Changing the stack never changes that socket.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ring {
    host: usize,
    degrees: u16,
    offset: i16,
    copies: u8,
    rail: bool,
    rail_pose: Pose,
    rail_stage: Option<u8>,
    rail_config: Config,
    // Which piece is attached by its side. Empty rails expose an outward node.
    anchor: usize,
    stack: Vec<Piece>,
}
impl Ring {
    fn len(&self) -> usize {
        self.stack.len() + usize::from(self.rail)
    }
    fn drops(&self) -> bool {
        self.rail && !self.stack.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Craft {
    stack: Vec<Piece>,
    rings: Vec<Ring>,
    stage_count: u8,
    floating: Vec<Floating>,
}
impl Default for Craft {
    fn default() -> Self {
        Self {
            stack: [Capsule, Tank, Gear, Engine, Split, Adapter, Core, Main]
                .map(Piece::new)
                .to_vec(),
            rings: vec![Ring {
                host: 6,
                degrees: 90,
                offset: 152,
                copies: 2,
                rail: false,
                rail_pose: Pose::default(),
                rail_stage: None,
                rail_config: Config::default(),
                anchor: 0,
                stack: vec![Piece::new(Booster)],
            }],
            ..Self::empty()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub index: usize,
    pub part: Part,
    pub x: f32,
    pub z: f32,
    pub depth: f32,
    pub angle: f32,
    pub column: usize,
    pub exposed: bool,
    pub firing: bool,
    pub pose: Pose,
    pub mount: Option<Mount>,
    pub floating: bool,
}
impl Instance {
    pub fn bottom(self) -> f32 {
        self.depth + self.part.spec().height
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct StackSize {
    pub axial: f32,
    pub overhang: f32,
}
impl StackSize {
    pub fn height(self) -> f32 {
        self.axial + self.overhang
    }
}
#[derive(Debug)]
pub struct Group {
    pub actions: Vec<usize>,
    pub size: StackSize,
    /// Logical part indices released by this cut.
    pub parts: Vec<usize>,
    pub count: usize,
    /// Whole vehicle just before this cut, including all higher stages.
    pub instances: Vec<Instance>,
    pub stage: Stage,
    pub dv: f64,
    pub twr: f64,
}
#[derive(Debug, Default)]
pub struct Report {
    pub(crate) routing: routing::Routing,
    pub pad: Option<Group>,
    pub groups: Vec<Group>,
    pub mass: f64,
    pub dv: f64,
    pub size: StackSize,
}
impl Report {
    pub fn stages(&self) -> Result<Vec<Stage>, &'static str> {
        if self.groups.is_empty() {
            return Err("The bay is empty");
        }
        Ok(self.groups.iter().map(|g| g.stage).collect())
    }
    pub fn twr(&self) -> f64 {
        self.groups.last().map_or(0., |g| g.twr)
    }
    pub fn instances(&self) -> &[Instance] {
        self.pad
            .as_ref()
            .or_else(|| self.groups.last())
            .map_or(&[], |g| &g.instances)
    }
}

impl Craft {
    pub const fn empty() -> Self {
        Self {
            stack: Vec::new(),
            rings: Vec::new(),
            stage_count: 0,
            floating: Vec::new(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }
    pub fn stack_len(&self) -> usize {
        self.stack.len()
    }
    pub fn count(&self) -> usize {
        self.stack.len()
            + self
                .rings
                .iter()
                .map(|r| r.len() * usize::from(r.copies))
                .sum::<usize>()
    }

    fn layout(&self) -> Vec<Instance> {
        let mut out = Vec::with_capacity(self.count());
        let mut depth = 0.;
        for (index, p) in self.stack.iter().enumerate() {
            out.push(Instance {
                index,
                part: p.part,
                x: 0.,
                z: 0.,
                depth,
                angle: p.angle(),
                column: 0,
                exposed: index + 1 == self.stack.len(),
                firing: false,
                pose: p.pose,
                mount: None,
                floating: false,
            });
            depth += p.part.spec().height;
        }
        // The top of the central stack is its root. A transform travels
        // through the lower joints before their side mounts are resolved.
        for i in 1..out.len() {
            let parent = out[i - 1];
            out[i].follow(parent);
        }
        let mut column = 0;
        let mut first = self.stack.len();
        for ring in &self.rings {
            let host = out[ring.host];
            let spec = host.part.spec();
            let center = host.depth + spec.height * 0.5 + f32::from(ring.offset) * 0.01;
            let skin = spec.width * 0.5;
            for copy in 0..ring.copies {
                let angle = host.angle
                    + f32::from(ring.degrees).to_radians()
                    + TAU * f32::from(copy) / f32::from(ring.copies);
                let (s, c) = angle.sin_cos();
                let mut parent = host;
                if ring.rail {
                    column += 1;
                    let radius = skin + RAIL_DEPTH * 0.5;
                    let mut rail = Instance {
                        index: first,
                        part: Radial,
                        x: s * radius,
                        z: c * radius,
                        depth: center - Radial.spec().height * 0.5,
                        angle,
                        column,
                        exposed: true,
                        firing: false,
                        pose: ring.rail_pose,
                        mount: None,
                        floating: false,
                    };
                    rail.follow(host);
                    out.push(rail);
                    parent = rail;
                }
                if ring.stack.is_empty() {
                    continue;
                }
                column += 1;
                let root = ring.stack[ring.anchor].part.spec();
                let radius = skin + if ring.rail { RAIL_DEPTH } else { 0.01 } + root.width * 0.5;
                let mut top = center
                    - root.height * 0.5
                    - ring.stack[..ring.anchor]
                        .iter()
                        .map(|p| p.part.spec().height)
                        .sum::<f32>();
                let start = out.len();
                for (i, p) in ring.stack.iter().enumerate() {
                    out.push(Instance {
                        index: first + usize::from(ring.rail) + i,
                        part: p.part,
                        x: s * radius,
                        z: c * radius,
                        depth: top,
                        angle: angle + p.angle(),
                        column,
                        exposed: i + 1 == ring.stack.len(),
                        firing: false,
                        pose: p.pose,
                        mount: None,
                        floating: false,
                    });
                    top += p.part.spec().height;
                }
                transform::mount_column(&mut out[start..], ring.anchor, parent);
            }
            first += ring.len();
        }
        out
    }
}
