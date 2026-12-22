//! Screen-space sockets use the same projection as the mesh. Only a finite
//! capture radius can acquire a node. A tank wall uses an actual camera ray.
use super::*;
use klone::craft::{Instance, Placement, RAIL_DEPTH, SYMMETRY};
use spatial::Camera;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    #[default]
    Auto,
    Nodes,
    Surface,
}
#[derive(Clone, Copy)]
pub(super) struct Tools {
    mode: Mode,
    copies: u8,
    pub(super) snap: bool,
    pub(super) tool: Tool,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            copies: 2,
            snap: true,
            tool: Tool::Place,
        }
    }
}

impl Tools {
    pub(super) fn grab_ring(&mut self, copies: u8) {
        self.copies = copies;
    }
    pub(super) fn bounds(w: f32) -> Rect {
        rect(w * 0.5 - 451., TOP + 14., 868., 48.)
    }
    pub(super) fn weld_button(w: f32) -> Rect {
        let r = Self::bounds(w);
        rect(r.x + 270., r.y + 8., 79., 32.)
    }

    pub(super) fn draw(&mut self, g: &mut Canvas, allow_switch: bool, welds: usize) {
        let r = Self::bounds(g.w);
        panel(g, r);
        let y = r.y + 8.;
        let x = r.x + 9.;
        for (left, width, shortcut, label, tool) in [
            (0., 70., b'B', "Place", Tool::Place),
            (73., 99., b'T', "Translate", Tool::Translate),
            (175., 83., b'G', "Rotate", Tool::Rotate),
        ] {
            let button = rect(x + left, y, width, 32.);
            if allow_switch && (g.clicked(button) || g.hit(shortcut)) {
                self.tool = tool;
            }
            key(
                g,
                button,
                format_args!("{}  {label}", shortcut as char),
                self.tool == tool,
            );
        }
        let weld_button = Self::weld_button(g.w);
        if welds == 0 {
            key(g, weld_button, "V   Weld", false);
        } else {
            key(g, weld_button, format_args!("V  Weld {welds}"), false);
            lamp(g, weld_button.right() - 5., weld_button.y + 4., MINT);
        }
        let x = x + 350.;
        if self.tool != Tool::Place {
            let moving = self.tool == Tool::Translate;
            g.txt(
                x + 8.,
                y + 7.,
                13.,
                WHITE,
                BOLD,
                if moving {
                    "Drag an axis to move"
                } else {
                    "Drag a ring or use QWEASD"
                },
            );
            g.txt(
                x + 241.,
                y + 8.,
                12.,
                STEEL,
                MONO,
                if moving {
                    "Shift for 1 cm"
                } else {
                    "Shift for 1 deg"
                },
            );
            let mode = if !self.snap {
                "Free"
            } else if moving {
                "10 cm"
            } else {
                "15 deg"
            };
            if key(
                g,
                rect(x + 413., y, 87., 32.),
                format_args!("F   {mode}"),
                self.snap,
            ) || g.hit(b'F')
            {
                self.snap = !self.snap;
            }
            return;
        }
        let mode = match self.mode {
            Mode::Auto => "Auto",
            Mode::Nodes => "Nodes",
            Mode::Surface => "Surface",
        };
        if key(
            g,
            rect(x, y, 98., 32.),
            format_args!("R   {mode}"),
            self.mode != Mode::Auto,
        ) || g.hit(b'R')
        {
            self.mode = match self.mode {
                Mode::Auto => Mode::Nodes,
                Mode::Nodes => Mode::Surface,
                Mode::Surface => Mode::Auto,
            };
        }
        if g.hit(b'X') {
            let n = SYMMETRY.len();
            let i = SYMMETRY.iter().position(|c| *c == self.copies).unwrap();
            self.copies = SYMMETRY[(i + if g.i.keys[crate::platform::SHIFT] != 0 {
                n - 1
            } else {
                1
            }) % n];
        }
        g.txt(x + 110., y + 9., 12., WHITE, BOLD, "Symmetry");
        for (j, copies) in SYMMETRY.into_iter().enumerate() {
            if key(
                g,
                rect(x + 182. + j as f32 * 37., y, 35., 32.),
                format_args!("{copies}x"),
                self.copies == copies,
            ) {
                self.copies = copies;
            }
        }
        if key(
            g,
            rect(x + 413., y, 87., 32.),
            if self.snap { "F   15 deg" } else { "F   Free" },
            self.snap,
        ) || g.hit(b'F')
        {
            self.snap = !self.snap;
        }
    }
    fn nodes(self, p: Part, ctrl: bool) -> bool {
        p.axial() && (ctrl || !p.surface() || self.mode != Mode::Surface)
    }
    fn surface(self, p: Part) -> bool {
        p.surface() && (!p.axial() || self.mode != Mode::Nodes)
    }
}

