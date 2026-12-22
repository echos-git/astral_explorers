//! Perspective chart. Samples and markers use the same camera and reference frame.
#[path = "apsis_ui.rs"]
mod apsis_ui;
#[path = "map_camera.rs"]
mod map_camera;
#[path = "map_track.rs"]
mod map_track;
#[path = "node_controls.rs"]
mod node_controls;
#[path = "node_geometry.rs"]
mod node_geometry;
#[path = "planner.rs"]
mod planner;
use crate::{draw::*, mission::MapAction};
use klone::flight::{
    ATMOSPHERE, Body, Flight, LUNE_ORBIT, LUNE_RADIUS, LUNE_SOI, Maneuver, Sample, Status,
    VALE_RADIUS, Vec3, lune_pos,
};
use map_camera::MapCamera;
use map_track::Track;
use planner::Planner;

const PLAN: Color = 0xffbf47ff;
const ORBIT: Color = 0x54efffff;
const PATCH: Color = 0xc6a0ffff;
const TRAIL: Color = 0xa1bdd6da;
const DARK: Color = 0x071019ee;
type Point = (f32, f32);

#[derive(Default, Clone, Copy, PartialEq)]
enum Focus {
    #[default]
    Path,
    Body,
    System,
    Node,
}

pub struct Chart {
    pub(crate) camera: MapCamera,
    planner: Planner,
    pins: Vec<apsis_ui::Pair>,
    tags: Tags,
    focus: Focus,
    flown: Vec<Sample>,
    spacing: f64,
    coast: Track,
    dirty: bool,
    forecast_source: Option<(usize, klone::flight::Gear, Option<f64>)>,
}

impl Default for Chart {
    fn default() -> Self {
        Self {
            camera: MapCamera::default(),
            planner: Planner::default(),
            pins: Vec::new(),
            tags: Tags::default(),
            focus: Focus::Path,
            flown: Vec::with_capacity(1024),
            spacing: 10.,
            coast: Track::default(),
            dirty: true,
            forecast_source: None,
        }
    }
}

impl Chart {
    pub fn record(&mut self, f: &Flight) {
        // A burn or atmospheric drag invalidates even a hidden map's forecast.
        self.dirty |= f.throttle > 0.
            || f.status != Status::Flying
            || (f.body == Body::Vale && f.pos.dot(f.pos) < (VALE_RADIUS + ATMOSPHERE).powi(2));
        let now = f.sample();
        if let Some(last) = self.flown.last()
            && last.body == now.body
        {
            let delta = now.pos - last.pos;
            if delta.dot(delta) < self.spacing * self.spacing {
                return;
            }
        }
        if self.flown.len() == 1024 {
            for i in 1..512 {
                self.flown[i] = self.flown[2 * i];
            }
            self.flown.truncate(512);
            self.spacing *= 2.;
        }
        self.flown.push(now);
    }

