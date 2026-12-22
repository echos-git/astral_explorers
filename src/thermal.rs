//! One well-mixed heat store per physical instance. A cut changes the
//! exchange network, never the temperature of a surviving part.
use crate::{
    craft::{Instance, MAX_PARTS, Report, structure::Structure},
    flight::Stage,
};
use std::f64::consts::PI;

// Gameplay coefficients. The common equilibrium includes background
// illumination in vacuum. Convection vanishes with atmospheric density.
const EQUILIBRIUM: f64 = 288.;
const EMISSIVITY_SIGMA: f64 = 0.8 * 5.670_374_419e-8;
const PROPELLANT_HEAT: f64 = 1_500.; // J/(kg K)

#[derive(Debug, Clone, Copy)]
struct Store {
    id: usize,
    dry_capacity: f64, // J/K
    area: f64,
    limit: f64,
}

#[derive(Debug, Clone)]
struct Network {
    stores: Vec<Store>,
    // One undirected connection per surviving physical attachment, W/K.
    links: Vec<(usize, usize, f64)>,
}

/// Heat follows physical members through both planned and accidental cuts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartHeat {
    pub kelvin: f64,
    pub damage: f64,
}
impl Default for PartHeat {
    fn default() -> Self {
        Self {
            kelvin: EQUILIBRIUM,
            damage: 0.,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Thermal {
    stacks: std::sync::Arc<Vec<Network>>,
    cells: Vec<PartHeat>,
    failed: u64,
    quiet: bool,
}
reuse_clone!(Thermal {
    stacks,
    cells,
    failed,
    quiet
});

/// Resolve the active network once per aerodynamic evaluation. The
/// immutable store maps each physical site to its surviving heat cell.
pub(crate) struct Skin<'a> {
    stores: &'a [Store],
    cells: &'a [PartHeat],
}
impl Skin<'_> {
    #[inline]
    pub fn kelvin(&self, slot: usize) -> f64 {
        self.cells[self.stores[slot].id].kelvin
    }
}

/// Integral of exp(-x t) over t in [0,1]. A series covers ordinary
/// frame intervals (truncation < 1e-16) without calling libm per seam.
#[inline]
fn relaxation(x: f64) -> f64 {
    if x < 0.002 {
        1. - x * (0.5 - x * (1. / 6. - x * (1. / 24. - x / 120.)))
    } else {
        -(-x).exp_m1() / x
    }
}

/// Each link transfers equal and opposite joules. Integrate the pair's
/// temperature difference analytically, even for a high-conductance weld.
/// The opposite sweep after the external loads cancels the ordering bias
/// to second order. A lone pair is exact for any positive capacities.
fn conduct(
    kelvin: &mut [f64],
    inverse: &[f64],
    links: impl Iterator<Item = (usize, usize, f64)>,
    dt: f64,
) {
    for (i, j, k) in links {
        let scale = k * dt;
        let q = (kelvin[j] - kelvin[i]) * scale * relaxation(scale * (inverse[i] + inverse[j]));
        kelvin[i] += q * inverse[i];
        kelvin[j] -= q * inverse[j];
    }
}

impl PartHeat {
    /// Integrate the square of the positive excess above the onset
    /// temperature along the step's linear temperature history. A step
    /// crossing the onset only accrues damage on its hot side.
    fn soak(&mut self, next: f64, limit: f64, h: f64) {
        if next >= limit {
            self.damage = 1.;
        } else if self.damage < 1. && next.max(self.kelvin) > 0.8 * limit {
            let start = 5. * self.kelvin / limit - 4.;
            let end = 5. * next / limit - 4.;
            let a = start.max(0.);
            let b = end.max(0.);
            let fraction = if start.min(end) < 0. {
                (a + b) / (end - start).abs()
            } else {
                1.
            };
            self.damage = (self.damage + h * fraction * (a * a + a * b + b * b) / 24.).min(1.);
        }
        self.kelvin = next;
    }
}

impl Network {
    fn bake(parts: &[Instance], structure: Option<&Structure>, row: usize) -> Self {
        // The central root always has ordinal zero. After a cut into
        // debris the new structure numbers its members in compact order.
        let mut ids = [0; MAX_PARTS];
        let mut links = Vec::with_capacity(parts.len() - 1);
        if let Some(frame) = structure {
            for (a, b, id) in frame.attachments(row) {
                ids[a] = id;
                let conductance = if parts[a].column == parts[b].column {
                    90. * f64::from(parts[a].part.spec().width.min(parts[b].part.spec().width))
                } else {
                    50.
                };
                links.push((a, b, conductance));
            }
        } else {
            debug_assert_eq!(parts.len(), 1);
        }
        let mut stores = Vec::with_capacity(parts.len());
        for (i, v) in parts.iter().enumerate() {
            let spec = v.part.spec();
            let width = f64::from(spec.width);
            let top = i == 0 || parts[i - 1].column != v.column;
            let ends = u8::from(top) + u8::from(v.exposed);
            let area = PI * width * (f64::from(spec.height) + f64::from(ends) * width * 0.25);
            stores.push(Store {
                id: ids[i],
                dry_capacity: spec.dry * 850.,
                area,
                limit: spec.heat_limit,
            });
        }
        Self { stores, links }
    }
}

impl Thermal {
    pub fn skin(&self, row: usize) -> Skin<'_> {
        Skin {
            stores: &self.stacks[row].stores,
            cells: &self.cells,
        }
    }