fn project(camera: &Camera, [x, y, z]: [f32; 3]) -> (f32, f32) {
    camera.project(x, -y, z)
}

// Front intersection of the cursor ray with the finite cylinder. Allow
// a small screen-space margin so the edge is easy to hit side-on.
fn wall(
    camera: &Camera,
    cursor: (f32, f32),
    tank: Instance,
    tools: Tools,
) -> Option<(f64, Placement)> {
    use klone::flight::Vec3;
    let (origin, ray) = camera.ray(cursor.0, cursor.1);
    // Rotate the ray into the actual tank frame. The ray parameter stays
    // in camera metres for comparison with other candidate surfaces.
    let shape = tank.transform();
    let vec3 = |[x, y, z]: [f32; 3]| Vec3::new(f64::from(x), f64::from(y), f64::from(z));
    let local = |v: Vec3| {
        let dot = |axis| v.dot(vec3(shape.direction(axis)));
        Vec3::new(dot([1., 0., 0.]), dot([0., 1., 0.]), dot([0., 0., 1.]))
    };
    let o = local(origin - vec3(shape.point([0.; 3])));
    let d = local(ray);
    let spec = tank.part.spec();
    let r = f64::from(spec.width) * 0.5;
    let a = d.x * d.x + d.z * d.z;
    if a < 1e-10 {
        return None;
    }
    let b = o.x * d.x + o.z * d.z;
    let c = o.x * o.x + o.z * o.z - r * r;
    let t = (-b - (b * b - a * c).max(0.).sqrt()) / a;
    if t <= 0. {
        return None;
    }
    let hit = o + d * t;
    let depth = -hit.y as f32;
    if depth < 0. || depth > spec.height {
        return None;
    }
    let angle = hit.x.atan2(hit.z) as f32;
    let (s, cos) = angle.sin_cos();
    let (x, y) = project(camera, shape.point([s * r as f32, -depth, cos * r as f32]));
    if (cursor.0 - x).hypot(cursor.1 - y) > 15. {
        return None;
    }
    let angle_step = if tools.snap { 15. } else { 1. };
    let degrees = ((angle.to_degrees() / angle_step).round() * angle_step).rem_euclid(360.) as u16;
    let half = spec.height * 50.;
    let step = if tools.snap { 10. } else { 1. };
    let position = ((depth * 100. - half) / step).round() * step;
    let offset = position.clamp(5. - half, half - 5.) as i16;
    Some((
        t,
        Placement::Surface {
            host: tank.index,
            degrees,
            offset,
            copies: tools.copies,
        },
    ))
}

fn marker(g: &mut Canvas, x: f32, y: f32, color: Color, hot: bool) {
    let r = if hot { 10. } else { 6. };
    g.circle(x, y, r + 2., 0x08111bbb);
    g.ring(x, y, r, 2., color);
    g.circle(x, y, if hot { 4. } else { 2. }, color);
}

pub(super) struct Candidate {
    pub craft: Craft,
    pub index: usize,
    pub report: Report,
    pub lift: f32,
}

