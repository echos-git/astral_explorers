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
const HEAT_FRACTION: f64 = 0.08;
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

    /// Positive drag losses in watts in Group.instances order. Pass an
    /// empty slice for no source. Propellant leaves at its tank temperature.
    pub fn advance(&mut self, stages: &[Stage], density: f64, drag_power: &[f64], dt: f64) -> u64 {
        let row = stages.len() - 1;
        self.evolve(
            row,
            stages[row].loads.iter().copied(),
            density,
            drag_power,
            dt,
        )
    }

    /// Returns a mask of the members newly failed during this interval.
    pub fn evolve(
        &mut self,
        row: usize,
        fuel: impl Iterator<Item = f64>,
        density: f64,
        drag_power: &[f64],
        dt: f64,
    ) -> u64 {
        if dt <= 0. || (self.quiet && drag_power.is_empty()) {
            return 0;
        }
        let previous = self.failed;
        let stack = &self.stacks[row];
        let mut capacity = [0.; MAX_PARTS];
        for ((c, p), mass) in capacity.iter_mut().zip(&stack.stores).zip(fuel) {
            *c = p.dry_capacity + mass * PROPELLANT_HEAT;
        }
        debug_assert!(drag_power.is_empty() || drag_power.len() >= stack.stores.len());
        let convection = 18. * (density / 1.225).sqrt();
        let mut remaining = dt;
        while remaining > 0. {
            // Two seconds bounds even a full-warp coast. With the baked
            // stock parts the total conducted fraction per part stays <0.1.
            let h = remaining.min(2.);
            remaining -= h;
            let mut joules = [0.; MAX_PARTS];
            for &(a, b, k) in &stack.links {
                let delta =
                    self.cells[stack.stores[b].id].kelvin - self.cells[stack.stores[a].id].kelvin;
                let transfer = delta * k * h;
                joules[a] += transfer;
                joules[b] -= transfer;
            }
            let mut peak = EQUILIBRIUM;
            for (i, p) in stack.stores.iter().enumerate() {
                let t = self.cells[p.id].kelvin;
                let capacity = capacity[i];
                let source = drag_power.get(i).copied().unwrap_or(0.).max(0.) * HEAT_FRACTION;
                // Factor T⁴ − T₀⁴. Treat the final temperature difference
                // implicitly so cooling alone cannot cross equilibrium.
                let radiation =
                    EMISSIVITY_SIGMA * (t + EQUILIBRIUM) * (t * t + EQUILIBRIUM * EQUILIBRIUM);
                let sink = h * p.area * (radiation + convection);
                let next =
                    t + (joules[i] + h * source - sink * (t - EQUILIBRIUM)) / (capacity + sink);
                self.cells[p.id].kelvin = next;
                peak = peak.max(next);
                // Soaking above 80% of the limit causes lasting damage.
                // Reaching the limit fails the part on this update.
                if next >= p.limit {
                    self.cells[p.id].damage = 1.;
                } else if next > 0.8 * p.limit {
                    let excess = 5. * next / p.limit - 4.;
                    self.cells[p.id].damage =
                        (self.cells[p.id].damage + h * excess * excess / 8.).min(1.);
                }
                if self.cells[p.id].damage >= 1. {
                    self.failed |= 1 << p.id;
                }
            }
            self.quiet = peak - EQUILIBRIUM < 0.001;
            if self.quiet && drag_power.is_empty() {
                break;
            }
        }
        self.failed & !previous
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part};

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
        heat.cells[0].kelvin = 400.;
        heat.cells[1].kelvin = 300.;
        heat.quiet = false;
        for _ in 0..100 {
            heat.advance(&stages, 0., &[], 0.1);
        }
        let (a, b) = (heat.cells[0].kelvin, heat.cells[1].kelvin);
        let expected = 100. * (-2_f64 * 238.5 * 10. / 200_000.).exp();
        assert!((a + b - 700.).abs() < 1e-10);
        assert!((a - b - expected).abs() < 0.001);
        stages.pop();
        heat.advance(&stages, 0., &[], 10.);
        assert_eq!(heat.hottest(&stages), a);
        assert_eq!(heat.cells[1].kelvin, b);
    }

    #[test]
    fn heat_capacity_tracks_each_copy_even_in_the_same_ring() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.attach(Part::Tank, 0, 0, 0, 2).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        // The first step starts isothermal. Suppress cooling to isolate
        // the effect of two different fills given the same heat input.
        for p in &mut std::sync::Arc::make_mut(&mut heat.stacks)[0].stores {
            p.area = 0.;
        }
        stages[0].loads[1] = 0.;
        stages[0].loads[2] = 500.;
        heat.advance(&stages, 0., &[0., 1e6, 1e6], 1.);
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
        power[8] = 110e9;
        heat.advance(&stages, 1., &power, 1.);
        let hot = heat.hottest(&stages);
        assert_eq!(heat.damage(&stages), 1.);
        assert_eq!(heat.cells[9].kelvin, EQUILIBRIUM);
        heat.advance(&stages, 0., &[], 1.);
        assert!(heat.hottest(&stages) < hot && heat.cells[6].kelvin > EQUILIBRIUM);
        assert_eq!(heat.damage(&stages), 1.);
        assert_eq!(heat.damage(&stages[..1]), 0.);
    }
}
