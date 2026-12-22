//! Continuous contact of a moving foot or strut with another hull.
//! Carry the linkage in its fitting's frame and rotate the whole
//! assembly. A chord across the endpoints misses the widest reach.
use super::*;

// The 3.03 m pin path and the strut corners fit inside 3.1 m.
// Peak angular speed is 1.625 rad/s and acceleration is 2.71 rad/s².
// The parallelogram translates the sole without turning it.
pub(super) const SPEED: f64 = 5.1;
const ACCELERATION: f64 = 17.;

struct Shape<'a> {
    proxy: &'a Proxy,
    view: &'a View<'a>,
    gear: Gear,
}

impl<'a> Shape<'a> {
    fn new(proxy: &'a Proxy, view: &'a View<'a>, end: &Flight, id: usize, dt: f64) -> Self {
        let gear = if proxy.swinging {
            view.gear.through(end.collider(id).gear, dt)
        } else {
            Gear::Missing
        };
        Self { proxy, view, gear }
    }

    fn at(&self, t: f64) -> Path {
        let mut path = self.proxy.path;
        if self.proxy.swinging && t > 0. {
            let v = self.view;
            let s = &v.hull.solids()[(self.proxy.feature >> 8) as usize];
            path.piece = placed(
                v.hull.member_piece(s, self.gear.after(t)),
                v.hull.pose(s.slot),
                v.props.center,
                v.basis,
            );
        }
        path.at(t)
    }

    fn bounds(&self, dt: f64) -> (f64, f64) {
        let p = self.proxy;
        let spin = p.path.spin.len();
        let (v, a) = if p.swinging {
            (SPEED, ACCELERATION)
        } else {
            (0., 0.)
        };
        let r = p.center.len() + p.path.piece.bounds().1 + v * dt;
        // Twice the cross term between rotation and the moving link.
        (spin * r + v, spin * (spin * r + 2. * v) + a)
    }
}

pub(super) struct Pair<'a>([Shape<'a>; 2]);

