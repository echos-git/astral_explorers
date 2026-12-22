//! One cached forecast, with a fixed map origin for each conic. SOI and
//! maneuver endpoints belong to both adjacent patches, so no line ever
//! interpolates across a change of reference frame or velocity.
use super::*;
use klone::flight::Forecast;
use map_camera::{CurvePoint, Projection};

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

pub(super) struct Encounter {
    pub body: Body,
    pub center: Vec3,
    pub crossing: Vec3,
    pub burns: usize,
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
        self.data.impact = None;
        self.points.clear();
        self.centers.clear();
    }
    /// Centers of future patches where the primary changes. These are
    /// map coordinates. No display translation feeds back into flight.
    pub fn encounters(&self) -> impl Iterator<Item = Encounter> + '_ {
        self.data
            .patches
            .windows(2)
            .enumerate()
            .filter_map(|(i, pair)| {
                let old = self.data.samples[pair[0].samples.start].body;
                let next = &pair[1];
                let body = self.data.samples[next.samples.start].body;
                (old != body).then(|| Encounter {
                    body,
                    center: self.centers[i + 1],
                    crossing: self.points[next.samples.start],
                    burns: next.burns,
                })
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
        self.data.impact?;
        self.points.last().copied()
    }
    pub fn closed(&self, f: &Flight) -> bool {
        self.data.patches.len() == 1
            && f.orbit().period.is_some_and(|p| {
                self.data.samples.last().unwrap().time - self.data.samples[0].time >= p - 1e-6
            })
            && f.orbit_bounds().is_some()
    }

    /// Plotting and picking share the same time-stamped, camera-space chords.
    /// Never sample across a burn or a change of primary.
    fn trace(
        &self,
        map: &Projection,
        viewport: Rect,
        index: usize,
        ship: Sample,
        closed: bool,
        mut emit: impl FnMut(CurvePoint, CurvePoint),
    ) {
        let patch = &self.data.patches[index];
        let samples = &self.data.samples[patch.samples.clone()];
        let center = self.centers[index];
        let point = |s: Sample| CurvePoint {
            t: s.time,
            p: map.view_point(center + s.local()),
            v: map.view_vector(if s.body == Body::Lune {
                s.vel - klone::flight::lune_vel(s.time)
            } else {
                s.vel
            }),
        };
        let mut arc = |a: Sample, b: Sample, offset: f64| {
            let shift = |p: CurvePoint| CurvePoint {
                t: p.t + offset,
                ..p
            };
            map.trace(
                viewport,
                [point(a), point(b)],
                |t| a.coast_at(t).map(point),
                |u, v| emit(shift(u), shift(v)),
            );
        };
        let first = samples.partition_point(|s| s.time <= ship.time);
        if first > 0 && first < samples.len() {
            // At a node scheduled for this instant, the outgoing patch
            // already has its post-burn velocity. The live craft does not.
            let from = if index == 0 { ship } else { samples[first - 1] };
            arc(from, samples[first], 0.);
        }
        for pair in samples[first..].windows(2) {
            arc(pair[0], pair[1], 0.);
        }
        if closed && first > 0 {
            // The forecast can be several seconds old. Wrap its elapsed
            // prefix into the next revolution instead of drawing a straight
            // line from the cached endpoint back to the moving ship.
            let period = samples.last().unwrap().time - samples[0].time;
            for pair in samples[..first].windows(2) {
                arc(pair[0], pair[1], period);
            }
            if samples[first - 1].time < ship.time {
                arc(samples[first - 1], ship, period);
            }
        }
    }

    /// Invert perspective on the closest visible chord. Screen distance alone
    /// isn't proportional to elapsed time when the endpoints differ in depth.
    pub fn pick(&self, map: &Projection, g: &Canvas, f: &Flight, min_burns: usize) -> Option<Pick> {
        let cursor = (g.mx, g.my);
        let viewport = rect(0., 0., g.w, g.h);
        let mut best = None;
        let mut limit = f32::INFINITY;
        let closed = self.closed(f);
        for (i, patch) in self.data.patches.iter().enumerate() {
            if patch.burns < min_burns {
                continue;
            }
            self.trace(map, viewport, i, f.sample(), closed, |a, b| {
                if a.p.z < map.near || b.p.z < map.near {
                    return;
                }
                let (x, y) = map.screen(a.p);
                let (bx, by) = map.screen(b.p);
                let (dx, dy) = (bx - x, by - y);
                let u = (((cursor.0 - x) * dx + (cursor.1 - y) * dy)
                    / (dx * dx + dy * dy).max(1e-8))
                .clamp(0., 1.);
                let point = (x + u * dx, y + u * dy);
                let d = distance_sq(point, cursor);
                if d < limit {
                    let w = f64::from(u);
                    let fraction = w * a.p.z / (w * a.p.z + (1. - w) * b.p.z);
                    let time = a.t + fraction * (b.t - a.t);
                    if time > f.time {
                        limit = d;
                        best = Some(Pick {
                            point,
                            time,
                            distance_sq: d,
                        });
                    }
                }
            });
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
            // Sample spacing changes near a boundary. Shade by flight time,
            // keeping the next segment bright and the distant end legible.
            let first = self.data.samples[patch.samples.start].time;
            let start = first.max(view.ship.time);
            let closed = view.closed && !planned;
            let end = self.data.samples[patch.samples.end - 1].time;
            let span = (end - if closed { first } else { start }).max(1e-6);
            let viewport = rect(0., 0., g.w, g.h);
            self.trace(map, viewport, index, view.ship, closed, |a, b| {
                let progress = ((b.t - start) / span) as f32;
                view.stroke(g, a.p, b.p, color, progress, &mut phase);
            });
            let points = [patch.apsides.apo, patch.apsides.peri].map(|pin| {
                pin.filter(|s| s.time >= view.ship.time)
                    .and_then(|s| map.project(center + s.local()).map(|p| (p, s)))
            });
            if points.iter().any(Option::is_some) {
                pins.push(apsis_ui::Pair {
                    points,
                    color,
                    primary: index == 0 && !planned,
                    compact: patch
                        .apsides
                        .apo
                        .or(patch.apsides.peri)
                        .is_some_and(|s| map.radius(center, s.local_radius()) < 24.),
                });
            }
        }
    }
}