    fn networks(report: &Report, structure: &Structure) -> std::sync::Arc<Vec<Network>> {
        std::sync::Arc::new(
            report
                .groups
                .iter()
                .enumerate()
                .map(|(r, g)| Network::bake(&g.instances, Some(structure), r))
                .collect(),
        )
    }

    pub fn new(report: &Report, structure: &Structure) -> Self {
        Self {
            stacks: Self::networks(report, structure),
            cells: vec![PartHeat::default(); report.instances().len()],
            failed: 0,
            quiet: true,
        }
    }

    pub fn rebuild(&mut self, report: &Report, structure: &Structure) {
        self.stacks = Self::networks(report, structure);
    }

    /// Copy just the selected physical stores. Rebuild links from the
    /// surviving component, so a broken seam cannot conduct across space.
    pub fn fragment(
        &self,
        parts: &[Instance],
        structure: Option<&Structure>,
        mut mask: u64,
        ordinal: impl Fn(usize) -> usize,
    ) -> Self {
        let mut cells = Vec::with_capacity(parts.len());
        let mut failed = 0;
        while mask != 0 {
            let slot = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let cell = self.cells[ordinal(slot)];
            if cell.damage == 1. {
                failed |= 1 << cells.len();
            }
            cells.push(cell);
        }
        debug_assert_eq!(cells.len(), parts.len());
        let quiet = cells.iter().all(|p| (p.kelvin - EQUILIBRIUM).abs() < 0.001);
        Self {
            stacks: std::sync::Arc::new(vec![Network::bake(parts, structure, 0)]),
            cells,
            failed,
            quiet,
        }
    }
    pub fn part(&self, row: Option<usize>, slot: usize) -> Option<PartHeat> {
        // Before launch the pad order defines persistent member IDs.
        let id = match row {
            None => slot,
            Some(r) => self.stacks[r].stores.get(slot)?.id,
        };
        self.cells.get(id).copied()
    }
    pub fn failed(&self) -> u64 {
        self.failed
    }

    #[cfg(test)]
    pub fn seed(&mut self, id: usize, cell: PartHeat) {
        self.cells[id] = cell;
        self.quiet = false;
    }

    pub fn active(&self) -> bool {
        !self.quiet
    }

    pub fn hottest(&self, stages: &[Stage]) -> f64 {
        self.stacks[stages.len() - 1]
            .stores
            .iter()
            .map(|p| self.cells[p.id].kelvin)
            .fold(0., f64::max)
    }

    pub fn damage(&self, stages: &[Stage]) -> f64 {
        self.stacks[stages.len() - 1]
            .stores
            .iter()
            .map(|p| self.cells[p.id].damage)
            .fold(0., f64::max)
    }
}

/// Absorbed power in current physical order. An empty input covers
/// coasting and parked cooling. The thermal solver owns no air model.
#[derive(Clone, Copy)]
pub(crate) struct Exposure<'a> {
    pub density: f64,
    pub watts: &'a [f64],
}

/// Trial temperatures remain private until the earlier of control,
/// surface, propellant, strain and thermal events has been accepted.
#[must_use]
pub(crate) struct Trial {
    pub end: f64,
    start: f64,
    row: usize,
    next: [f64; MAX_PARTS],
}

