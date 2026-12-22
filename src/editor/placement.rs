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
    snap: bool,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            copies: 2,
            snap: true,
        }
    }
}

impl Tools {
    pub(super) fn grab_ring(&mut self, copies: u8) {
        self.copies = copies;
    }
    pub(super) fn bounds(w: f32) -> Rect {
        rect(w * 0.5 - 272., TOP + 14., 544., 48.)
    }
    pub(super) fn draw(&mut self, g: &mut Canvas) {
        let r = Self::bounds(g.w);
        panel(g, r);
        let y = r.y + 8.;
        let x = r.x + 9.;
        let mode = match self.mode {
            Mode::Auto => "Auto",
            Mode::Nodes => "Nodes",
            Mode::Surface => "Surface",
        };
        if key(
            g,
            rect(x, y, 112., 32.),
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
        g.txt(x + 127., y + 9., 12., WHITE, BOLD, "Symmetry");
        for (j, copies) in SYMMETRY.into_iter().enumerate() {
            if key(
                g,
                rect(x + 199. + j as f32 * 37., y, 35., 32.),
                format_args!("{copies}x"),
                self.copies == copies,
            ) {
                self.copies = copies;
            }
        }
        if key(
            g,
            rect(x + 430., y, 96., 32.),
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

// Front intersection of the cursor ray with the finite cylinder. Allow
// a small screen-space margin so the edge is easy to hit side-on.
fn wall(
    camera: &Camera,
    cursor: (f32, f32),
    tank: Instance,
    tools: Tools,
) -> Option<(f64, Placement)> {
    let (o, d) = camera.ray(cursor.0, cursor.1);
    let r = f64::from(tank.part.spec().width) * 0.5;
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
    if depth < tank.depth || depth > tank.bottom() {
        return None;
    }
    let angle = hit.x.atan2(hit.z) as f32;
    let (s, cos) = angle.sin_cos();
    let (x, y) = camera.project(s * r as f32, depth, cos * r as f32);
    if (cursor.0 - x).hypot(cursor.1 - y) > 15. {
        return None;
    }
    let angle_step = if tools.snap { 15. } else { 1. };
    let degrees = (((angle - tank.angle).to_degrees() / angle_step).round() * angle_step)
        .rem_euclid(360.) as u16;
    let half = tank.part.spec().height * 50.;
    let step = if tools.snap { 10. } else { 1. };
    let position = (((depth - tank.depth) * 100. - half) / step).round() * step;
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
            && p == Part::Radial
            && let Some(index) = self.selected.filter(|&i| c.direct_mount(i))
        {
            return place(UnderRing(index));
        }
        if self.tools.surface(p) && p != Part::Radial {
            if let Some(i) = self.selected.filter(|&i| c.open_rail(i)) {
                return place(Rail(i));
            }
            if p == Part::Booster
                && let Some(v) = instances.iter().rev().find(|v| c.open_rail(v.index))
            {
                return place(Rail(v.index));
            }
        }
        if self.tools.nodes(p, ctrl) {
            if let Some(index) = self
                .selected
                .filter(|&i| i > last && c.part(i).is_some_and(Part::axial))
            {
                return place(Node {
                    index,
                    top: p == Part::Capsule || ctrl && p.inline(),
                });
            }
            if ctrl && p.inline() && last > 0 {
                let index = self
                    .selected
                    .filter(|&i| i > 0 && i <= last)
                    .unwrap_or(last);
                return place(Node { index, top: true });
            }
            return place(if p == Part::Capsule {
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
        let offset = if tank.part == Part::Core && !p.tank() {
            152
        } else {
            0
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
        source: Source,
        turns: u8,
    ) -> Result<Candidate, &'static str> {
        use Placement::*;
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
                    let (x, y) = camera.project(v.x, if top { v.depth } else { v.bottom() }, v.z);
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
            if ctrl && source == Source::New(Part::Radial) && craft.direct_mount(v.index) {
                let (x, y) = camera.project(v.x, (v.depth + v.bottom()) * 0.5, v.z);
                socket(x, y, UnderRing(v.index), GOLD);
            }
            if radial && v.part == Part::Radial && p != Part::Radial && craft.open_rail(v.index) {
                let (s, c) = v.angle.sin_cos();
                let (x, y) = camera.project(
                    v.x + s * RAIL_DEPTH * 0.5,
                    (v.depth + v.bottom()) * 0.5,
                    v.z + c * RAIL_DEPTH * 0.5,
                );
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
            First
        } else if let Some((x, y, point, color)) = target {
            marker(g, x, y, color, true);
            point
        } else if let Some((_, point)) = surface {
            point
        } else {
            return Err(match (nodes, radial) {
                (true, true) => "Aim at a node or tank wall",
                (false, true) if p == Part::Radial => "Aim at a tank wall",
                (false, true) => "Aim at a tank wall or blue rail",
                _ if p.inline() && !ctrl => "Aim at a free node or hold Ctrl to insert",
                _ => "Aim at a compatible node",
            });
        };
        let (next, index) = craft.placed_rotated(source, target, ctrl, turns)?;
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
        let y = work.y + 87.;
        g.rounded(rect(work.cx() - 176., y - 13., 352., 26.), 6., 0x0b2023ee);
        g.center(
            work.cx(),
            y - 8.,
            13.,
            MINT,
            MONO,
            format_args!("{kind}  {copies}x   {angle} deg   Release to fit"),
        );
        Ok(Candidate {
            craft: next,
            index,
            report,
            lift,
        })
    }
}