impl<'a> Pair<'a> {
    pub(super) fn new(
        [x, y]: [&'a Proxy; 2],
        [a, b]: [&'a View<'a>; 2],
        end: &Flight,
        [i, j]: [usize; 2],
        dt: f64,
    ) -> Self {
        Self([Shape::new(x, a, end, i, dt), Shape::new(y, b, end, j, dt)])
    }

    pub(super) fn at(&self, t: f64) -> [Path; 2] {
        let [a, b] = &self.0;
        [a.at(t), b.at(t)]
    }

    // A positive skin catches a grazing arc just before its turning
    // point. Do not kick a tangent. Certify the complete remaining
    // sweep on the contact plane within 10 nm. Bound the work on
    // nearly parallel surfaces and keep the hit on any uncertainty.
    fn shallow(&self, hit: Touch, end: f64, accel: f64, margin: f64) -> bool {
        let [a, b] = &self.0;
        let d = b.proxy.path.center - a.proxy.path.center;
        let v = b.proxy.path.velocity - a.proxy.path.velocity;
        let gap = |t: f64| {
            let n = hit.normal;
            let [x, y] = self.at(t);
            let reach = x.piece.support(n) - y.piece.support(n * -1.);
            margin + (d + v * t - reach).dot(n)
        };
        let mut t = hit.time;
        let last = gap(end);
        if last <= 0. {
            return false;
        }
        for _ in 0..24 {
            let start = gap(t);
            if start <= 0. {
                return false;
            }
            let Some(step) = encounter::chord_span(start, last, accel, end - t) else {
                return true;
            };
            t += step;
        }
        false
    }

    pub(super) fn first(
        &self,
        [dt, until]: [f64; 2],
        prior: impl FnOnce() -> Option<Vec3>,
        initial: impl Fn(Touch) -> Vec3,
        finish: impl Fn(Touch) -> Vec3,
    ) -> Cast {
        let [a, b] = &self.0;
        let (av, aa) = a.bounds(dt);
        let (bv, ba) = b.bounds(dt);
        // A motor held back at last contact tries to regain its free
        // rate at the end of this step. Flex can open a small gap in
        // the meantime. Recheck both witnesses before renewing load.
        if let Some((first, _)) =
            encounter::support(a.proxy.path, b.proxy.path, encounter::SUPPORT_BAND)
            && ((a.proxy.swinging && a.view.gear.under_load())
                || (b.proxy.swinging && b.view.gear.under_load())
                || prior().is_some_and(|n| n.dot(first.normal) > 0.995))
            && initial(first).dot(first.normal) >= -CLOSING
        {
            let [x, y] = self.at(dt);
            if let Some((last, gap)) = encounter::support(x, y, encounter::SUPPORT_BAND)
                && first.normal.dot(last.normal) > 0.995
                && finish(last).dot(last.normal) < 0.
            {
                return if until < dt {
                    Cast::Clear
                } else {
                    Cast::Hit(Touch {
                        time: dt,
                        penetration: -gap,
                        ..last
                    })
                };
            }
        }
        let cast = encounter::articulated(
            [&a.proxy.path, &b.proxy.path],
            until,
            av + bv,
            aa + ba,
            |t| [a.at(t).piece, b.at(t).piece],
        );
        let Cast::Hit(h) = cast else { return cast };
        if h.time > 0. {
            return if h.penetration == 0. && self.shallow(h, dt, aa + ba, 1e-8) {
                Cast::Clear
            } else {
                cast
            };
        }
        let relative = initial(h);
        if relative.dot(h.normal) < -CLOSING {
            return cast;
        }
        let [x, y] = self.at(dt);
        if let Some(last) = slide_end(x, y, h, relative, dt) {
            if until < dt || (finish(last).dot(last.normal) >= -1e-5 && last.penetration <= SLOP) {
                return Cast::Clear;
            }
            return Cast::Hit(Touch { time: dt, ..last });
        }
        // A tip can punch through a thin object and leave it behind.
        // Only follow an opening contact when the original plane still
        // separates the pieces, otherwise retry on a shorter interval.
        if self.shallow(h, dt, aa + ba, h.penetration + SLOP) {
            Cast::Clear
        } else {
            Cast::Unresolved(0.)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t02_both_moving_links_stop_at_the_ground_limit() {
        let craft = Craft::decode("KSP6 0 AaBaBaBaBaBaCaDa").unwrap();
        let mut end = Flight::try_new(&craft).unwrap();
        end.launch();
        end.set_throttle(0.);
        end.ground.release();
        end.pos.y += 0.015;
        end.vel = end.body.surface_velocity(end.pos) - Vec3::Y * 0.2;
        end.step(4.);
        end.toggle_gear();
        // Locate the first step on which motor torque runs out.
        let mut before = end.clone();
        for _ in 0..160 {
            before.clone_from(&end);
            end.step(CONTROL_DT);
            if end.gear.stalled() {
                break;
            }
        }
        assert!(end.gear.stalled() && before.gear.moving());
        let dt = end.time - before.time;
        assert!(before.gear.after(dt).pose().depth - end.gear.pose().depth > 0.001);
        let mut w = Workspace::default();
        w.reset_proxies(&before);
        w.proxy(0, &before, &end, dt);
        let old = before.collider(0);
        let new = end.collider(0);
        let mut links = 0;
        for p in w.solids.iter().filter(|p| p.swinging) {
            let s = Shape::new(p, &old, &end, 0, dt);
            let cast = s.at(dt);
            let actual = new.contact_piece(p.feature).unwrap().0;
            let down = Vec3::Y * -1.;
            let delta =
                cast.center - actual.center + cast.piece.support(down) - actual.piece.support(down);
            assert!(delta.len() < 1e-5);
            links += 1;
        }
        assert_eq!(links, 8);
    }

    #[test]
    fn t02_moving_sole_grazes_a_tank_between_clear_endpoints() {
        let ship = Craft::decode("KSP6 0 AaCa").unwrap();
        let tank = Craft::decode("KSP6 0 Ba").unwrap();
        let mut origin = Flight::try_new(&ship).unwrap();
        origin.rendezvous_test(&tank, Approach::Formation).unwrap();
        let (a, b) = (origin.collider(0), origin.collider(1));
        let sole = a.hull.solids().iter().position(|s| s.leg()).unwrap();
        let x = gear::FOLDED_RADIUS - gear::HINGE_RADIUS;
        let y = gear::HINGE_DEPTH - gear::FOLDED_DEPTH;
        let reach = x.hypot(y);
        // Invert the angular law independently. The tank is centered
        // at maximum radial reach midway between two flight ticks.
        let when = |angle: f64| {
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..52 {
                let p = 0.5 * (lo + hi);
                if p * p * (3. - 2. * p) * gear::ARC < angle {
                    lo = p;
                } else {
                    hi = p;
                }
            }
            2.4 * lo
        };
        let apex = y.atan2(x);
        let radial = a.basis.world((Vec3::X + Vec3::Z).normalized());
        let center = a
            .contact_piece((sole as u32) << 8)
            .unwrap()
            .0
            .piece
            .bounds()
            .0;
        let at = center + radial * (reach - x) - a.basis.nose * y;
        let width = 0.23
            - b.contact_piece(0)
                .unwrap()
                .0
                .piece
                .support(radial * -1.)
                .dot(radial);
        origin.debris[0].vel = origin.vel;
        for direction in [1., -1.] {
            let start = when(apex) - direction * 0.5 * CONTROL_DT;
            origin.gear = Gear::Stowed.reverse().after(start);
            if direction < 0. {
                origin.gear = origin.gear.reverse();
            }
            for depth in [0.00010, 0.00001, 0., -0.00001] {
                origin.debris[0].pos = origin.pos + at + radial * (width - depth);
                let expected = direction
                    * (when(apex - direction * (1. - depth.max(0.) / reach).acos()) - start);
                for n in [1, 2, 8] {
                    let mut f = origin.clone();
                    let mut first = None;
                    let mut w = Workspace::default();
                    for i in 1..=n {
                        let end = CONTROL_DT * i as f64 / n as f64;
                        if first.is_none() {
                            let dt = end - f.time;
                            let trial = w.trial(&f, end, None);
                            w.candidates(&f, dt);
                            let t = w.first(&f, &trial, dt, false).unwrap();
                            if !w.contacts.is_empty() {
                                first = Some(f.time + t);
                            }
                        }
                        f.step_to(end);
                        assert_eq!(f.time, end);
                        assert!(!f.encounters.limited);
                    }
                    let push = (f.debris[0].vel - f.vel).dot(radial);
                    if depth > 0. {
                        assert!((first.unwrap() - expected).abs() < 1e-6);
                        assert!(push > 0.002);
                    } else {
                        assert_eq!(first, None);
                        assert!(push.abs() < 1e-6);
                    }
                }
            }
        }
    }
}
