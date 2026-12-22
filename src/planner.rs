//! Editor state lives with the map. The flight controller only receives a
//! time target and a direction cue, never the preview impulse itself.
use super::*;
use klone::flight::Maneuver;
use map_camera::Projection;
use node_controls::{Action, Controls};
use node_geometry::Marker;

pub(super) const FOCUS_BUTTON: Rect = rect(12., 494., 228., 29.);

#[derive(Default)]
pub(super) struct Planner {
    nodes: Vec<Maneuver>,
    selected: usize,
    first: usize,
    dirty: bool,
    pub target: Option<(f64, Vec3)>,
    pub track: Track,
    drag_path: Track,
    dragging: Option<Point>,
    controls: Controls,
}

impl Planner {
    pub fn focus(&self) -> Option<(Vec3, Vec3, Body)> {
        let i = self.selected.checked_sub(self.first)?;
        let position = self.track.node_position(i)?;
        let center = self.track.node_center(i)?;
        Some((position, center, self.track.data.nodes[i].sample.body))
    }
    pub fn active(&self) -> bool {
        !self.nodes.is_empty()
    }
    pub fn preview_start(&self) -> Option<usize> {
        self.nodes[self.first..]
            .iter()
            .position(|n| n.magnitude() > 0.)
            .map(|i| i + 1)
            .filter(|&i| i <= self.track.data.nodes.len())
    }
    pub fn refresh(&mut self, f: &Flight, refresh: bool) {
        let first = self.nodes.partition_point(|n| n.time < f.time);
        if first != self.first || refresh || self.dirty {
            self.first = first;
            if first < self.nodes.len() {
                self.track.forecast(f, &self.nodes[first..]);
            } else {
                self.track.clear();
            }
            self.dirty = false;
        }
        // Keep the last inertial cue through the burn, even after its
        // epoch has passed and it no longer participates in predictions.
        if self.selected >= first {
            self.target = self
                .track
                .data
                .nodes
                .get(self.selected - first)
                .map(|state| {
                    let node = self.nodes[self.selected];
                    (node.time, state.delta_v(node))
                });
        }
    }
    pub fn insert(&mut self, node: Maneuver) {
        let at = self.nodes.partition_point(|n| n.time < node.time);
        self.nodes.insert(at, node);
        self.selected = at;
        self.changed();
    }
    fn changed(&mut self) {
        self.dirty = true;
        self.target = None;
        self.controls.reset_drag();
        self.dragging = None;
    }
    fn edit(&mut self, mut node: Maneuver, now: f64) {
        for component in [&mut node.prograde, &mut node.normal, &mut node.radial] {
            *component = component.clamp(-10_000., 10_000.);
        }
        if self.selected < self.first && self.nodes[self.selected].time != node.time {
            self.nodes[self.selected..self.first].rotate_left(1);
            self.selected = self.first - 1;
        }
        let prev = self
            .selected
            .checked_sub(1)
            .map_or(now, |i| self.nodes[i].time.max(now));
        let next = self
            .nodes
            .get(self.selected + 1)
            .map_or(f64::INFINITY, |n| n.time);
        if self.nodes[self.selected].time != node.time {
            node.time = node.time.clamp(prev, next.max(prev));
        }
        self.nodes[self.selected] = node;
        self.dirty = true;
    }

