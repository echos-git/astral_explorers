//! Implicit midpoint integration of a component during a short load.
//! For x' = v, M v' = f - Bᵀ K (Bx - rest + τ Bv), the midpoint
//! acceleration satisfies
//! (M + h/2 (h/2 + τ) Bᵀ K B) a = f - Bᵀ K (B(x + (h/2 + τ)v) - rest).
//! B evaluates both endpoint twists at their common socket. Apply the
//! operator by two endpoint scatters per seam, without a dense 6N matrix.
use super::{Deflection, Joint, Loads, MAX_PARTS, Member, Set, Tensor, Vec3, frame::Stiffness};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mass {
    kg: f64,
    inertia: Tensor,
    inverse: Tensor,
}

impl Mass {
    pub fn new(m: &Member, propellant: f64) -> Self {
        let kg = m.dry + propellant;
        let mut inertia = Tensor::default();
        inertia.accumulate(m.own, kg);
        Self {
            kg,
            inertia,
            inverse: inertia.inverse(),
        }
    }

    fn apply(self, x: Deflection) -> Loads {
        Loads {
            force: x.translation * self.kg,
            torque: self.inertia.apply(x.rotation),
        }
    }

    fn acceleration(self, w: Loads) -> Deflection {
        Deflection {
            translation: w.force * self.kg.recip(),
            rotation: self.inverse.apply(w.torque),
        }
    }