    pub fn target(&self) -> Option<(f64, Vec3)> {
        self.planner.target
    }
    pub(crate) fn add_node(&mut self, node: Maneuver) {
        self.planner.insert(node);
    }
    pub(crate) fn focus_node(&mut self) {
        self.focus = Focus::Node;
        self.camera.release_focus();
    }
    pub fn draw(&mut self, g: &mut Canvas, f: &Flight, warping: bool) -> MapAction {
        let area = rect(210., 105., g.w - 415., g.h - 350.);
        if g.hit(b'C') {
            self.camera = MapCamera::default();
            self.focus = Focus::Path;
        }
        // Coasting does not invalidate an epoch. Extend the forecast when
        // an apsis passes or the moving start leaves a visible gap.
        let data = &self.coast.data;
        let passed = data.patches.first().is_some_and(|p| {
            [p.apsides.apo, p.apsides.peri]
                .into_iter()
                .flatten()
                .any(|s| s.time < f.time)
        });
        // A cut can move the surviving center of mass during a coast.
        // Deploying gear changes impact time even on an unchanged orbit.
        let source = (f.stages().len(), f.gear(), f.coast_epoch());
        let refresh = self.forecast_source != Some(source)
            || self.dirty
            || passed
            || data.samples.first().is_none_or(|s| {
                s.body != f.body
                    || f.time - s.time
                        > ((data.samples.last().unwrap().time - s.time) * 0.012).clamp(1., 120.)
            });
        if refresh {
            self.coast.forecast(f, &[]);
            self.forecast_source = Some(source);
            self.dirty = false;
        }
        self.planner.refresh(f, refresh);
        let first_burn = self.planner.preview_start();
        let mut frame = Reference::new(f, self.focus);
        self.coast.layout(frame);
        self.planner.track.layout(frame);
        frame.entry = self
            .planner
            .track
            .encounters()
            .chain(self.coast.encounters())
            .find_map(|(body, center)| (body == Body::Lune).then_some(center));
        frame.node = self.planner.focus();
        if self.focus == Focus::Node && frame.node.is_none() {
            self.focus = Focus::Path;
            self.camera.release_focus();
        }
        let closed = self.coast.closed(f);
        let fit = if first_burn.is_some() {
            &self.planner.track
        } else {
            &self.coast
        };
        let start = fit.data.samples.partition_point(|s| s.time <= f.time);
        let map = self.camera.view(
            area,
            self.focus,
            frame,
            f,
            &fit.points[start..],
            closed && first_burn.is_none(),
        );
        // In node focus, draw the moon at the predicted encounter so a
        // close-up can be inspected against its surface.
        let mut rendered = frame;
        if let Some((_, center, body)) = frame.node
            && self.focus == Focus::Node
        {
            match body {
                Body::Lune => rendered.lune = center,
                Body::Vale => rendered.vale = center,
            }
        }
        map.submit(g, rendered, f.time);
        let here = frame.position(f.sample());
        let ship = map.project(here);
        if !frame.lunar && map.scale * LUNE_ORBIT < g.w as f64 * 6. {
            let mut last = map.view_point(frame.vale + Vec3::Y * LUNE_ORBIT);
            for i in 1..=256 {
                let (x, y) = (i as f64 * std::f64::consts::TAU / 256.).sin_cos();
                let p = map.view_point(frame.vale + Vec3::new(x, y, 0.) * LUNE_ORBIT);
                if let Some((a, b)) = map.segment(g, last, p) {
                    g.line(a, b, 0.9, 0x869abb72);
                }
                last = p;
            }
        }
        // Show the future disc and transition outline without text pinned
        // to either of them. A different plan can have a different encounter.
        let mut moon = rendered.lune;
        let mut vale = rendered.vale;
        for (body, center) in self.coast.encounters().chain(
            self.planner
                .track
                .encounters()
                .filter(|_| first_burn.is_some()),
        ) {
            let last = if body == Body::Lune {
                &mut moon
            } else {
                &mut vale
            };
            if (center - *last).len() * map.scale > 1.
                && (center - rendered.center(body)).len() * map.scale > 1.
            {
                map.sphere_outline(g, center, body.radius(), false);
            }
            *last = center;
        }
        map.sphere_outline(g, moon, LUNE_SOI, true);
        let disks = [
            (map.view_point(rendered.vale), VALE_RADIUS),
            (map.view_point(rendered.lune), LUNE_RADIUS),
        ];
        let origin = map.view_point(here);
        let view = map_track::View {
            map: &map,
            disks,
            origin,
            now: f.time,
        };
        let mut last = origin;
        for &s in self.flown.iter().rev() {
            let next = map.view_point(if f.body == Body::Lune {
                s.pos - lune_pos(s.time) + frame.lune
            } else {
                s.pos + frame.vale
            });
            if let Some((a, b)) = map.segment(g, last, next) {
                if distance_sq(a, b) < 2. {
                    continue;
                }
                g.line(
                    a,
                    b,
                    0.95,
                    if map.occluded((last + next) * 0.5, &disks) {
                        alpha(TRAIL, 95)
                    } else {
                        TRAIL
                    },
                );
            }
            last = next;
        }
        self.pins.clear();
        self.coast.plot(g, &view, &mut self.pins, 0);
        if closed
            && let Some(&last) = self.coast.points.last()
            && let Some((a, b)) = map.segment(g, map.view_point(last), origin)
        {
            g.line(a, b, 1.4, ORBIT);
        }
        if let Some(burn) = first_burn {
            self.planner.track.plot(g, &view, &mut self.pins, burn);
        }
        let tags = &mut self.tags;
        tags.used.clear();
        if self.planner.active() {
            tags.reserve(rect(10., 100., 233., 390.));
            self.planner.reserve(tags, &map, area);
        }
        if let Some(p) = ship {
            let i = self
                .coast
                .data
                .samples
                .partition_point(|s| s.time <= f.time);
            let heading = self
                .coast
                .points
                .get(i)
                .and_then(|&s| map.project(s))
                .or_else(|| map.project(here + f.direction() * (25. / map.scale)))
                .unwrap_or(p);
            spacecraft(g, p, heading);
        }
        let apsis_hover = apsis_ui::draw(g, area, tags, &self.pins, f.time, ship);
        if let Some(p) = ship {
            tags.reserve(rect(p.0 - 16., p.1 - 16., 32., 32.));
        }
        for impact in [
            self.coast.impact(),
            first_burn.and_then(|_| self.planner.track.impact()),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(p) = map.project(impact)
                && ship.is_none_or(|q| distance_sq(p, q) > 1024.)
            {
                marker(g, p, RED);
                tags.callout(g, area, p, "IMPACT", RED);
            }
        }
        for (c, r, name) in [
            (rendered.vale, VALE_RADIUS, "VALE"),
            (rendered.lune, LUNE_RADIUS, "LUNE"),
        ] {
            if let Some(p) = map.project(c) {
                if map.radius(c, r) < 3. {
                    g.circle(p.0, p.1, 3., MUTED);
                }
                tags.callout(g, area, p, name, WHITE);
            }
        }
        let flow = planner::Interaction {
            area,
            map: &map,
            frame,
            f,
            base: &self.coast,
            warping,
            apsis_hover,
        };
        let action = self.planner.interact(g, flow, &mut self.camera);
        if !self.planner.active() && f.status == Status::Flying && !f.grounded() {
            let hint = rect(14., 107., 213., 30.);
            g.rounded(hint, 5., DARK);
            g.center(
                hint.cx(),
                hint.y + 7.,
                12.,
                MUTED,
                NORMAL,
                "Click a path to add a maneuver",
            );
        }
        if frame.node.is_some() && self.planner.active() {
            let active = self.focus == Focus::Node;
            if key(
                g,
                planner::FOCUS_BUTTON,
                if active {
                    "RETURN TO PATH   N"
                } else {
                    "FOCUS NODE   N"
                },
                active,
            ) || g.hit(b'N')
            {
                if active {
                    self.focus = Focus::Path;
                    self.camera.release_focus();
                } else {
                    self.focus_node();
                }
            }
        }
        self.panel(g, f, self.coast.data.samples.last().copied(), map.scale);
        action
    }
}

