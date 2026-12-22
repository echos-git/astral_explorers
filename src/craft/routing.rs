//! The pad ordinal identifies one physical part for the entire flight.
//! A cut filters those ordinals without ever copying fuel between tanks.
use super::{config::MIX, *};
use crate::flight::Vec3;

const EMPTY: f64 = 1e-8;
type Tanks = [[f64; 3]; MAX_PARTS];

#[derive(Debug)]
struct Site {
    dry: f64,
    network: usize,
    // Explicit priority first. Within a priority, drain earlier drops first.
    rank: (i8, usize),
    cut: usize,
    ignition: Option<usize>,
    solid: bool,
    thrust: f64,
    isp: f64,
    axis: Vec3,
    loss: u8,
    loaded: bool,
}

#[derive(Debug)]
pub(crate) struct Routing {
    sites: Vec<Site>,
    tanks: Tanks,
}

impl Default for Routing {
    fn default() -> Self {
        Self {
            sites: Vec::new(),
            tanks: [[0.; 3]; MAX_PARTS],
        }
    }
}

/// The highest-priority nonempty tanks share a drain rate in proportion
/// to their remaining contents. LF and oxidizer have independent sources.
#[derive(Clone, Copy, Default)]
struct Pool {
    rank: Option<(i8, usize)>,
    amount: f64,
    total: f64,
}
impl Pool {
    fn add(&mut self, rank: (i8, usize), kg: f64) {
        if kg <= EMPTY {
            return;
        }
        self.total += kg;
        if self.rank < Some(rank) {
            self.rank = Some(rank);
            self.amount = 0.;
        }
        if self.rank == Some(rank) {
            self.amount += kg;
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Circuit {
    pools: [Pool; 2],
    demand: f64,
}
impl Circuit {
    fn usable(self) -> f64 {
        (self.pools[0].total / MIX[0]).min(self.pools[1].total / MIX[1])
    }
}

/// A burn is valid only until the first source changes. Never debit trial
/// steps taken by the trajectory or impact solver.
pub(crate) struct Pulse {
    rates: Tanks,
    pub outputs: [f64; MAX_PARTS],
    pub thrust: f64,
    pub flow: f64,
    pub axis: Vec3,
    pub duration: f64,
    usable: f64,
}
impl Pulse {
    fn debit(&self, tanks: &mut Tanks, dt: f64) {
        for (tank, rates) in tanks.iter_mut().zip(&self.rates) {
            for (level, rate) in tank.iter_mut().zip(rates) {
                if *rate > 0. {
                    *level -= rate * dt;
                    if *level <= EMPTY {
                        *level = 0.;
                    }
                }
            }
        }
    }
}

// One constant-flow interval, ending at the first source change or cutoff.
// The effective exhaust velocity includes nozzle direction and mixed Isp.
struct Interval {
    mass: f64,
    exhaust: f64,
    flow: f64,
    duration: f64,
}
impl Interval {
    fn delta_v(&self) -> f64 {
        let used = self.duration * self.flow;
        self.exhaust * (used / (self.mass - used)).ln_1p()
    }
}

impl Routing {
    pub(super) fn new(c: &Craft, geometry: &[Instance], cut: &[usize], event: &[usize]) -> Self {
        let mut routes = Self::default();
        // Stack decouplers separate feed networks. Every closed radial
        // decoupler gives its own *physical* side column a private network.
        let mut networks = Vec::with_capacity(geometry.len());
        let mut network = 0;
        for (i, p) in c.stack.iter().enumerate() {
            if p.part == Split && !c.config(i).unwrap().crossfeed {
                network = i;
            }
            networks.push(network);
        }
        for r in &c.rings {
            for _ in 0..r.copies {
                let first = networks.len();
                let supply = if r.rail && !c.config(geometry[first].index).unwrap().crossfeed {
                    first
                } else {
                    networks[r.host]
                };
                networks.resize(first + r.len(), supply);
            }
        }
        for (id, v) in geometry.iter().enumerate() {
            let index = v.index;
            let config = c.config(index).unwrap();
            let s = v.part.spec();
            let [x, y, z] = v.direction([0., 1., 0.]);
            let ignition = if s.thrust == 0. {
                None
            } else if v.exposed {
                Some(event[index])
            } else if v.column == 0 {
                cut[index + 1]
                    .checked_sub(1)
                    .map(|exposed| exposed.min(event[index]))
            } else {
                None
            };
            let amounts = config.amounts(v.part);
            routes.tanks[id] = amounts;
            routes.sites.push(Site {
                dry: s.dry,
                network: networks[id],
                rank: (config.priority, cut[index]),
                cut: cut[index],
                ignition,
                solid: config.solid,
                thrust: s.thrust * f64::from(config.limit) * 0.01,
                isp: s.isp,
                axis: Vec3::new(x.into(), y.into(), z.into()),
                loss: 0,
                loaded: amounts.iter().any(|a| *a > 0.),
            });
        }
        routes
    }

    /// Leave inventories indexed by their original pad IDs. A severed
    /// branch can never become available again, even on a later ignition.
    pub(crate) fn detach(&mut self, lost: u64) {
        for (id, site) in self.sites.iter_mut().enumerate() {
            if lost & (1 << id) != 0 {
                site.cut = usize::MAX;
            }
        }
    }

    pub(crate) fn apply_damage(&mut self, row: usize, damage: &[u8]) {
        for (site, &loss) in self.sites.iter_mut().filter(|p| p.cut <= row).zip(damage) {
            site.loss = loss;
        }
    }
    fn connected(&self, row: usize) -> impl Iterator<Item = (usize, &Site)> {
        self.sites
            .iter()
            .enumerate()
            .filter(move |(_, p)| p.cut <= row)
    }

    fn calculate(&self, row: usize, tanks: &Tanks, throttle: f64) -> Pulse {
        let mut circuits = [Circuit::default(); MAX_PARTS];
        for (id, p) in self.connected(row) {
            for (k, pool) in circuits[p.network].pools.iter_mut().enumerate() {
                pool.add(p.rank, tanks[id][k]);
            }
        }
        let mut burn = Pulse {
            rates: [[0.; 3]; MAX_PARTS],
            outputs: [0.; MAX_PARTS],
            thrust: 0.,
            flow: 0.,
            axis: Vec3::ZERO,
            duration: f64::INFINITY,
            usable: 0.,
        };
        for (i, (id, p)) in self.connected(row).enumerate() {
            if p.ignition.is_none_or(|at| at < row) {
                continue;
            }
            let circuit = &mut circuits[p.network];
            let available = if p.solid {
                tanks[id][2]
            } else {
                circuit.usable()
            };
            if available <= EMPTY {
                continue;
            }
            let force =
                p.thrust * (1. - 0.01 * f64::from(p.loss)) * if p.solid { 1. } else { throttle };
            if force <= 0. {
                continue;
            }
            let rate = force / (p.isp * G0);
            if p.solid {
                burn.rates[id][2] = rate;
                burn.duration = burn.duration.min(available / rate);
                burn.usable += available;
            } else {
                if circuit.demand == 0. {
                    burn.usable += available;
                }
                circuit.demand += rate;
            }
            burn.outputs[i] = force;
            burn.thrust += force;
            burn.axis = burn.axis + p.axis * force;
            burn.flow += rate;
        }
        if burn.thrust > 0. {
            burn.axis = burn.axis * burn.thrust.recip();
        }
        for (id, p) in self.connected(row) {
            let circuit = &circuits[p.network];
            if circuit.demand == 0. {
                continue;
            }
            for (k, pool) in circuit.pools.iter().enumerate() {
                if pool.rank == Some(p.rank) && tanks[id][k] > EMPTY {
                    let rate = circuit.demand * MIX[k];
                    burn.rates[id][k] = rate * (tanks[id][k] / pool.amount);
                    burn.duration = burn.duration.min(pool.amount / rate);
                }
            }
        }
        burn
    }
    pub(crate) fn amounts(&self, row: usize, slot: usize) -> Option<[f64; 3]> {
        self.connected(row).nth(slot).map(|(id, _)| self.tanks[id])
    }
    pub(crate) fn pulse(&self, row: usize, throttle: f64) -> Pulse {
        self.calculate(row, &self.tanks, throttle)
    }
    pub(crate) fn consume(&mut self, burn: &Pulse, elapsed: f64) {
        burn.debit(&mut self.tanks, elapsed);
    }

    pub(crate) fn update(&self, row: usize, stage: &mut Stage) {
        let burn = self.pulse(row, 1.);
        let mut mass = 0.;
        stage.solid_mask = 0;
        stage.solid_thrust = 0.;
        stage.solid_vertical = 0.;
        for (i, (id, p)) in self.connected(row).enumerate() {
            let loaded = self.tanks[id].iter().sum::<f64>();
            stage.loads[i] = loaded;
            if p.solid {
                stage.solid_mask |= 1 << i;
                stage.solid_thrust += burn.outputs[i];
                stage.solid_vertical += burn.outputs[i] * p.axis.y;
            }
            mass += p.dry + loaded;
        }
        stage.outputs = burn.outputs;
        stage.fuel = burn.usable;
        stage.dry = mass - stage.fuel;
        stage.thrust = burn.thrust;
        stage.axis = burn.axis;
        stage.isp = if burn.flow > 0. {
            burn.thrust / (burn.flow * G0)
        } else {
            0.
        };
    }

    /// Drop a spent branch while the other engines continue. If a
    /// branch never fires, its inaccessible propellant stays as ballast.
    fn spent_drop(&self, row: usize, tanks: &Tanks) -> bool {
        if row == 0 {
            return false;
        }
        let mut had_tank = false;
        for (i, p) in self.sites.iter().enumerate() {
            if p.cut == row && p.loaded {
                had_tank = true;
                if tanks[i].iter().any(|a| *a > EMPTY) {
                    return false;
                }
            }
        }
        had_tank
    }
    pub(crate) fn spent(&self, row: usize) -> bool {
        self.spent_drop(row, &self.tanks)
    }

    fn next_interval(&self, row: usize, tanks: &mut Tanks) -> Option<Interval> {
        let burn = self.calculate(row, tanks, 1.);
        if burn.flow <= 0. {
            return None;
        }
        let mass = self
            .connected(row)
            .map(|(id, p)| p.dry + tanks[id].iter().sum::<f64>())
            .sum();
        burn.debit(tanks, burn.duration);
        Some(Interval {
            mass,
            exhaust: burn.axis.len() * (burn.thrust / burn.flow),
            flow: burn.flow,
            duration: burn.duration,
        })
    }

    /// Fly an ideal full-power sequence on a scratch inventory. Actual
    /// staging is manual and can interrupt any of these intervals early.
    pub(crate) fn forecast(&self, count: usize) -> Vec<f64> {
        let mut tanks = self.tanks;
        let mut result = vec![0.; count];
        for row in (0..count).rev() {
            while !self.spent_drop(row, &tanks)
                && let Some(interval) = self.next_interval(row, &mut tanks)
            {
                result[row] += interval.delta_v();
            }
        }
        result
    }

    /// A maneuver assumes no stage action during the commanded burn.
    pub(crate) fn burn_time(&self, row: usize, mut dv: f64) -> Option<f64> {
        if !dv.is_finite() || dv < 0. {
            return None;
        }
        let mut tanks = self.tanks;
        let mut elapsed = 0.;
        while dv > 0. {
            let interval = self.next_interval(row, &mut tanks)?;
            let available = interval.delta_v();
            if dv <= available {
                let used = -interval.mass * (-dv / interval.exhaust).exp_m1();
                return Some(elapsed + used / interval.flow);
            }
            elapsed += interval.duration;
            dv -= available;
        }
        Some(elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Flight;

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-7, "{actual} != {expected}");
    }
    fn stack(parts: &[Part]) -> Craft {
        let mut c = Craft::empty();
        for &part in parts {
            c.insert(part, c.stack_len()).unwrap();
        }
        c
    }
    fn launch(c: &Craft) -> Flight {
        let mut f = Flight::try_new(c).unwrap();
        close(f.delta_v(), c.check().dv);
        f.launch();
        f
    }
    fn set(c: &mut Craft, i: usize, edit: impl FnOnce(&mut Config)) {
        let mut config = c.config(i).unwrap();
        edit(&mut config);
        c.set_config(i, config).unwrap();
    }
    #[test]
    fn maneuver_timing_matches_flight_through_solid_burnout() {
        let mut c = Craft::default();
        set(&mut c, 8, |s| s.fuel = 1);
        let mut f = launch(&c);
        let initial = f.delta_v();
        let dt = 2.;
        let before = f.mass();
        let used = 90. + 360000. * dt / (335. * G0);
        let dv = 335. * G0 * (before / (before - used)).ln();
        close(f.burn_time(dv).unwrap(), dt);
        assert!(f.burn_time(initial).is_none());
        close(f.mass(), before);
        f.step(dt);
        close(f.mass(), before - used);
        close(initial - f.delta_v(), dv);
        close(f.stages()[1].thrust, 360000.);
    }

    #[test]
    fn solid_boosters_ignore_throttle_crossfeed_and_other_motors() {
        let (mut c, _) = Craft::default()
            .placed(Source::New(Radial), Placement::UnderRing(8), true)
            .unwrap();
        let normal = c.check().dv;
        set(&mut c, 8, |s| s.crossfeed = true);
        close(c.check().dv, normal);
        set(&mut c, 9, |s| {
            s.limit = 50;
            s.fuel = 1
        });
        let mut f = launch(&c);
        let core = f.propellants(6);
        f.set_throttle(0.);
        f.step(1.);
        let left = 45. - 65000. / (335. * G0);
        for slot in [9, 11] {
            close(f.propellants(slot).unwrap()[2], left);
            close(f.stages()[2].engine_output(slot, 0.), 65000.);
        }
        f.step(2.);
        assert_eq!(f.propellants(6), core);
        assert_eq!(f.propellants(9), Some([0.; 3]));
        assert_eq!(f.stages()[2].thrust, 360000.);
        f.set_throttle(1.);
        f.step(0.1);
        assert_ne!(f.propellants(6), core);
        assert_eq!(f.stages()[2].engine_output(9, 1.), 0.);
    }
    #[test]
    fn lighting_on_the_release_row_strands_the_booster_charge() {
        let (c, _) = Craft::default()
            .placed(Source::New(Radial), Placement::UnderRing(8), true)
            .unwrap();
        let mut late = c.assign_stage(9, 1).unwrap();
        let stranded = late.check().dv;
        assert!(stranded + 1000. < c.check().dv);
        let mut f = launch(&late);
        f.step(1.);
        assert_eq!(f.propellants(9), Some([0., 0., 4500.]));
        let retained = f.propellants(6);
        assert!(f.stage());
        assert_eq!(f.propellants(6), retained);
        assert_eq!(f.propellants(9), None);
        set(&mut late, 9, |s| s.solid = false);
        close(late.check().dv, stranded);
        set(&mut late, 8, |s| s.crossfeed = true);
        assert!(late.check().dv > stranded + 1000.);
        let mut f = launch(&late);
        let core = f.propellants(6);
        f.step(1.);
        assert_eq!(f.propellants(6), core);
        let used = 360000. / (335. * G0);
        for slot in [9, 11] {
            close(f.stages()[2].propellant_mass(slot), 4500. - used / 2.);
        }
    }
    #[test]
    fn stack_crossfeed_supplies_only_the_missing_chemical_and_preserves_the_rest() {
        let mut c = stack(&[Tank, Engine, Split, Tank, Engine]);
        set(&mut c, 3, |s| s.oxidizer = 0);
        let closed = c.check();
        assert_eq!(closed.groups[1].dv, 0.);
        let mut f = launch(&c);
        let wet = f.mass();
        f.step(1.);
        close(wet, f.mass());
        set(&mut c, 2, |s| s.crossfeed = true);
        let open = c.check();
        assert!(open.groups[1].dv > 0.);
        assert_eq!(open.groups[0].dv, 0.);
        close(open.dv, 330. * G0 * (wet / (wet - 2200.)).ln());
        let mut f = launch(&c);
        f.step(1.);
        let drawn = 65000. / (330. * G0);
        close(f.mass(), wet - drawn);
        close(f.propellants(0).unwrap()[0], 990.);
        close(f.propellants(0).unwrap()[1], 1210. - 0.55 * drawn);
        close(f.propellants(3).unwrap()[0], 990. - 0.45 * drawn);
        assert!(f.stage());
        close(f.stages()[0].fuel, 2200. - drawn);
        close(
            f.delta_v(),
            330. * G0 * (f.mass() / (f.mass() - 2200. + drawn)).ln(),
        );
    }
    #[test]
    fn only_enabled_radial_feeds_participate_and_higher_priority_drains_first() {
        let mut c = stack(&[Core, Main]);
        let a = c.attach(Radial, 0, 0, 0, 2).unwrap();
        let first = c.mount(Tank, a).unwrap();
        let b = c.attach(Radial, 0, 90, 0, 2).unwrap();
        c.mount(Tank, b).unwrap();
        set(&mut c, a, |s| s.crossfeed = true);
        set(&mut c, first, |s| s.priority = -1);
        set(&mut c, 0, |s| {
            s.fuel = 1;
            s.oxidizer = 1
        });
        let mut f = launch(&c);
        let wet = f.mass();
        let before = f.delta_v();
        f.step(1.);
        close(f.stages()[1].propellant_mass(3), 2200.);
        f.step(2.);
        let used = 3. * 360000. / (335. * G0);
        close(f.mass(), wet - used);
        close(f.stages()[1].propellant_mass(0), 0.);
        for slot in [3, 5] {
            close(
                f.stages()[1].propellant_mass(slot),
                2200. - (used - 145.) / 2.,
            );
        }
        for slot in [7, 9] {
            close(f.stages()[1].propellant_mass(slot), 2200.);
        }
        close(before - f.delta_v(), 335. * G0 * (wet / f.mass()).ln());
        assert!(f.stage());
        close(f.delta_v(), 0.);
    }
}
