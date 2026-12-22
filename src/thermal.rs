//! One well-mixed heat store per physical instance. A cut changes the
//! exchange network, never the temperature of a surviving part.
use crate::{
    craft::{MAX_PARTS, Part, Report, structure::Structure},
    flight::Stage,
};
use std::f64::consts::PI;

// Gameplay coefficients. The common equilibrium includes background
// illumination in vacuum. Convection vanishes with atmospheric density.
const EQUILIBRIUM: f64 = 288.;
const EMISSIVITY_SIGMA: f64 = 0.8 * 5.670_374_419e-8;
const HEAT_FRACTION: f64 = 0.08;
const PROPELLANT_HEAT: f64 = 1_500.; // J/(kg K)

#[derive(Debug)]
struct Store {
    id: usize,
    dry_capacity: f64, // J/K
    area: f64,
    limit: f64,
}

#[derive(Debug)]
struct Network {
    stores: Vec<Store>,
    // One undirected connection per surviving physical attachment, W/K.
    links: Vec<(usize, usize, f64)>,
}

#[derive(Debug)]
pub(crate) struct Thermal {
    stacks: Vec<Network>,
    temperature: [f64; MAX_PARTS],
    damage: [f64; MAX_PARTS],
    quiet: bool,
}

impl Thermal {
    pub fn new(report: &Report, structure: &Structure) -> Self {
        let mut stacks = Vec::with_capacity(report.groups.len());
        for (row, group) in report.groups.iter().enumerate() {
            let parts = &group.instances;
            // The central root always has pad ordinal zero. The other
            // ordinals distinguish even identical copies in a radial ring.
            let mut ids = [0; MAX_PARTS];
            let mut links = Vec::with_capacity(parts.len() - 1);
            for (a, b, id) in structure.attachments(row) {
                ids[a] = id;
                let conductance = if parts[a].column == parts[b].column {
                    90. * f64::from(parts[a].part.spec().width.min(parts[b].part.spec().width))
                } else {
                    50.
                };
                links.push((a, b, conductance));
            }
            let mut stores = Vec::with_capacity(parts.len());
            for (i, v) in parts.iter().enumerate() {
                let spec = v.part.spec();
                let width = f64::from(spec.width);
                let top = i == 0 || parts[i - 1].column != v.column;
                let ends = u8::from(top) + u8::from(v.exposed);
                let area = PI * width * (f64::from(spec.height) + f64::from(ends) * width * 0.25);
                let limit = match v.part {
                    Part::Capsule => 1_800.,
                    Part::Main | Part::Engine | Part::Booster => 1_450.,
                    Part::Core | Part::Tank => 850.,
                    _ => 1_100.,
                };
                stores.push(Store {
                    id: ids[i],
                    dry_capacity: spec.dry * 850.,
                    area,
                    limit,
                });
            }
            stacks.push(Network { stores, links });
        }
        Self {
            stacks,
            temperature: [EQUILIBRIUM; MAX_PARTS],
            damage: [0.; MAX_PARTS],
            quiet: true,
        }
    }

    pub fn rebuild(&mut self, report: &Report, structure: &Structure) {
        // Only the exchange graph changes. Temperatures and damage are
        // already keyed by original hardware ID.
        self.stacks = Self::new(report, structure).stacks;
    }

    pub fn hottest(&self, stages: &[Stage]) -> f64 {
        self.stacks[stages.len() - 1]
            .stores
            .iter()
            .map(|p| self.temperature[p.id])
            .fold(0., f64::max)
    }

    pub fn damage(&self, stages: &[Stage]) -> f64 {
        self.stacks[stages.len() - 1]
            .stores
            .iter()
            .map(|p| self.damage[p.id])
            .fold(0., f64::max)
    }

    /// Positive drag losses in watts in Group.instances order. Pass an
    /// empty slice for no source. Propellant leaves at its tank temperature.
    pub fn advance(&mut self, stages: &[Stage], density: f64, drag_power: &[f64], dt: f64) {
        if dt <= 0. || (self.quiet && drag_power.is_empty()) {
            return;
        }
        let row = stages.len() - 1;
        let stack = &self.stacks[row];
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
                    self.temperature[stack.stores[b].id] - self.temperature[stack.stores[a].id];
                let transfer = delta * k * h;
                joules[a] += transfer;
                joules[b] -= transfer;
            }
            let mut peak = EQUILIBRIUM;
            for (i, p) in stack.stores.iter().enumerate() {
                let t = self.temperature[p.id];
                let capacity = p.dry_capacity + stages[row].loads[i] * PROPELLANT_HEAT;
                let source = drag_power.get(i).copied().unwrap_or(0.).max(0.) * HEAT_FRACTION;
                // Factor T⁴ − T₀⁴. Treat the final temperature difference
                // implicitly so cooling alone cannot cross equilibrium.
                let radiation =
                    EMISSIVITY_SIGMA * (t + EQUILIBRIUM) * (t * t + EQUILIBRIUM * EQUILIBRIUM);
                let sink = h * p.area * (radiation + convection);
                let next =
                    t + (joules[i] + h * source - sink * (t - EQUILIBRIUM)) / (capacity + sink);
                self.temperature[p.id] = next;
                peak = peak.max(next);
                // Soaking above 80% of the limit causes lasting damage.
                // Reaching the limit fails the part on this update.
                if next >= p.limit {
                    self.damage[p.id] = 1.;
                } else if next > 0.8 * p.limit {
                    let excess = 5. * next / p.limit - 4.;
                    self.damage[p.id] = (self.damage[p.id] + h * excess * excess / 8.).min(1.);
                }
            }
            self.quiet = peak - EQUILIBRIUM < 0.001;
            if self.quiet && drag_power.is_empty() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Craft;

    #[test]
    fn equal_stores_conserve_energy_until_the_link_is_cut() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        craft.insert(Part::Split, 1).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        for p in heat.stacks.iter_mut().flat_map(|s| &mut s.stores) {
            p.dry_capacity = 200_000.;
            p.area = 0.;
        }
        for stage in &mut stages {
            stage.loads.fill(0.);
        }
        heat.temperature[0] = 400.;
        heat.temperature[1] = 300.;
        heat.quiet = false;
        for _ in 0..100 {
            heat.advance(&stages, 0., &[], 0.1);
        }
        let [a, b, ..] = heat.temperature;
        let expected = 100. * (-2_f64 * 238.5 * 10. / 200_000.).exp();
        assert!((a + b - 700.).abs() < 1e-10);
        assert!((a - b - expected).abs() < 0.001);
        stages.pop();
        heat.advance(&stages, 0., &[], 10.);
        assert_eq!(heat.hottest(&stages), a);
        assert_eq!(heat.temperature[1], b);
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
        for p in &mut heat.stacks[0].stores {
            p.area = 0.;
        }
        stages[0].loads[1] = 0.;
        stages[0].loads[2] = 500.;
        heat.advance(&stages, 0., &[0., 1e6, 1e6], 1.);
        let dry = Part::Tank.spec().dry * 850.;
        for (i, capacity) in [(1, dry), (2, dry + 750_000.)] {
            let joules = (heat.temperature[i] - EQUILIBRIUM) * capacity;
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
        assert_eq!(heat.temperature[9], EQUILIBRIUM);
        heat.advance(&stages, 0., &[], 1.);
        assert!(heat.hottest(&stages) < hot && heat.temperature[6] > EQUILIBRIUM);
        assert_eq!(heat.damage(&stages), 1.);
        assert_eq!(heat.damage(&stages[..1]), 0.);
    }
}