impl Thermal {
    /// One bounded physical interval, with sources and fill held fixed.
    /// An inactive vacuum coast skips both the network and event searches.
    pub fn predict(
        &self,
        row: usize,
        fuel: impl Iterator<Item = f64>,
        exposure: Exposure<'_>,
        window: std::ops::Range<f64>,
    ) -> Trial {
        let start = window.start;
        let mut trial = Trial {
            start,
            end: window.end,
            row,
            next: [0.; MAX_PARTS],
        };
        if self.quiet && exposure.watts.is_empty() || window.end <= start {
            trial.start = trial.end;
            return trial;
        }
        let stack = &self.stacks[row];
        let n = stack.stores.len();
        debug_assert!(exposure.watts.is_empty() || exposure.watts.len() >= n);
        let mut inverse = [0.; MAX_PARTS];
        for (i, (p, mass)) in stack.stores.iter().zip(fuel).enumerate() {
            inverse[i] = (p.dry_capacity + mass * PROPELLANT_HEAT).recip();
        }
        let convection = 18. * (exposure.density / 1.225).sqrt();
        let evaluate = |end: f64, kelvin: &mut [f64; MAX_PARTS]| {
            let h = end - start;
            for (t, p) in kelvin.iter_mut().zip(&stack.stores) {
                *t = self.cells[p.id].kelvin;
            }
            conduct(kelvin, &inverse, stack.links.iter().copied(), 0.5 * h);
            for (i, p) in stack.stores.iter().enumerate() {
                let t = kelvin[i];
                let source = exposure.watts.get(i).copied().unwrap_or(0.);
                // Factor the radiative fourth powers. With this conductance
                // held constant the linear sink and input have an exact flow.
                let radiation =
                    EMISSIVITY_SIGMA * (t + EQUILIBRIUM) * (t * t + EQUILIBRIUM * EQUILIBRIUM);
                let sink = p.area * (radiation + convection);
                let scale = inverse[i] * h;
                kelvin[i] += (source - sink * (t - EQUILIBRIUM)) * scale * relaxation(scale * sink);
            }
            conduct(kelvin, &inverse, stack.links.iter().rev().copied(), 0.5 * h);
            stack.stores.iter().zip(&kelvin[..n]).any(|(p, &t)| {
                let mut old = self.cells[p.id];
                if old.damage >= 1. || t.max(old.kelvin) <= 0.8 * p.limit {
                    return false;
                }
                old.soak(t, p.limit, h);
                old.damage >= 1.
            })
        };
        if evaluate(trial.end, &mut trial.next) {
            // Refine on absolute mission epochs. Keep the reached side
            // of the bracket so a threshold at the start of a plateau
            // is latched before the source goes away.
            let mut low = start;
            while trial.end - low > 1e-10 {
                let mid = low + 0.5 * (trial.end - low);
                if mid == low || mid == trial.end {
                    break;
                }
                if evaluate(mid, &mut trial.next) {
                    trial.end = mid;
                } else {
                    low = mid;
                }
            }
            evaluate(trial.end, &mut trial.next);
        }
        trial
    }

    pub fn commit(&mut self, trial: Trial) -> u64 {
        let h = trial.end - trial.start;
        if h <= 0. {
            return 0;
        }
        let previous = self.failed;
        let mut peak = EQUILIBRIUM;
        for (p, &next) in self.stacks[trial.row].stores.iter().zip(&trial.next) {
            let cell = &mut self.cells[p.id];
            cell.soak(next, p.limit, h);
            if cell.damage >= 1. {
                self.failed |= 1 << p.id;
            }
            peak = peak.max(next);
        }
        self.quiet = peak - EQUILIBRIUM < 0.001;
        self.failed & !previous
    }

    /// Fixed pose and fuel, including supported bodies during high warp.
    pub fn evolve(
        &mut self,
        row: usize,
        fuel: impl Iterator<Item = f64> + Clone,
        density: f64,
        watts: &[f64],
        dt: f64,
    ) -> u64 {
        let mut at: f64 = 0.;
        let mut failures = 0;
        while at < dt && (!self.quiet || !watts.is_empty()) {
            let trial = self.predict(
                row,
                fuel.clone(),
                Exposure { density, watts },
                at..dt.min(at + 2.),
            );
            at = trial.end;
            failures |= self.commit(trial);
        }
        failures
    }