pub(super) struct View<'a> {
    pub map: &'a Projection,
    pub disks: [(Vec3, f64); 2],
    pub ship: Sample,
    pub closed: bool,
}

fn shade(color: Color, progress: f32, behind: bool) -> Color {
    let dim = if color == PLAN { 0.34 } else { 0.61 };
    let tint = mix(color, 0x081a32ff, progress * dim);
    if behind { alpha(tint, 172) } else { tint }
}

#[test]
fn forecast_fades_without_losing_the_far_side() {
    for line in [ORBIT, PATCH, PLAN] {
        let rgb = |t| shade(line, t, false) >> 8;
        assert!(rgb(0.) > rgb(0.5) && rgb(0.5) > rgb(1.));
        assert_eq!(shade(line, 0., false), line);
        let hidden = shade(line, 1., true);
        assert!((128..255).contains(&(hidden & 255)));
        assert_eq!(hidden >> 8, rgb(1.));
    }
}

impl View<'_> {
    fn stroke(
        &self,
        g: &mut Canvas,
        from: Vec3,
        to: Vec3,
        color: Color,
        progress: f32,
        phase: &mut f32,
    ) {
        let Some((a, b)) = self.map.segment(g, from, to) else {
            return;
        };
        let behind = self.map.occluded((from + to) * 0.5, &self.disks);
        let tint = shade(color, progress, behind);
        if color == PLAN {
            dashed(g, a, b, tint, phase);
        } else {
            if !behind {
                g.line(a, b, 6., alpha(tint, 28));
            }
            g.line(a, b, 3.45, 0x020916ac);
            g.line(a, b, if behind { 1.3 } else { 2.1 - progress * 0.55 }, tint);
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};
    use klone::{craft::Craft, flight::VALE_G};

    #[test]
    fn zoomed_orbit_and_cached_seam_follow_the_conic_and_pick_the_right_pass() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        f.set_throttle(0.);
        let radius: f64 = 690_000.;
        let omega = (VALE_G * VALE_RADIUS.powi(2) / radius.powi(3)).sqrt();
        let at = |t: f64| {
            let (s, c) = (omega * t).sin_cos();
            Vec3::new(s, c, 0.) * radius
        };
        f.pos = at(0.);
        f.vel = f.pos.clockwise() * omega;
        let mut path = Track::default();
        path.forecast(&f, &[]);
        let samples = path.data.samples.len();
        let period = f.orbit().period.unwrap();
        // Advance within the refresh window without regenerating the forecast.
        f.time = 20.;
        f.pos = at(f.time);
        f.vel = f.pos.clockwise() * omega;
        let frame = Reference::new(&f, Focus::Path);
        path.layout(frame);
        assert!(path.closed(&f));
        let mut camera = MapCamera::default();
        let viewport = rect(0., 0., 1340., 850.);
        let area = rect(210., 105., 925., 500.);
        for tilt in [0., 63., 119.] {
            camera.set_view(0., tilt, 48.);
            let map = camera.view(area, Focus::Path, frame, &f, &path.points, true);
            let mut count = 0;
            let mut worst = 0_f32;
            let mut wrapped = false;
            path.trace(&map, viewport, 0, f.sample(), true, |a, b| {
                let truth = map.project(at((a.t + b.t) * 0.5)).unwrap();
                let chord = map.screen((a.p + b.p) * 0.5);
                worst = worst.max(distance_sq(truth, chord).sqrt());
                wrapped |= b.t > period;
                count += 1;
            });
            assert!(wrapped && count > 5 && count < samples * 2);
            assert!(worst < 0.08, "maximum deviation {worst} px");
            for t in [f.time + 4.5, period + f.time - 4.5] {
                let mut input = test_input();
                (input.mx, input.my) = map.project(at(t)).unwrap();
                let mut output = Frame::default();
                let g = Canvas::new(&mut output, &input);
                let pick = path.pick(&map, &g, &f, 0).unwrap();
                assert!(pick.distance_sq.sqrt() < 0.08);
                assert!((pick.time - t).abs() < 0.01);
            }
        }
        assert_eq!(path.data.samples.len(), samples);
    }
}