trait Radius {
    fn local(self) -> Vec3;
    fn local_radius(self) -> f64;
}
impl Radius for Sample {
    fn local(self) -> Vec3 {
        match self.body {
            Body::Vale => self.pos,
            Body::Lune => self.pos - lune_pos(self.time),
        }
    }
    fn local_radius(self) -> f64 {
        self.local().len()
    }
}

/// In Lune's frame subtract the moving origin at *each sample's own epoch*.
/// For an inbound patch anchor that relative conic at the future SOI entry,
/// so its first point coincides with the last point about Vale.
#[derive(Clone, Copy)]
struct Reference {
    vale: Vec3,
    lune: Vec3,
    lunar: bool,
    entry: Option<Vec3>,
    node: Option<(Vec3, Vec3, Body)>,
}
impl Reference {
    fn new(f: &Flight, focus: Focus) -> Self {
        let lunar = f.body == Body::Lune && focus != Focus::System;
        let now = lune_pos(f.time);
        Self {
            vale: if lunar { Vec3::ZERO - now } else { Vec3::ZERO },
            lune: if lunar { Vec3::ZERO } else { now },
            lunar,
            node: None,
            entry: None,
        }
    }
    fn center(self, body: Body) -> Vec3 {
        match body {
            Body::Vale => self.vale,
            Body::Lune => self.lune,
        }
    }
    fn position(self, s: Sample) -> Vec3 {
        self.center(s.body) + s.local()
    }
}