    pub fn advance(&mut self, stages: &[Stage], density: f64, watts: &[f64], dt: f64) -> u64 {
        let row = stages.len() - 1;
        self.evolve(row, stages[row].loads.iter().copied(), density, watts, dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part};

    #[test]
    fn shadow_boundary_latches_the_first_reach_before_the_plateau() {
        let mut craft = Craft::empty();
        for slot in 0..3 {
            craft.insert(Part::Tank, slot).unwrap();
        }
        let report = craft.check();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let net = &mut std::sync::Arc::make_mut(&mut heat.stacks)[0];
        net.links.clear();
        for (p, limit) in net.stores.iter_mut().zip([302., 304., 306.]) {
            p.dry_capacity = 2.;
            p.area = 0.;
            p.limit = limit;
            heat.cells[p.id].kelvin = 300.;
        }
        heat.quiet = false;
        let mut now = 0.;
        let mut reached = Vec::new();
        for (end, power) in [(0.4, 20.), (0.6, 0.), (1., 20.)] {
            while now < end {
                let proposal = heat.predict(
                    0,
                    [0.; 3].into_iter(),
                    Exposure {
                        density: 0.,
                        watts: &[power; 3],
                    },
                    now..end,
                );
                assert!(proposal.end > now);
                now = proposal.end;
                let fired = heat.commit(proposal);
                if fired != 0 {
                    reached.push((fired, now));
                }
            }
        }
        assert_eq!(reached.len(), 3);
        for ((mask, time), (id, epoch)) in reached.into_iter().zip([(1, 0.2), (2, 0.4), (4, 0.8)]) {
            assert_eq!(mask, id);
            assert!((time - epoch).abs() < 1e-9);
        }
        for cell in heat.cells {
            assert!((2. * (cell.kelvin - 300.) - 16.).abs() < 1e-10);
        }
    }

    #[test]
    fn equal_stores_conserve_energy_until_the_link_is_cut() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        craft.insert(Part::Split, 1).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        for p in std::sync::Arc::make_mut(&mut heat.stacks)
            .iter_mut()
            .flat_map(|s| &mut s.stores)
        {
            p.dry_capacity = 200_000.;
            p.area = 0.;
        }
        for stage in &mut stages {
            stage.loads.fill(0.);
        }
        // Prescribe the conductance independently of the f32 hull diameter.
        let link = &mut std::sync::Arc::make_mut(&mut heat.stacks)[1].links[0];
        assert!((link.2 - 238.5).abs() < 1e-4);
        link.2 = 238.5;
        heat.cells[0].kelvin = 400.;
        heat.cells[1].kelvin = 300.;
        heat.quiet = false;
        heat.advance(&stages, 0., &[], 10.);
        let (a, b) = (heat.cells[0].kelvin, heat.cells[1].kelvin);
        let expected = 100. * (-2_f64 * 238.5 * 10. / 200_000.).exp();
        assert!((a + b - 700.).abs() < 1e-10);
        assert!((a - b - expected).abs() < 1e-10);
        stages.pop();
        heat.advance(&stages, 0., &[], 10.);
        assert_eq!(heat.hottest(&stages), a);
        assert_eq!(heat.cells[1].kelvin, b);
        // At extreme stiffness the pair must approach the weighted
        // mean in a single sweep without crossing it or creating heat.
        let mut temperatures = [400., 300.];
        conduct(
            &mut temperatures,
            &[0.5, 0.125],
            std::iter::once((0, 1, 1e6)),
            1.,
        );
        for t in temperatures {
            assert!((t - 320.).abs() < 1e-10);
        }
    }

    #[test]
    fn heat_capacity_tracks_each_copy_even_in_the_same_ring() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.attach(Part::Tank, 0, 0, 0, 2).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        // Isolate the two fills from each other and from cooling.
        std::sync::Arc::make_mut(&mut heat.stacks)[0].links.clear();
        for p in &mut std::sync::Arc::make_mut(&mut heat.stacks)[0].stores {
            p.area = 0.;
        }
        stages[0].loads[1] = 0.;
        stages[0].loads[2] = 500.;
        heat.advance(&stages, 0., &[0., 80_000., 80_000.], 1.);
        let dry = Part::Tank.spec().dry * 850.;
        for (i, capacity) in [(1, dry), (2, dry + 750_000.)] {
            let joules = (heat.cells[i].kelvin - EQUILIBRIUM) * capacity;
            assert!((joules - 80_000.).abs() < 1e-6);
        }
    }

    #[test]
    fn drag_heats_one_copy_and_cooling_does_not_repair_it() {
        let craft = Craft::default();
        let report = craft.check();
        let stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let mut power = [0.; MAX_PARTS];
        power[8] = 8.8e9;
        heat.advance(&stages, 1., &power, 1.);
        let hot = heat.hottest(&stages);
        assert_eq!(heat.damage(&stages), 1.);
        assert!(heat.cells[9].kelvin < hot);
        heat.advance(&stages, 0., &[], 1.);
        assert!(heat.hottest(&stages) < hot && heat.cells[6].kelvin > EQUILIBRIUM);
        assert_eq!(heat.damage(&stages), 1.);
        assert_eq!(heat.damage(&stages[..1]), 0.);
    }
}