impl Editor {
    // Click and number shortcuts prefer a free rail, then an axial end.
    // Ctrl can request a seam at the selection or above the tail engine.
    fn automatic(&self, p: Part, ctrl: bool) -> Result<(Craft, usize), &'static str> {
        use Placement::*;
        let c = &self.craft;
        let place = |target| c.placed(Source::New(p), target, ctrl);
        if c.is_empty() {
            return place(First);
        }
        let last = c.stack_len() - 1;
        let instances = self.report.instances();
        if ctrl
            && p.rail()
            && let Some(index) = self.selected.filter(|&i| c.direct_mount(i))
        {
            return place(UnderRing(index));
        }
        if self.tools.surface(p) && !p.rail() {
            if let Some(i) = self.selected.filter(|&i| c.open_rail(i)) {
                return place(Rail(i));
            }
            if p.booster()
                && let Some(v) = instances.iter().rev().find(|v| c.open_rail(v.index))
            {
                return place(Rail(v.index));
            }
        }
        if self.tools.nodes(p, ctrl) {
            if let Some(index) = self
                .selected
                .filter(|&i| i > last && !c.is_floating(i) && c.part(i).is_some_and(Part::axial))
            {
                return place(Node {
                    index,
                    top: p.pod() || ctrl && p.inline(),
                });
            }
            if ctrl && p.inline() && last > 0 {
                let index = self
                    .selected
                    .filter(|&i| i > 0 && i <= last)
                    .unwrap_or(last);
                return place(Node { index, top: true });
            }
            return place(if p.pod() {
                Node {
                    index: 0,
                    top: true,
                }
            } else {
                Node {
                    index: last,
                    top: false,
                }
            })
            .map_err(|e| {
                if p.inline() && last > 0 && c.part(last).unwrap().motor() {
                    "Drag to a node or Ctrl to insert"
                } else {
                    e
                }
            });
        }
        let tank = instances
            .iter()
            .rev()
            .filter(|v| v.column == 0 && v.part.tank())
            .max_by_key(|v| (Some(v.index) == self.selected, v.index))
            .ok_or("Attach to a tank wall")?;
        let offset = if p.tank() {
            0
        } else {
            tank.part.spec().wall_offset_cm
        };
        let mut result = Err("No clearance on tank");
        // Try the cardinal directions before packing a second set of
        // attachments close to existing ones.
        for turn in [0, 6, 12, 18, 3, 9, 15, 21]
            .into_iter()
            .chain((0..24).filter(|i| i % 3 != 0))
        {
            result = place(Surface {
                host: tank.index,
                degrees: (90 + 15 * turn) % 360,
                offset,
                copies: self.tools.copies,
            });
            if !matches!(result, Err("Parts overlap")) {
                break;
            }
        }
        result
    }
    pub(super) fn auto_add(&mut self, p: Part, ctrl: bool) {
        self.apply(self.automatic(p, ctrl))
    }

    pub(super) fn drag_target(
        &self,
        g: &mut Canvas,
        work: Rect,
        camera: &Camera,
        mut grip: Grip,
    ) -> Result<Candidate, &'static str> {
        use Placement::*;
        let source = grip.source;
        let craft = &self.craft;
        let p = craft.held_part(source).ok_or("Missing part")?;
        let ctrl = control(g);
        let nodes = self.tools.nodes(p, ctrl);
        let radial = self.tools.surface(p) && craft.can_surface(source);
        let mut best = 28.;
        let mut target = None;
        let mut surface = None;
        let cursor = (g.mx, g.my);
        for &v in self.report.instances() {
            let mut socket = |x: f32, y: f32, point: Placement, color: Color| {
                if !work.has(x, y) {
                    return;
                }
                marker(g, x, y, color, false);
                let distance = (cursor.0 - x).hypot(cursor.1 - y);
                if distance < best {
                    best = distance;
                    target = Some((x, y, point, color));
                }
            };
            if nodes {
                // Only draw one marker per occupied seam (its lower piece's top).
                for top in [true, false] {
                    if !top && !v.exposed {
                        continue;
                    }
                    if !craft.can_node(source, v.index, top, ctrl) {
                        continue;
                    }
                    let local_y = if top { 0. } else { -v.part.spec().height };
                    let (x, y) = project(camera, v.point([0., local_y, 0.]));
                    let color = if top
                        && self
                            .report
                            .instances()
                            .iter()
                            .any(|u| u.column == v.column && u.depth < v.depth)
                    {
                        GOLD
                    } else {
                        MINT
                    };
                    socket(
                        x,
                        y,
                        Node {
                            index: v.index,
                            top,
                        },
                        color,
                    );
                }
            }
            if ctrl
                && p.rail()
                && (matches!(source, Source::New(_))
                    || matches!(source,Source::Existing(i) if craft.is_floating(i)))
                && craft.direct_mount(v.index)
            {
                let (x, y) = project(camera, v.center());
                socket(x, y, UnderRing(v.index), GOLD);
            }
            if radial && v.part.rail() && !p.rail() && craft.open_rail(v.index) {
                let face = v.point([0., -v.part.spec().height * 0.5, RAIL_DEPTH * 0.5]);
                let (x, y) = project(camera, face);
                socket(x, y, Rail(v.index), BLUE);
            }
            if radial
                && v.column == 0
                && v.part.tank()
                && let Some((t, point)) = wall(camera, cursor, v, self.tools)
                && surface.is_none_or(|(closest, _)| t < closest)
            {
                surface = Some((t, point));
            }
        }
        let target = if craft.is_empty() {
            if matches!(source, Source::Existing(i) if craft.is_floating(i)) {
                let (x, y) = camera.socket(0.);
                let hot = (g.mx - x).hypot(g.my - y) < 64.;
                marker(g, x, y, MINT, hot);
                if !hot {
                    return Err("Drop on the center node to start");
                }
            }
            First
        } else if let Some((x, y, point, color)) = target {
            marker(g, x, y, color, true);
            point
        } else if let Some((_, point)) = surface {
            point
        } else {
            return Err(match (nodes, radial) {
                (true, true) => "Aim at a node or tank wall",
                (false, true) if p.rail() => "Aim at a tank wall",
                (false, true) => "Aim at a tank wall or blue rail",
                _ if p.inline() && !ctrl => "Aim at a free node or hold Ctrl to insert",
                _ => "Aim at a compatible node",
            });
        };
        let (mut next, index) = craft.placed_rotated(source, target, ctrl, grip.turns)?;
        if matches!(target, Rail(_) | UnderRing(_)) {
            grip.tilt[1] += i16::from(grip.turns) * 15;
        }
        grip.orient(&mut next, index)?;
        if next == *craft {
            return Err("Already attached here");
        }
        let report = next.check();
        // Preserve the target's screen position while adding above the nose
        // or moving a piece from above the target.
        let lift = match target {
            First => report.size.axial * 0.5,
            Node { index: at, top } if at < craft.stack_len() => {
                let slot = at + usize::from(!top);
                if slot == 0 {
                    p.spec().height
                } else if matches!(source, Source::Existing(from) if from < slot) {
                    -p.spec().height
                } else {
                    0.
                }
            }
            _ => 0.,
        };
        let kind = match target {
            First => "Root",
            Rail(_) => "Rail",
            UnderRing(_) => "Retrofit",
            Surface { .. } => "Surface",
            Node { index, top } if ctrl && !craft.can_node(source, index, top, false) => "Insert",
            Node { .. } => "Node",
        };
        let copies = next.copies(index);
        let angle = next.degrees(index);
        let [x, yaw, z] = next.pose(index).unwrap().rotation;
        let y = work.y + 87.;
        g.rounded(rect(work.cx() - 176., y - 13., 352., 26.), 6., 0x0b2023ee);
        g.center(
            work.cx(),
            y - 8.,
            13.,
            MINT,
            MONO,
            format_args!("{kind} {copies}x  {angle} deg  XYZ {x} / {yaw} / {z}"),
        );
        Ok(Candidate {
            craft: next,
            index,
            report,
            lift,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_hit_is_local_to_the_translated_and_rotated_tank() {
        let mut craft = Craft::decode("KSP5 0 Fb").unwrap();
        let pose = klone::craft::Pose {
            offset: [120, 35, -70],
            rotation: [-8, 5, 18],
        };
        craft.set_pose(0, pose).unwrap();
        let report = craft.check();
        let camera = spatial::bay_camera(
            rect(0., 64., 1440., 790.),
            &spatial::Orbit::default(),
            report.size,
        );
        let host = report.instances()[0];
        let hit = host.point([0., -3.53, 1.7]);
        let cursor = project(&camera, hit);
        let tools = Tools {
            snap: false,
            ..Tools::default()
        };
        let (_, target) = wall(&camera, cursor, host, tools).unwrap();
        assert_eq!(
            target,
            Placement::Surface {
                host: 0,
                degrees: 0,
                offset: 63,
                copies: 2
            }
        );
        let (craft, _) = craft
            .placed(Source::New(Part::Radial), target, false)
            .unwrap();
        let rail = craft.check().instances()[1];
        let socket = rail.point([0., -0.8, -RAIL_DEPTH * 0.5]);
        assert!(socket.iter().zip(hit).all(|(a, b)| (a - b).abs() < 1e-5));
    }
}