fn distance_sq(a: Point, b: Point) -> f32 {
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)
}

fn marker(g: &mut Canvas, p: Point, color: Color) {
    g.circle(p.0, p.1, 6., DARK);
    g.ring(p.0, p.1, 4., 2.2, color);
}

fn spacecraft(g: &mut Canvas, (x, y): Point, heading: Point) {
    let (s, c) = (heading.1 - y).atan2(heading.0 - x).sin_cos();
    let vertex = |a: f32, b: f32| (x + c * a - s * b, y + s * a + c * b);
    g.circle(x, y, 14., DARK);
    g.ring(x, y, 14., 1.5, GOLD);
    for side in [-1., 1.] {
        g.triangle(
            vertex(11., 0.),
            vertex(-8., 7. * side),
            vertex(-4., 0.),
            GOLD,
        );
    }
}

#[derive(Default)]
struct Tags {
    used: Vec<Rect>,
}
impl Tags {
    fn reserve(&mut self, r: Rect) {
        self.used.push(r);
    }
    fn callout(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        (x, y): Point,
        label: &str,
        color: Color,
    ) -> Option<Rect> {
        let w = 16. + 8. * label.len() as f32;
        let area = area.inset(-8.);
        for (dx, dy) in [
            (15., -35.),
            (15., 13.),
            (-15. - w, -35.),
            (-15. - w, 13.),
            (-w * 0.5, -54.),
            (-w * 0.5, 32.),
            (86., -11.),
            (-86. - w, -11.),
            (65., -87.),
            (-65. - w, -87.),
            (65., 65.),
            (-65. - w, 65.),
            (-w * 0.5, -108.),
            (-w * 0.5, 86.),
        ] {
            let r = rect(x + dx, y + dy, w, 22.);
            if !area.has(r.x, r.y)
                || !area.has(r.right(), r.bottom())
                || self.used.iter().any(|old| {
                    r.x < old.right()
                        && r.right() > old.x
                        && r.y < old.bottom()
                        && r.bottom() > old.y
                })
            {
                continue;
            }
            self.reserve(r.inset(-3.));
            let anchor = (x.clamp(r.x + 4., r.right() - 4.), y.clamp(r.y, r.bottom()));
            let d = (anchor.0 - x).hypot(anchor.1 - y).max(1.);
            let start = (x + 6. * (anchor.0 - x) / d, y + 6. * (anchor.1 - y) / d);
            g.line(start, anchor, 2., DARK);
            g.line(start, anchor, 0.9, alpha(color, 185));
            g.rounded(r, 4., DARK);
            g.center(r.cx(), r.y + 3., 13., color, MONO, label);
            return Some(r);
        }
        None
    }
}

