//! Screen-space sockets use the same projection as the mesh. Only a finite
//! capture radius can acquire a node. A hull wall uses an actual camera ray.
use super::*;
mod controls;
use astral_explorers::craft::{Instance, Placement, SYMMETRY};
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
    use astral_explorers::flight::Vec3;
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
    pub view: BayView,
}

impl Editor {
    // Number shortcuts prefer a free rail, then an axial end.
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
                    top: p.command() || p.chute() || ctrl && p.inline(),
                });
            }
            if ctrl && p.inline() && last > 0 {
                let index = self
                    .selected
                    .filter(|&i| i > 0 && i <= last)
                    .unwrap_or(last);
                return place(Node { index, top: true });
            }
            return place(if p.command() || p.chute() {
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
                    "Aim at a node or Ctrl to insert"
                } else {
                    e
                }
            });
        }
        let tank = instances
            .iter()
            .rev()
            .filter(|v| v.part.radial_host() && (v.column == 0 || Some(v.index) == self.selected))
            .max_by_key(|v| (Some(v.index) == self.selected, v.index))
            .ok_or("Attach to a tank or booster wall")?;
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
        match self.automatic(p, ctrl) {
            Ok((craft, index)) => {
                let report = craft.check();
                let mut view = self.view;
                if !self.craft.is_empty() && index <= view.root {
                    view.root += craft.stack_len() - self.craft.stack_len();
                }
                if index == 0 {
                    if self.craft.is_empty() {
                        view.tip = view.focus - floating::vec3(report.instances()[0].center());
                    } else {
                        view.tip.y += f64::from(p.spec().height);
                    }
                }
                self.commit_at(craft, report, Some(index), view);
            }
            Err(reason) => self.notify(reason),
        }
    }

    pub(super) fn placement_target(
        &self,
        g: &mut Canvas,
        work: Rect,
        camera: &Camera,
        grip: &Grip,
    ) -> Result<Candidate, PlacementError> {
        use Placement::*;
        let craft = &grip.lifted.craft;
        let report = &grip.lifted.report;
        let source = Source::Existing(grip.lifted.index);
        let p = craft.held_part(source).ok_or("Missing part")?;
        let ctrl = control(g);
        let nodes = self.tools.nodes(p, ctrl);
        let radial = self.tools.surface(p) && craft.can_surface(source);
        let mut best = 28.;
        let mut target = None;
        let mut surface = None;
        let cursor = (g.mx, g.my);
        for &v in report.instances() {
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
                        && report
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
            if ctrl && p.rail() && craft.direct_mount(v.index) {
                let (x, y) = project(camera, v.center());
                socket(x, y, UnderRing(v.index), GOLD);
            }
            if radial && v.part.rail() && !p.rail() && craft.open_rail(v.index) {
                let face = v.point([
                    0.,
                    -v.part.spec().height * 0.5,
                    v.part.spec().mount_depth * 0.5,
                ]);
                let (x, y) = project(camera, face);
                socket(x, y, Rail(v.index), BLUE);
            }
            if radial
                && v.part.radial_host()
                && let Some((t, point)) = wall(camera, cursor, v, self.tools)
                && surface.is_none_or(|(closest, _)| t < closest)
            {
                surface = Some((t, point));
            }
        }
        let target = if craft.is_empty() {
            if !p.axial() {
                return Err("Start with a stack part".into());
            }
            // New parts start a live vehicle anywhere in the work area.
            // A detached part can still be parked or returned to its socket.
            if matches!(grip.source, Source::Existing(_)) {
                let (x, y) = camera.socket(0.);
                let hot = (g.mx - x).hypot(g.my - y) < 64.;
                marker(g, x, y, MINT, hot);
                if !hot {
                    return Err("Click the green socket to restart the stack".into());
                }
            }
            First
        } else if let Some((x, y, point, color)) = target {
            marker(g, x, y, color, true);
            point
        } else if let Some((_, point)) = surface {
            point
        } else {
            return Err(PlacementError::Invalid(match (nodes, radial) {
                (true, true) => "Aim at a node or hull wall",
                (false, true) if p.rail() => "Aim at a tank or booster wall",
                (false, true) => "Aim at a hull wall or blue rail",
                _ if p.inline() && !ctrl => "Aim at a free node or hold Ctrl to insert",
                _ => "Aim at a compatible node",
            }));
        };
        let mut tilt = grip.tilt;
        if matches!(target, Rail(_) | UnderRing(_)) {
            tilt[1] += i16::from(grip.turns) * 15;
        }
        let (next, index) = craft.preview_placement(source, target, ctrl, grip.turns, tilt)?;
        let report = next.check();
        let mut view = grip.lifted.view;
        match target {
            First => {
                view.root = index;
                let point = camera.bay_point(g.mx, g.my, view.focus);
                view.tip = point - floating::vec3(report.instances()[index].center());
            }
            Node { index, top } if index + usize::from(!top) <= view.root => {
                // The graft can include other parts above or below the part held.
                let added = next.stack_len() - craft.stack_len();
                view.root += added;
                if index == 0 && top {
                    view.tip.y += f64::from(report.instances()[added].depth);
                }
            }
            _ => {}
        }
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
            view,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::RAIL_DEPTH;

    #[test]
    fn wall_hit_is_local_to_the_translated_and_rotated_tank() {
        let mut craft = Craft::decode("KSP7 0 Fb").unwrap();
        let pose = astral_explorers::craft::Pose {
            offset: [120, 35, -70],
            rotation: [-8, 5, 18],
        };
        craft.set_pose(0, pose).unwrap();
        let report = craft.check();
        let camera = BayView::assembly(report.size)
            .camera(rect(0., 64., 1440., 790.), &spatial::Orbit::bay());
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
