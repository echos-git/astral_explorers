//! One cached forecast, with a fixed map origin for each conic. SOI and
//! maneuver endpoints belong to both adjacent patches, so no line ever
//! interpolates across a change of reference frame or velocity.
use super::*;
use klone::flight::Forecast;
use map_camera::Projection;

#[derive(Default)]
pub(super) struct Track {
    pub data: Forecast,
    pub points: Vec<Vec3>,
    centers: Vec<Vec3>,
}

#[derive(Clone, Copy)]
pub(super) struct Pick {
    pub point: Point,
    pub time: f64,
    pub distance_sq: f32,
}

impl Track {
    pub fn forecast(&mut self, f: &Flight, nodes: &[Maneuver]) {
        f.forecast_into(&mut self.data, nodes);
        self.centers.clear();
    }
    pub fn clear(&mut self) {
        self.data.samples.clear();
        self.data.patches.clear();
        self.data.nodes.clear();
        self.points.clear();
        self.centers.clear();
    }
    /// Centers of future patches where the primary changes. These are
    /// map coordinates. No display translation feeds back into flight.
    pub fn encounters(&self) -> impl Iterator<Item = (Body, Vec3)> + '_ {
        self.data
            .patches
            .windows(2)
            .enumerate()
            .filter_map(|(i, pair)| {
                let old = self.data.samples[pair[0].samples.start].body;
                let new = self.data.samples[pair[1].samples.start].body;
                (old != new).then_some((new, self.centers[i + 1]))
            })
    }
    pub fn layout(&mut self, frame: Reference) {
        // Every following patch is anchored to the preceding endpoint.
        // A stationary first focus therefore keeps all local samples valid.
        let Some(start) = self.data.samples.first() else {
            return;
        };
        let mut center = frame.center(start.body);
        if self.centers.first() == Some(&center) {
            return;
        }
        self.centers.clear();
        self.points.clear();
        let mut previous = start.body;
        for patch in &self.data.patches {
            let samples = &self.data.samples[patch.samples.clone()];
            let first = samples[0];
            if previous != first.body {
                // Freeze each new primary at the transition. A translating
                // focus would distort the conic and detach its apsides.
                center = *self.points.last().unwrap() - first.local();
            }
            // A burn within an encounter inherits its existing focus.
            previous = first.body;
            self.centers.push(center);
            self.points
                .extend(samples.iter().map(|s| center + s.local()));
        }
    }
    pub fn node_center(&self, index: usize) -> Option<Vec3> {
        let patch = self
            .data
            .patches
            .iter()
            .position(|p| p.burns == index + 1)?;
        Some(self.centers[patch])
    }
    pub fn node_position(&self, index: usize) -> Option<Vec3> {
        let patch = self.data.patches.iter().find(|p| p.burns == index + 1)?;
        Some(self.points[patch.samples.start])
    }
    pub fn impact(&self) -> Option<Vec3> {
        let end = self.data.samples.last()?;
        (end.local_radius() <= end.body.radius() + 1.).then(|| *self.points.last().unwrap())
    }
    pub fn closed(&self, f: &Flight) -> bool {
        self.data.patches.len() == 1
            && f.orbit().period.is_some_and(|p| {
                self.data.samples.last().unwrap().time - self.data.samples[0].time >= p - 1e-6
            })
            && f.orbit_bounds().is_some()
    }

    /// Invert perspective on the closest visible chord. Screen distance alone
    /// isn't proportional to elapsed time when the endpoints differ in depth.
    pub fn pick(
        &self,
        map: &Projection,
        cursor: Point,
        now: f64,
        min_burns: usize,
    ) -> Option<Pick> {
        let mut best = None;
        let mut limit = f32::INFINITY;
        for patch in &self.data.patches {
            if patch.burns < min_burns {
                continue;
            }
            let mut last: Option<Point> = None;
            for i in patch.samples.clone() {
                let p = self.points[i];
                let next = map.project(p);
                if let (Some(a), Some(b)) = (last, next) {
                    let t1 = self.data.samples[i].time;
                    if t1 > now {
                        let dx: f32 = b.0 - a.0;
                        let dy = b.1 - a.1;
                        let u = (((cursor.0 - a.0) * dx + (cursor.1 - a.1) * dy)
                            / (dx * dx + dy * dy).max(1e-8))
                        .clamp(0., 1.);
                        let point = (a.0 + u * dx, a.1 + u * dy);
                        let d = distance_sq(point, cursor);
                        if d < limit {
                            let start = self.data.samples[i - 1].time;
                            let za = map.view_point(self.points[i - 1]).z;
                            let zb = map.view_point(p).z;
                            let w = f64::from(u);
                            let fraction = w * za / (w * za + (1. - w) * zb);
                            let time = start + fraction * (t1 - start);
                            if time > now {
                                limit = d;
                                best = Some(Pick {
                                    point,
                                    time,
                                    distance_sq: d,
                                });
                            }
                        }
                    }
                }
                last = next;
            }
        }
        best
    }

    pub fn plot(
        &self,
        g: &mut Canvas,
        view: &View,
        pins: &mut Vec<apsis_ui::Pair>,
        first_burn: usize,
    ) {
        let map = view.map;
        let mut phase = 0.;
        for (index, patch) in self.data.patches.iter().enumerate() {
            if patch.burns < first_burn {
                continue;
            }
            let planned = first_burn != 0;
            let center = self.centers[index];
            let color = if planned {
                PLAN
            } else if index == 0 {
                ORBIT
            } else {
                PATCH
            };
            let mut previous = None;
            if index == 0 {
                previous = Some(view.origin);
            }
            for i in patch.samples.clone() {
                if self.data.samples[i].time < view.now {
                    continue;
                }
                let next = map.view_point(self.points[i]);
                if let Some(last) = previous
                    && let Some((a, b)) = map.segment(g, last, next)
                {
                    let behind = map.occluded((last + next) * 0.5, &view.disks);
                    let c = if behind { alpha(color, 165) } else { color };
                    if planned {
                        dashed(g, a, b, c, &mut phase);
                    } else {
                        g.line(a, b, 2.7, 0x02091688);
                        g.line(a, b, if behind { 1.05 } else { 1.55 }, c);
                    }
                }
                previous = Some(next);
            }
            let points = [patch.apsides.apo, patch.apsides.peri].map(|pin| {
                pin.filter(|s| s.time >= view.now)
                    .and_then(|s| map.project(center + s.local()).map(|p| (p, s)))
            });
            if points.iter().any(Option::is_some) {
                pins.push(apsis_ui::Pair {
                    points,
                    color,
                    primary: index == 0 && !planned,
                });
            }
        }
    }
}

pub(super) struct View<'a> {
    pub map: &'a Projection,
    pub disks: [(Vec3, f64); 2],
    pub origin: Vec3,
    pub now: f64,
}

fn dashed(g: &mut Canvas, a: Point, b: Point, color: Color, phase: &mut f32) {
    const PERIOD: f32 = 11.;
    let length = distance_sq(a, b).sqrt();
    if length < 1e-5 {
        return;
    }
    let point = |s: f32| {
        (
            a.0 + (b.0 - a.0) * s / length,
            a.1 + (b.1 - a.1) * s / length,
        )
    };
    let mut d = -*phase;
    while d < length {
        let end = (d + 7.).min(length);
        if end > 0. {
            let p = point(d.max(0.));
            let q = point(end);
            g.line(p, q, 3., 0x100f09a0);
            g.line(p, q, 1.65, color);
        }
        d += PERIOD;
    }
    *phase = (*phase + length) % PERIOD;
}