impl Chart {
    fn panel(&mut self, g: &mut Canvas, f: &Flight, end: Option<Sample>, scale: f64) {
        let r = rect(g.w - 205., 100., 191., 430.);
        let (x, y) = (r.x + 11., r.y);
        let local = if f.body == Body::Vale { "VALE" } else { "LUNE" };
        panel(g, r);
        for x in [r.x + 14., r.right() - 14.] {
            screw(g, x, y + 17.);
        }
        g.center(r.cx(), y + 10., 13., WHITE, BOLD, "ORBITAL MAP");
        for (i, (focus, label)) in [
            (Focus::Path, "PATH"),
            (Focus::Body, local),
            (Focus::System, "SYSTEM"),
        ]
        .into_iter()
        .enumerate()
        {
            let k = rect(
                x + i as f32 * 54.,
                y + 35.,
                if i == 2 { 61. } else { 51. },
                31.,
            );
            if key(g, k, label, self.focus == focus) {
                self.focus = focus;
                self.camera.release_focus();
            }
        }
        let elements = f.orbit();
        well(g, rect(x, y + 75., 169., 182.));
        g.txt(
            x + 10.,
            y + 84.,
            12.,
            GOLD,
            MONO,
            format_args!("PRIMARY     {local}"),
        );
        for (i, (label, altitude)) in [
            ("APOAPSIS", elements.apoapsis),
            ("PERIAPSIS", Some(elements.periapsis)),
        ]
        .into_iter()
        .enumerate()
        {
            let a = y + 108. + i as f32 * 50.;
            g.txt(x + 10., a, 11., MUTED, BOLD, label);
            let color = if altitude.is_some_and(|h| h < 0.) {
                RED
            } else {
                ORBIT
            };
            let pos = (x + 158., a + 14.);
            match altitude {
                Some(h) if h.abs() < 1000. => {
                    g.right(pos.0, pos.1, 18., color, MONO, format_args!("{h:.0} m"))
                }
                Some(h) => g.right(
                    pos.0,
                    pos.1,
                    18.,
                    color,
                    MONO,
                    format_args!("{:.1} km", h / 1000.),
                ),
                None => g.right(pos.0, pos.1, 17., color, MONO, "Unbound"),
            }
        }
        g.txt(x + 10., y + 208., 11., MUTED, BOLD, "INCLINATION");
        g.right(
            x + 158.,
            y + 222.,
            18.,
            ORBIT,
            MONO,
            format_args!("{:.2} deg", elements.inclination),
        );
        let impact = end.filter(|s| s.local_radius() < s.body.radius() + 1.);
        let (caption, seconds, color) = if let Some(s) = impact
            && !f.grounded()
        {
            ("IMPACT IN", Some(s.time - f.time), RED)
        } else {
            ("ORBIT PERIOD", elements.period, ORBIT)
        };
        well(g, rect(x, y + 263., 169., 52.));
        g.txt(x + 10., y + 270., 11., MUTED, BOLD, caption);
        if let Some(seconds) = seconds {
            let t = seconds.round() as u64;
            g.right(
                x + 158.,
                y + 285.,
                18.,
                color,
                MONO,
                format_args!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
            );
        } else {
            g.right(x + 158., y + 285., 18., color, MONO, "--");
        }
        for (i, (color, name)) in [
            (ORBIT, "Coast prediction"),
            (PATCH, "Next patch"),
            (PLAN, "After maneuver"),
            (TRAIL, "Flown"),
        ]
        .into_iter()
        .enumerate()
        {
            let line_y = y + 325. + 17. * i as f32;
            if color == PLAN {
                for offset in [5., 14., 23.] {
                    g.line((x + offset, line_y), (x + offset + 6., line_y), 1.6, color);
                }
            } else {
                g.line(
                    (x + 5., line_y),
                    (x + 30., line_y),
                    if color == TRAIL { 0.95 } else { 1.55 },
                    color,
                );
            }
            g.txt(x + 40., line_y - 8., 13., WHITE, NORMAL, name);
        }
        if key(g, rect(x, y + 388., 33., 30.), "-", false) {
            self.camera.magnify(1. / 1.8);
        }
        if key(g, rect(x + 136., y + 388., 33., 30.), "+", false) {
            self.camera.magnify(1.8);
        }
        if key(g, rect(x + 37., y + 388., 95., 30.), "RESET   C", false) {
            self.focus = Focus::Path;
            self.camera = MapCamera::default();
        }
        // The perspective ruler measures distance in the plane of the pivot.
        let target = 135. / scale;
        let unit = 10_f64.powf(target.log10().floor());
        let length = unit
            * if target >= 5. * unit {
                5.
            } else if target >= 2. * unit {
                2.
            } else {
                1.
            };
        let width = (length * scale) as f32;
        let center = r.cx();
        let y = r.bottom() + 45.;
        g.rounded(rect(x, y - 29., 169., 41.), 6., DARK);
        for edge in [center - width * 0.5, center + width * 0.5] {
            g.line((edge, y - 5.), (edge, y + 4.), 1.6, WHITE);
        }
        g.line(
            (center - width * 0.5, y),
            (center + width * 0.5, y),
            1.6,
            WHITE,
        );
        if length >= 1000. {
            g.center(
                center,
                y - 24.,
                13.,
                WHITE,
                MONO,
                format_args!("{:.0} km", length / 1000.),
            );
        } else {
            g.center(
                center,
                y - 24.,
                13.,
                WHITE,
                MONO,
                format_args!("{length:.0} m"),
            );
        }
    }
}