    fn marker<'a>(&self, i: usize, map: &'a Projection) -> Option<Marker<'a>> {
        let index = i.checked_sub(self.first)?;
        let state = self.track.data.nodes.get(index)?;
        Marker::new(
            map,
            self.track.node_position(index)?,
            state,
            i == self.selected,
        )
    }

    pub fn reserve(&self, tags: &mut Tags, map: &Projection, area: Rect) {
        if let Some(marker) = self.marker(self.selected, map)
            && area.has(marker.hub.p.0, marker.hub.p.1)
        {
            marker.reserve(tags);
        }
    }

    fn draw_nodes(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        map: &Projection,
    ) -> (Option<usize>, Action) {
        let mut hover = None;
        let mut action = Action::None;
        for i in self.first..self.nodes.len() {
            let Some(marker) = self.marker(i, map) else {
                continue;
            };
            let p = marker.hub.p;
            if !area.inset(-15.).has(p.0, p.1) {
                continue;
            }
            let selected = i == self.selected;
            let near = marker.hub.contains((g.mx, g.my), 3.);
            if near && (selected || hover.is_none()) {
                hover = Some(i);
            }
            if selected {
                action = self.controls.handles(g, &marker, i + 1, self.nodes[i]);
            } else {
                node_controls::draw_hub(g, &marker, i + 1, false);
            }
        }
        (hover, action)
    }

    pub fn interact(
        &mut self,
        g: &mut Canvas,
        view: Interaction<'_>,
        camera: &mut MapCamera,
    ) -> MapAction {
        let Interaction {
            area,
            map,
            frame,
            base,
            f,
            warping,
            apsis_hover,
        } = view;
        let cursor = (g.mx, g.my);
        let mut result = MapAction::None;
        let mut captured = false;
        if self.active() {
            let (hover, handles) = self.draw_nodes(g, area, map);
            let reached = self.selected >= self.first
                && self.selected - self.first < self.track.data.nodes.len();
            let panel =
                self.controls
                    .panel(g, &self.nodes, self.selected, f.time, warping, reached);
            captured = self.controls.captured(g) || g.over(FOCUS_BUTTON);
            let action = if g.hit(8) || g.hit(127) {
                Action::Remove
            } else if matches!(handles, Action::None) {
                panel
            } else {
                handles
            };
            if !matches!(action, Action::None) {
                captured = true;
                result = MapAction::Cancel;
            }
            match action {
                Action::None | Action::Cancel => {}
                Action::Warp => result = MapAction::Warp(self.nodes[self.selected].time),
                Action::Remove => {
                    self.nodes.remove(self.selected);
                    self.selected = self.selected.min(self.nodes.len().saturating_sub(1));
                    self.changed();
                }
                Action::Select(i) => {
                    self.selected = i;
                    self.changed();
                }
                Action::Edit(node) => self.edit(node, f.time),
            }
            if !captured
                && let Some(i) = hover
                && g.i.pressed
            {
                self.selected = i;
                self.changed();
                self.dragging = Some(cursor);
                let before = &self.nodes[self.first..i];
                self.drag_path.forecast(f, before);
                result = MapAction::Cancel;
            }
            if let Some(start) = self.dragging {
                captured = true;
                if distance_sq(start, cursor) > 4. && self.selected >= self.first {
                    self.drag_path.layout(frame);
                    if let Some(pick) =
                        self.drag_path
                            .pick(map, cursor, f.time, self.selected - self.first)
                    {
                        let mut node = self.nodes[self.selected];
                        node.time = pick.time;
                        self.edit(node, f.time);
                    }
                }
                if !g.i.down {
                    self.dragging = None;
                }
            }
            captured |= hover.is_some() && g.i.pressed;
        }
        if !captured
            && !camera.dragging()
            && g.over(area)
            && f.status == Status::Flying
            && !f.grounded()
        {
            let burn = self.preview_start();
            // Clicking an apsis label or marker selects the physical event
            // epoch, even if another branch is closer to the cursor.
            let snap = apsis_hover.filter(|(event, color)| {
                event.time > f.time
                    && (*color == PLAN
                        || burn.is_none_or(|n| event.time <= self.nodes[self.first + n - 1].time))
            });
            let candidate = if let Some((event, _)) = snap {
                Some(map_track::Pick {
                    point: cursor,
                    time: event.time,
                    distance_sq: 0.,
                })
            } else {
                let path = if burn.is_some() { &self.track } else { base };
                path.pick(map, cursor, f.time, 0)
            };
            if let Some(pick) = candidate.filter(|p| p.distance_sq <= 11. * 11.) {
                let (x, y) = pick.point;
                let time = pick.time;
                if apsis_hover.is_none() && !g.i.right_down {
                    g.ring(x, y, 5.5, 1.7, PLAN);
                    let r = rect(
                        (x + 12.).min(area.right() - 157.),
                        (y - 36.).max(area.y),
                        157.,
                        24.,
                    );
                    g.rounded(r, 5., DARK);
                    let t = (time - f.time).round() as u64;
                    g.center(
                        r.cx(),
                        r.y + 5.,
                        11.,
                        PLAN,
                        MONO,
                        format_args!("+ NODE  T-{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                    );
                }
                if g.i.pressed {
                    self.insert(Maneuver {
                        time,
                        ..Default::default()
                    });
                    captured = true;
                    result = MapAction::Cancel;
                }
            }
        }
        camera.navigate(g, area, captured);
        result
    }
}

pub(super) struct Interaction<'a> {
    pub area: Rect,
    pub map: &'a Projection,
    pub frame: Reference,
    pub f: &'a Flight,
    pub base: &'a Track,
    pub warping: bool,
    pub apsis_hover: Option<(Sample, Color)>,
}