    pub fn energy(self, v: Deflection) -> f64 {
        0.5 * v.work(self.apply(v))
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Ends {
    pub a: usize,
    pub b: usize,
    pub ra: Vec3,
    pub rb: Vec3,
}

impl Ends {
    pub fn relative(self, x: &[Deflection]) -> Deflection {
        x[self.b].shifted(self.rb) - x[self.a].shifted(self.ra)
    }

    /// Scatter a socket wrench using the transpose of the very same
    /// operator. Equal and opposite forces act at one point in space.
    pub(super) fn scatter(self, out: &mut [Loads], w: Loads, scale: f64) {
        let f = w.force * scale;
        let m = w.torque * scale;
        out[self.a].force = out[self.a].force - f;
        out[self.a].torque = out[self.a].torque - m - self.ra.cross(f);
        out[self.b].force = out[self.b].force + f;
        out[self.b].torque = out[self.b].torque + m + self.rb.cross(f);
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Spring {
    pub id: usize,
    pub ends: Ends,
    pub k: Stiffness,
    orientation: f64,
}

impl Spring {
    pub fn elastic(&self, x: &[Deflection], history: &[Set]) -> Deflection {
        self.ends.relative(x) - history[self.id].rest() * self.orientation
    }
}

pub(super) fn springs(members: &[Member], joints: &[Joint]) -> Vec<Spring> {
    joints
        .iter()
        .map(|j| Spring {
            id: j.id,
            k: j.flexibility.stiffness(),
            orientation: if j.reversed { -1. } else { 1. },
            ends: Ends {
                a: j.parent,
                b: j.child,
                ra: j.socket - members[j.parent].center,
                rb: j.socket - members[j.child].center,
            },
        })
        .collect()
}

/// Unilateral normal spring between two points. Stiffness in N/m,
/// positive rest gap for clearance, normal from a to b.
#[derive(Clone, Copy, Debug)]
pub(super) struct Normal {
    pub ends: Ends,
    pub normal: Vec3,
    pub gap: f64,
    pub stiffness: f64,
    /// Scratch during the trial, compressive force in N on success.
    pub force: f64,
}

impl Normal {
    pub(super) fn distance(&self, x: &[Deflection]) -> f64 {
        self.normal.dot(self.ends.relative(x).translation)
    }

    fn load(&self, gap: f64) -> Loads {
        Loads {
            force: self.normal * (gap * self.stiffness),
            torque: Vec3::ZERO,
        }
    }
}

pub(super) struct Step<'a> {
    pub masses: &'a [Mass],
    pub springs: &'a [Spring],
    pub history: &'a [Set],
    pub damping: f64,
}

impl Step<'_> {
    fn multiply(&self, p: &[Deflection], out: &mut [Loads], half: f64, patch: &[Normal]) {
        let beta = half * (half + self.damping);
        for ((w, &x), m) in out.iter_mut().zip(p).zip(self.masses) {
            *w = m.apply(x);
        }
        for link in self.springs {
            let load = link.k.load(link.ends.relative(p));
            link.ends.scatter(out, load, beta);
        }
        for c in patch {
            if c.force > 0. {
                c.ends.scatter(out, c.load(c.distance(p)), half * half);
            }
        }
    }

    /// Mass-preconditioned conjugate gradients. Every input is immutable
    /// until the residual and the contact active set have passed. A failed
    /// trial can be discarded and split without applying any impulse.
    fn solve(&self, half: f64, patch: &[Normal], r: &mut [Loads], a: &mut [Deflection]) -> bool {
        let n = r.len();
        let mut p = [Deflection::default(); MAX_PARTS];
        let mut product = [Loads::default(); MAX_PARTS];
        let mut z = [Deflection::default(); MAX_PARTS];
        let mut norm = 0.;
        for i in 0..n {
            a[i] = Deflection::default();
            p[i] = self.masses[i].acceleration(r[i]);
            norm += p[i].work(r[i]);
        }
        let tolerance = 1e-26_f64.max(norm * 1e-18);
        if norm <= tolerance {
            return norm.is_finite();
        }
        for _ in 0..64 {
            self.multiply(&p[..n], &mut product[..n], half, patch);
            let mut denom = 0.;
            for i in 0..n {
                denom += p[i].work(product[i]);
            }
            if denom <= 0. || !denom.is_finite() {
                return false;
            }
            let amount = norm / denom;
            let mut next = 0.;
            for i in 0..n {
                a[i] = a[i] + p[i] * amount;
                r[i].force = r[i].force - product[i].force * amount;
                r[i].torque = r[i].torque - product[i].torque * amount;
                z[i] = self.masses[i].acceleration(r[i]);
                next += z[i].work(r[i]);
            }
            if next <= tolerance {
                return next.is_finite();
            }
            let ratio = next / norm;
            for i in 0..n {
                p[i] = z[i] + p[i] * ratio;
            }
            norm = next;
        }
        false
    }

    /// Solve all touching members together. Each normal carries its
    /// compressive midpoint force on success. A negative gap closes the
    /// contact. If the active set changes, discard this acceleration and
    /// solve again at the same instant. The caller can shorten the step
    /// on a cycle without rolling back physical state.
    #[must_use]
    pub fn acceleration(
        &self,
        h: f64,
        x: &[Deflection],
        v: &[Deflection],
        f: &[Loads],
        a: &mut [Deflection],
        patch: &mut [Normal],
    ) -> bool {
        let n = self.masses.len();
        let half = 0.5 * h;
        let mut sample = [Deflection::default(); MAX_PARTS];
        let mut rhs = [Loads::default(); MAX_PARTS];
        for i in 0..n {
            sample[i] = x[i] + v[i] * (half + self.damping);
        }
        let predictor = |c: &Normal| c.gap + c.distance(x) + half * c.distance(v);
        for c in &mut *patch {
            c.force = (-predictor(c) * c.stiffness).max(0.);
        }
        for _ in 0..8 {
            rhs[..n].copy_from_slice(&f[..n]);
            for link in self.springs {
                let load = link.k.load(link.elastic(&sample, self.history));
                link.ends.scatter(&mut rhs, load, -1.);
            }
            for c in &*patch {
                if c.force > 0. {
                    c.ends.scatter(&mut rhs, c.load(predictor(c)), -1.);
                }
            }
            if !self.solve(half, patch, &mut rhs[..n], a) {
                return false;
            }
            let mut matched = true;
            for c in &mut *patch {
                let gap = predictor(c) + half * half * c.distance(a);
                matched &= (c.force > 0.) == (gap < 0.) || gap.abs() < 1e-14;
                c.force = (-gap * c.stiffness).max(0.);
            }
            if matched {
                return true;
            }
        }
        false
    }

    /// Commit once, returning the energy dissipated by viscous strain
    /// rates. The undamped midpoint scheme preserves quadratic energy.
    pub fn commit(
        &self,
        h: f64,
        x: &mut [Deflection],
        v: &mut [Deflection],
        a: &[Deflection],
    ) -> f64 {
        let mut loss = 0.;
        let mut midpoint = [Deflection::default(); MAX_PARTS];
        for i in 0..self.masses.len() {
            midpoint[i] = v[i] + a[i] * (0.5 * h);
            x[i] = x[i] + midpoint[i] * h;
            v[i] = v[i] + a[i] * h;
        }
        if self.damping > 0. {
            for link in self.springs {
                let rate = link.ends.relative(&midpoint);
                loss += rate.work(link.k.load(rate));
            }
        }
        loss * (h * self.damping)
    }
}

use super::{Impact, Material, PULSE_TIME, Relief, Stack, Stage, Stress, Structure};

fn projected_work(
    tail: &[Impact],
    v: &[Deflection],
    a: &[Deflection],
    h: f64,
    fraction: f64,
) -> f64 {
    let mut work = 0.;
    for (i, p) in tail.iter().enumerate() {
        let midpoint = v[i] + a[i] * (0.5 * h);
        work += midpoint.translation.dot(p.force) + midpoint.rotation.dot(p.torque);
    }
    fraction * work
}

/// At fixed state the implicit midpoint acceleration is affine in
/// forcing, so internal work at a partial load s has the form
/// s*unforced+s²*(full-unforced). Solve for its positive root only
/// when the original trial would overdraw the contact's kinetic loss.
fn admissible_fraction(unforced: f64, full: f64, available: f64) -> f64 {
    debug_assert!(full > available && available >= 0.);
    let slope = (full - unforced).max(0.);
    let root = (unforced * unforced + 4. * slope * available).sqrt();
    if unforced < 0. {
        (root - unforced) / (2. * slope)
    } else if available == 0. {
        0.
    } else {
        2. * available / (root + unforced)
    }
}

/// Remove the six free modes in the current mass metric. Local solver
/// roundoff, staging and consumption must never impart bulk momentum.
fn bulk(stack: &Stack, masses: &[Mass], relief: &Relief, poses: &[Deflection]) -> Deflection {
    let mut linear = Vec3::ZERO;
    let mut angular = Vec3::ZERO;
    for (i, p) in stack.members.iter().enumerate() {
        let w = masses[i].apply(poses[i]);
        linear = linear + w.force;
        angular = angular + w.torque + (p.center - relief.center).cross(w.force);
    }
    Deflection {
        translation: linear * relief.mass.recip(),
        rotation: relief.inverse.apply(angular),
    }
}

fn project(
    stack: &Stack,
    masses: &[Mass],
    relief: &Relief,
    poses: &mut [Deflection],
    origin: Deflection,
) {
    let drift = bulk(stack, masses, relief, poses) - origin.shifted(relief.center);
    for (i, p) in stack.members.iter().enumerate() {
        poses[i] = poses[i] - drift.shifted(p.center - relief.center);
    }
}

impl Structure {
    /// Capture mean displacement in this component's *new* mass metric.
    /// Positions must stay continuous. Mean velocity, on the other hand,
    /// is now carried by the parent rigid body and must be subtracted.
    pub(super) fn rebase(&mut self, stages: &[Stage]) {
        let row = stages.len() - 1;
        let stack = &self.stacks[row];
        let fuel = &stages[row].loads;
        let relief = stack.balance(fuel, Vec3::ZERO, &mut []);
        let mut masses = [Mass::default(); MAX_PARTS];
        let mut x = [Deflection::default(); MAX_PARTS];
        for (i, p) in stack.members.iter().enumerate() {
            masses[i] = Mass::new(p, fuel[i]);
            x[i] = self.pose[p.id];
        }
        self.reference = bulk(stack, &masses, &relief, &x).shifted(relief.center * -1.);
        if !self.rates.is_empty() {
            for (i, p) in stack.members.iter().enumerate() {
                x[i] = self.rates[p.id];
            }
            project(stack, &masses, &relief, &mut x, Deflection::default());
            for (i, p) in stack.members.iter().enumerate() {
                self.rates[p.id] = x[i];
            }
        }
    }

    pub fn vibrating(&self) -> bool {
        !self.rates.is_empty()
    }

    /// The contact solver already owns the bulk impulse. Drive internal
    /// degrees of freedom with its finite-time, inertially relieved history.
    /// Return early at a fracture so the caller can split this same interval.
    #[inline(never)]
    pub fn respond(
        &mut self,
        stages: &[Stage],
        omega: Vec3,
        loads: &[Loads],
        tail: &mut [Impact],
        dt: f64,
        mut cabin: impl FnMut(f64, f64),
    ) -> (Stress, f64) {
        let row = stages.len() - 1;
        let stack = &self.stacks[row];
        let fuel = &stages[row].loads;
        let n = stack.members.len();
        let tail = &mut tail[..n];
        let initial = tail.iter().map(|p| p.joules).sum::<f64>();
        let mut remaining = initial;
        let mut masses = [Mass::default(); MAX_PARTS];
        let mut x = [Deflection::default(); MAX_PARTS];
        let mut v = x;
        let mut a = x;
        let mut force = [Loads::default(); MAX_PARTS];
        self.rates.resize(self.pose.len(), Deflection::default());
        for (slot, p) in stack.members.iter().enumerate() {
            masses[slot] = Mass::new(p, fuel[slot]);
            x[slot] = self.pose[p.id];
            v[slot] = self.rates[p.id];
        }
        let mut state = Material {
            history: &mut self.history,
            damage: &mut self.damage,
            jammed: &mut self.jammed,
            increments: &mut self.scratch,
        };
        let mut stress = Stress::default();
        let mut elapsed = 0.;
        // Resolve local pulses at 960 Hz. If a stiff fitting makes
        // the solve ill-conditioned, retry shorter before committing.
        let mut step_size = 1. / 960.;
        let nominal = (dt / step_size).ceil().max(1.);
        step_size = dt / nominal;
        while elapsed < dt {
            let h = step_size.min(dt - elapsed);
            let decay = -(-h / PULSE_TIME).exp_m1();
            let fraction = (-elapsed / PULSE_TIME).exp() * decay;
            let rate = fraction / h;
            for i in 0..n {
                force[i] = Loads {
                    force: loads[i].force + tail[i].force * rate,
                    torque: loads[i].torque + tail[i].torque * rate,
                };
            }
            let relief = stack.balance(fuel, omega, &mut force[..n]);
            if elapsed == 0. {
                project(stack, &masses, &relief, &mut x, self.reference);
                project(stack, &masses, &relief, &mut v, Deflection::default());
            }
            let step = Step {
                masses: &masses[..n],
                springs: &stack.springs,
                history: state.history,
                damping: 0.0015,
            };
            if !step.acceleration(h, &x, &v, &force, &mut a, &mut []) {
                assert!(h > 1e-9, "non-finite or invalid transient response");
                step_size = h * 0.5;
                continue;
            }
            let mut work = projected_work(tail, &v, &a, h, fraction);
            if work > remaining {
                // Solve the same linear system once without this pulse.
                // Interpolate only internal acceleration. Bulk velocity
                // and its integrated proper acceleration keep the full
                // impulse that actually stopped the component.
                force[..n].copy_from_slice(&loads[..n]);
                stack.balance(fuel, omega, &mut force[..n]);
                let mut base = [Deflection::default(); MAX_PARTS];
                if !step.acceleration(h, &x, &v, &force, &mut base, &mut []) {
                    assert!(h > 1e-9, "invalid unforced frame response");
                    step_size = h * 0.5;
                    continue;
                }
                let off = projected_work(tail, &v, &base, h, fraction);
                let scale = admissible_fraction(off, work, remaining).min(1.);
                for i in 0..n {
                    a[i] = base[i] + (a[i] - base[i]) * scale;
                }
                work = remaining;
            }
            stress.pulse_work += work;
            // Lost energy not coupled into this interval decays with
            // the associated impulse. Never store returned work for a
            // later, unrelated impact.
            remaining = (remaining - work.max(0.)) * (1. - decay);
            stress.damping_loss += step.commit(h, &mut x, &mut v, &a);
            let mut g = 0_f64;
            for (i, p) in stack.members.iter().enumerate() {
                if p.pod {
                    let arm = p.center - relief.center;
                    let bulk = relief.acceleration
                        + relief.alpha.cross(arm)
                        + omega.cross(omega.cross(arm));
                    g = g.max((bulk + a[i].translation).len() / crate::flight::G0);
                }
            }
            stress.cabin_g = stress.cabin_g.max(g);
            cabin(g, h);
            state.advance(stack, &mut stress, h, |i, history| {
                let link = &stack.springs[i];
                let travel = link.ends.relative(&x);
                let elastic = travel - history[link.id].rest() * link.orientation;
                (link.k.load(elastic), Some(travel))
            });
            elapsed += h;
            if dt - elapsed <= dt * 1e-12 {
                elapsed = dt;
            }
            if stress.damage >= 1. || stress.seized != 0 || elapsed == dt {
                project(stack, &masses, &relief, &mut x, self.reference);
                project(stack, &masses, &relief, &mut v, Deflection::default());
                break;
            }
        }
        stress.pulse_loss = (initial - remaining - stress.pulse_work).max(0.);
        if initial > 0. {
            let fraction = remaining / initial;
            for p in tail {
                p.joules *= fraction;
            }
        }
        for (slot, p) in stack.members.iter().enumerate() {
            self.pose[p.id] = x[slot];
            self.rates[p.id] = v[slot];
            stress.flex = stress
                .flex
                .max((x[slot].translation - self.reference.at(p.center)).len());
            stress.vibration_energy += masses[slot].energy(v[slot]);
        }
        for (link, j) in stack.springs.iter().zip(&stack.joints) {
            let strain = link.elastic(&x, state.history);
            let set = &mut state.history[link.id];
            set.elastic = 0.5 * strain.work(link.k.load(strain));
            stress.elastic_energy += set.elastic;
            stress.plastic_energy += set.dissipated;
            stress.permanent = stress.permanent.max(j.limits.travel(set.rest()));
        }
        // Require a quiet interval, so a single oscillator turning point
        // cannot put the structure to sleep. Reuse storage on the next hit.
        if stress.vibration_energy + stress.damping_loss < 1e-6 {
            self.quiet += elapsed;
            if self.quiet >= 0.05 {
                self.rates.clear();
            }
        } else {
            self.quiet = 0.;
        }
        (stress, elapsed)
    }
}
