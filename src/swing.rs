//! Continuous contact of accelerating rotations and moving linkages.
//! Carry each hinge in its fitting's frame and rotate the whole
//! assembly. An endpoint-only turn can miss an interior reversal.
use super::*;

struct Shape<'a> {
    proxy: &'a Proxy,
    view: &'a View<'a>,
    gear: Gear,
    inv_dt: f64,
}

impl<'a> Shape<'a> {
    fn new(proxy: &'a Proxy, view: &'a View<'a>, end: &Flight, id: usize, dt: f64) -> Self {
        let gear = if proxy.swinging {
            view.gear.through(end.collider(id).gear, dt)
        } else {
            Gear::Missing
        };
        Self {
            proxy,
            view,
            gear,
            inv_dt: if dt > 0. { dt.recip() } else { 0. },
        }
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
        // The angular displacement is the log of the endpoint turn
        // plus the unique quadratic matching the starting spin. This
        // remains nonzero inside a turn that finishes where it began.
        if self.proxy.bend != Vec3::ZERO {
            path.spin = path.spin + self.proxy.bend * (1. - t * self.inv_dt);
        }
        path.at(t)
    }

    fn bounds(&self, dt: f64) -> (f64, f64) {
        let p = self.proxy;
        let spin = p.path.spin.len();
        let (v, a) = if p.swinging {
            (gear::LINK_SPEED, gear::LINK_ACCELERATION)
        } else {
            (0., 0.)
        };
        let r = p.center.len() + p.path.piece.bounds().1 + v * dt;
        // For a rotation exp(R(t)), differentiating its exponential
        // bounds the speed by |R'| * r and the acceleration by
        // (|R'|² + |R''|) * r. Add the two mixed terms of a moving link.
        let bend = p.bend.len();
        let speed = spin + bend;
        (
            speed * r + v,
            (speed * speed + 2. * bend * self.inv_dt) * r + 2. * speed * v + a,
        )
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

    /// No smooth acceleration bound crosses a hard stop. At most
    /// two such instants can occur in a pair of articulated bodies.
    fn section_end(&self, t: f64, mut end: f64) -> f64 {
        for shape in &self.0 {
            let stop = shape.gear.obstruction_time();
            if stop > t && stop < end {
                end = stop;
            }
        }
        end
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
        let mut until = self.section_end(t, end);
        let mut last = gap(until);
        if last <= 0. {
            return false;
        }
        for _ in 0..24 {
            let start = gap(t);
            if start <= 0. {
                return false;
            }
            if let Some(step) = encounter::chord_span(start, last, accel, until - t) {
                // A distant endpoint can make the curvature allowance
                // dwarf a nanometre gap. Try a shorter certified chord
                // while crossing the neighbourhood of a turning point.
                let mut advance = step;
                if step < (until - t) * 0.125 && accel > 0. {
                    let span = (4. * start / accel).sqrt().min((until - t) * 0.25);
                    if span > step * 2. {
                        let probe = gap(t + span);
                        if probe <= 0. {
                            return false;
                        }
                        advance = advance
                            .max(encounter::chord_span(start, probe, accel, span).unwrap_or(span));
                    }
                }
                t += advance;
            } else if until >= end {
                return true;
            } else {
                t = until;
                until = self.section_end(t, end);
                last = gap(until);
                if last <= 0. {
                    return false;
                }
            }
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
        let under_load = (a.proxy.swinging && a.view.gear.under_load())
            || (b.proxy.swinging && b.view.gear.under_load());
        let normal = prior();
        if (under_load || normal.is_some())
            && let Some((first, _)) =
                encounter::support(a.proxy.path, b.proxy.path, encounter::SUPPORT_BAND)
            && (under_load || normal.is_some_and(|n| n.dot(first.normal) > 0.995))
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
        let offset = b.proxy.path.center - a.proxy.path.center;
        let v = b.proxy.path.velocity - a.proxy.path.velocity;
        let mut t = 0.;
        let h = loop {
            let end = self.section_end(t, until);
            let result =
                encounter::articulated(offset + v * t, v, end - t, av + bv, aa + ba, |dt| {
                    [a.at(t + dt).piece, b.at(t + dt).piece]
                });
            match result {
                Cast::Clear if end < until => t = end,
                Cast::Clear => return Cast::Clear,
                Cast::Unresolved(span) => return Cast::Unresolved(t + span),
                Cast::Hit(h) => {
                    break Touch {
                        time: t + h.time,
                        ..h
                    };
                }
            }
        };
        let cast = Cast::Hit(h);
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
    fn t02_reversing_spin_reaches_a_second_tank_between_equal_poses() {
        let tank = Craft::decode("KSP6 0 Ba").unwrap();
        // Equal and opposite initial and final rates under constant
        // pitch torque. The two cylinders return to parallel at dt.
        let mut f = Flight::try_new(&tank).unwrap();
        f.rendezvous_test(&tank, Approach::Formation).unwrap();
        f.set_sas(false);
        let dt = CONTROL_DT;
        let torque = 35_000.;
        let inertia = f.collider(0).props.inertia.body.diag.x;
        let a = torque / inertia;
        let spec = Part::Tank.spec();
        let r = f64::from(spec.width) * 0.5;
        let h = f64::from(spec.height) * 0.5;
        let tip = |t: f64| {
            let (s, c) = (0.5 * a * t * (dt - t)).sin_cos();
            h * s + r * (c - 1.)
        };
        let peak = tip(0.5 * dt);
        f.steer(-1., 0., 0.);
        f.attitude.momentum = f.attitude.basis.right * (0.5 * dt * torque);
        f.debris[0].vel = f.vel;
        for depth in [0.0001, 0., -0.0001] {
            let gap = peak - depth;
            f.debris[0].pos = f.pos + Vec3::Z * (2. * r + gap);
            let mut w = Workspace::default();
            let trial = w.trial(&f, dt, None);
            w.candidates(&f, dt);
            assert!((trial.direction() - f.direction()).len() < 1e-12);
            let at = w.first(&f, &trial, dt, false).unwrap();
            if depth > 0. {
                assert!(!w.contacts.is_empty() && at < 0.5 * dt);
                assert!((tip(at) - gap).abs() < 1e-7);
            } else {
                assert!(w.contacts.is_empty());
            }
            let mut coarse = None::<f64>;
            for count in [1, 2, 8, 32] {
                let mut g = f.clone();
                for i in 1..=count {
                    let target = dt * f64::from(i) / f64::from(count);
                    g.step_to(target);
                    assert!(g.time == target && !g.encounters.limited);
                }
                let push = (g.debris[0].vel - g.vel).z;
                assert!(if depth > 0. {
                    push > 0.018
                } else {
                    push.abs() < 1e-6
                });
                assert!((push - *coarse.get_or_insert(push)).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn t02_moving_target_clears_both_ends_but_touches_as_the_gear_stops() {
        let ship = Craft::decode(include_str!("../examples/gear-fit.craft")).unwrap();
        let mut f = Flight::try_new(&ship).unwrap();
        f.rendezvous_test(&Craft::decode("KSP6 0 Ba").unwrap(), Approach::Formation)
            .unwrap();
        f.toggle_gear();
        let dt = CONTROL_DT;
        let stop = 0.5 * dt;
        f.gear = f.gear.after(f.gear.obstruction_time() - stop);
        let blocked = f.gear.after(dt);
        let a = f.collider(0);
        let nose = a.basis.nose;
        // Use the foot opposite the side tank. The target retreats at
        // 2 m/s, slower than the descending shoe until the motor stops.
        let sole = a.hull.solids().iter().filter(|s| s.leg()).nth(4).unwrap();
        let base = a.hull.member_piece(sole, blocked).support(Vec3::Y * -1.);
        let top = f
            .collider(1)
            .contact_piece(0)
            .unwrap()
            .0
            .piece
            .support(nose);
        let contact = f.pos + a.basis.world(base - a.props.center) - top;
        f.debris[0].vel = f.vel - nose * 2.;
        for depth in [0.0001, 0., -0.0001] {
            f.debris[0].pos = contact + nose * (2. * stop + depth);
            let mut w = Workspace::default();
            let trial = w.trial(&f, dt, None);
            w.candidates(&f, dt);
            let at = w.first(&f, &trial, dt, false).unwrap();
            if depth > 0. {
                assert!(!w.contacts.is_empty() && (stop - 0.00005..stop).contains(&at));
                let approach = f.gear.after(at).pose().depth - blocked.pose().depth;
                assert!((approach + depth + 2. * (stop - at)).abs() < 1e-6);
            } else {
                assert!(w.contacts.is_empty());
            }
        }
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

        // Two identical craft swing opposing feet simultaneously.
        // The reachable gap now closes at twice the single-leg rate.
        let start = when(apex) - 0.5 * CONTROL_DT;
        origin.gear = Gear::Stowed.reverse().after(start);
        origin.set_sas(false);
        let mut second = Flight::try_new(&ship).unwrap();
        second.gear = origin.gear;
        origin.debris[0] = Debris::unfired(&second, origin.attitude.basis);
        origin.debris[0].vel = origin.vel;
        for depth in [0.00010_f64, 0.00001, 0., -0.00001] {
            let expected = when(apex - (1. - depth.max(0.) / (2. * reach)).acos()) - start;
            origin.debris[0].pos =
                origin.pos + radial * (2. * (gear::HINGE_RADIUS + reach + 0.23) - depth);
            let mut w = Workspace::default();
            let trial = w.trial(&origin, CONTROL_DT, None);
            w.candidates(&origin, CONTROL_DT);
            let at = w.first(&origin, &trial, CONTROL_DT, false).unwrap();
            if depth > 0. {
                assert!(!w.contacts.is_empty() && (at - expected).abs() < 1e-6);
            } else {
                assert!(w.contacts.is_empty());
            }
        }
    }
}
