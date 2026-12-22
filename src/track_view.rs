//! Retained 3D course and an orbit camera in the rotating launch frame.
use super::*;
use klone::flight::road::{COURSE, Finish, Pose, Telemetry};

pub(crate) struct TrackCamera {
    orbit: Orbit,
}

impl Default for TrackCamera {
    fn default() -> Self {
        Self {
            orbit: Orbit {
                yaw: 0.44,
                elevation: 0.23,
                ..Orbit::default()
            },
        }
    }
}

impl TrackCamera {
    pub fn release(&mut self) {
        self.orbit.drag = None;
    }

    pub fn draw(&mut self, g: &mut Canvas, data: &Telemetry, interactive: bool) {
        let area = crate::draw::rect(0., 0., g.w, g.h);
        g.scene(1, area, data.time as f32);
        if interactive {
            self.orbit.navigate(g, area, false, (0.2, 2.3), 0.05);
        } else {
            self.release();
        }
        let body = data.frame;
        let heading = (-body.ahead.z).atan2(body.ahead.x);
        let lead =
            Vec3::new(heading.cos(), 0., -heading.sin()) * (0.56 / f64::from(self.orbit.zoom));
        let mut follow = Orbit {
            yaw: self.orbit.yaw + heading - std::f64::consts::FRAC_PI_2,
            ..self.orbit
        };
        let target = body.center + lead + Vec3::Y * 0.29;
        // Lift the sight line over a barrier between the lens and the
        // wheels. Do this in the local frame, before building the camera,
        // so orbit input stays continuous as the vehicle drives away.
        let (x, z) = follow.yaw.sin_cos();
        let distance = 4.1 * 1.38 / f64::from(follow.zoom);
        for wall in COURSE.iter().filter(|s| s.finish == Finish::Fence) {
            let (p, axis, center, width) = if wall.size.x > wall.size.z {
                (target.z, z, wall.center.z, wall.size.z)
            } else {
                (target.x, x, wall.center.x, wall.size.x)
            };
            let delta = center - p;
            if delta * axis <= 0. {
                continue;
            }
            let near = (delta.abs() - 0.5 * width) / axis.abs();
            if near < distance + 0.2 {
                let height = wall.center.y + 0.5 * wall.size.y + 0.14 - target.y;
                follow.elevation = follow.elevation.max(height.atan2(near.max(0.1)).min(1.46));
            }
        }
        let mut cam = Camera::new(&follow, area, target, body.center, 4.1, 0.);
        cam.center.1 = g.h * 0.515;
        let (a, b) = (Body::Vale.angular_speed() * data.time).sin_cos();
        let (c, d) = (Body::Lune.angular_speed() * data.time).sin_cos();
        let east = Vec3::new(b, -a, 0.);
        let up = Vec3::new(a, b, 0.);
        let local = |p: Vec3| Vec3::new(p.dot(east), p.dot(up), p.z);
        let inertial = |p: Vec3| east * p.x + up * p.y + Vec3::Z * p.z;
        let deck = 0.24;
        let center = up * (flight::VALE_RADIUS + deck);
        let eye = center + inertial(cam.eye);
        let view = crate::landscape::View {
            axes: [cam.right, cam.up, cam.forward].map(inertial),
            size: [g.w as f64, 1.1 * g.h as f64],
            focal: cam.focal,
            time: data.time,
        };
        let lune = flight::lune_pos(data.time);
        g.f.terrain.draw(Body::Vale, eye, &view);
        g.f.terrain.draw(Body::Lune, eye - lune, &view);
        let s = &mut g.f.scene;
        s[8] = deck as f32;
        s[9] = flight::VALE_RADIUS as f32;
        s[12] = (eye.len() - flight::VALE_RADIUS) as f32;
        s[13] = s[12];
        put(s, 14, data.ball.center - cam.eye);
        // The rover has no navball draw (s[82] stays zero). Reuse
        // those eight axis/center floats for separated wheel shadows.
        let mut detached = 0u32;
        for (i, tire) in data.wheels.iter().enumerate() {
            if tire.mount == klone::flight::road::MountState::Detached {
                detached |= 1 << i;
                let p = tire.pose.center - body.center;
                s[74 + 2 * i] = p.x as f32;
                s[75 + 2 * i] = p.z as f32;
                if tire.pose.center.y < 0.37 {
                    detached |= 16 << i;
                }
            }
        }
        s[17] = detached as f32;
        put(s, 35, local(lune - eye));
        s[38] = flight::LUNE_RADIUS as f32;
        put(s, 39, local(Vec3::new(-0.62, 0.72, 0.39).normalized()));
        put(s, 43, east);
        put(s, 46, up);
        put(s, 49, Vec3::Z);
        s[52..56].copy_from_slice(&[a as f32, b as f32, c as f32, d as f32]);
        cam.submit(s, body.ahead, body.up, Vec3::ZERO);
        g.f.model.course(cam.eye, data);
    }
}

impl Model {
    fn course(&mut self, eye: Vec3, data: &Telemetry) {
        let parts = *self.track.get_or_insert_with(|| {
            self.revision += 1;
            self.last_pick = None;
            self.pick_count = 0;
            let course = vehicle::rover::build(&mut self.mesh);
            self.opaque_count = course.fixed;
            self.active_count = course.fixed;
            course
        });
        self.flex.clear();
        self.active_flex = 0;
        self.draws.clear();
        let mut draw = |mesh: vehicle::rover::Span, item: Pose| {
            let mut pose = [0.; 12];
            put(&mut pose, 0, item.center - eye);
            put(&mut pose, 3, item.ahead);
            put(&mut pose, 6, item.up);
            put(&mut pose, 9, item.ahead.cross(item.up));
            self.draws.push(DebrisDraw {
                first: mesh.first,
                count: mesh.count,
                pose,
                flex_start: 0,
                flex_count: 0,
            });
        };
        let frame = data.frame;
        let across = frame.ahead.cross(frame.up);
        for (i, tire) in data.wheels.iter().enumerate() {
            draw(parts.wheel, tire.pose);
            if tire.mount == klone::flight::road::MountState::Detached {
                continue;
            }
            let side = if i % 2 == 0 { -1. } else { 1. };
            draw(
                parts.slide,
                Pose {
                    center: tire.pose.center - across * (0.125 * side),
                    ahead: frame.ahead * side,
                    up: frame.up,
                },
            );
        }
        draw(parts.ball, data.ball);
    }
}
