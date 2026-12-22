//! Rows are activation events. Part ownership is a separate question:
//! an ignition can change thrust without shedding any hardware or fuel.
use super::*;
use crate::flight::Vec3;

impl Craft {
    /// Row zero fires last. Infer rows from attachment points for an untouched
    /// design and for new hardware in a previously edited sequence.
    pub fn stage_rows(&self) -> Vec<Vec<usize>> {
        let mut inferred = [0usize; MAX_PARTS];
        let mut next = 0usize;
        let mut start = 0;
        for end in 1..=self.stack.len() {
            if end < self.stack.len() && self.stack[end].part != Split {
                continue;
            }
            let section = start..end;
            let has_drop = self
                .rings
                .iter()
                .any(|r| section.contains(&r.host) && r.drops());
            let ignition = next + usize::from(has_drop);
            inferred[section.clone()].fill(ignition);
            if self.stack[start].part == Split {
                // Open the previous section and ignite it on the same keypress.
                inferred[start] = next.saturating_sub(1);
            }
            let mut first = self.stack.len();
            for ring in &self.rings {
                if section.contains(&ring.host) {
                    inferred[first..first + ring.len()].fill(ignition);
                    if ring.rail {
                        inferred[first] = ignition.saturating_sub(1);
                    }
                }
                first += ring.len();
            }
            next = ignition + 1;
            start = end;
        }
        let count = if self.custom_staging() {
            usize::from(self.stage_count)
        } else {
            next
        };
        let mut rows = vec![Vec::new(); count];
        for (index, &default) in inferred.iter().enumerate().take(self.logical_len()) {
            if self.part(index).is_some_and(Part::stageable) {
                let row = self.action_stage(index).map_or(default, usize::from);
                rows[row.min(count - 1)].push(index);
            }
        }
        rows
    }

    pub fn check(&self) -> Report {
        let mut report = Report::default();
        if self.is_empty() {
            return report;
        }
        let rows = self.stage_rows();
        let mut event = [0; MAX_PARTS];
        for (row, actions) in rows.iter().enumerate() {
            for &index in actions {
                event[index] = row;
            }
        }
        // A layer is the last row on which an attached part is present.
        // Layer 0 survives the entire sequence. An upstream cut wins over
        // any later actions on an already discarded branch.
        let mut layer = [0; MAX_PARTS];
        for i in 1..self.stack.len() {
            layer[i] = layer[i - 1];
            if self.stack[i].part == Split {
                layer[i] = layer[i].max(event[i] + 1);
            }
        }
        let mut first = self.stack.len();
        for ring in &self.rings {
            let release = if ring.rail { event[first] + 1 } else { 0 };
            let cut = layer[ring.host].max(release);
            layer[first..first + ring.len()].fill(cut);
            first += ring.len();
        }

        let geometry = self.layout();
        let n = rows.len();
        report.groups.reserve(n);
        // If the first activation includes a cut, the pad still needs the
        // complete vehicle. Never add a synthetic keypress to the sequence.
        let pad = layer.contains(&n).then(Vec::new);
        for (row, actions) in rows.into_iter().chain(pad).enumerate() {
            let mut parts = Vec::new();
            let mut count = 0;
            let mut supply = 0.;
            let mut stack_cut = false;
            for (i, &at) in layer.iter().enumerate().take(self.logical_len()) {
                if at == row {
                    parts.push(i);
                    stack_cut |= i < self.stack.len();
                }
            }
            let tail = layer[..self.stack.len()].partition_point(|&at| at <= row) - 1;
            let mut instances = Vec::with_capacity(geometry.len());
            let mut thrust = 0.;
            let mut flow = 0.;
            let mut axis = Vec3::ZERO;
            for mut v in geometry.iter().copied().filter(|v| layer[v.index] <= row) {
                let s = v.part.spec();
                if layer[v.index] == row {
                    count += 1;
                    report.mass += s.dry + s.fuel;
                    supply += s.fuel;
                    let (top, bottom) = v.depth_bounds();
                    report.size.axial = report.size.axial.max(bottom);
                    report.size.overhang = report.size.overhang.max(-top);
                }
                if v.column == 0 {
                    v.exposed = v.index == tail;
                }
                v.firing = v.exposed && s.thrust > 0. && event[v.index] >= row;
                if v.firing {
                    thrust += s.thrust;
                    flow += s.thrust / s.isp;
                    let [x, y, z] = v.direction([0., 1., 0.]);
                    axis = axis + Vec3::new(f64::from(x), f64::from(y), f64::from(z)) * s.thrust;
                }
                instances.push(v);
            }
            // Burn the next jettisonable supply first. Ignition-only rows,
            // empty rows and empty rails keep using the same physical tanks.
            let (feed, fuel) = if !stack_cut && supply == 0. {
                let prior = report.groups.last().unwrap().stage;
                (prior.feed, prior.fuel)
            } else {
                (row, supply)
            };
            let stage = Stage {
                feed,
                radial: !stack_cut && count > 0,
                cut_throttle: !self.custom_staging() && stack_cut,
                dry: report.mass - fuel,
                fuel,
                thrust,
                isp: if flow > 0. { thrust / flow } else { 0. },
                axis: if thrust > 0. {
                    axis * thrust.recip()
                } else {
                    Vec3::ZERO
                },
            };
            let group = Group {
                actions,
                size: report.size,
                parts,
                count,
                instances,
                stage,
                dv: 0.,
                twr: stage.available_thrust() * stage.axis.y / (report.mass * VALE_G),
            };
            if row == n {
                report.pad = Some(group);
            } else {
                report.groups.push(group);
            }
        }

        // Estimate a full burn on the first powered row using each supply.
        // The player can advance early and carry its unburned fuel forward.
        let mut spent = None;
        for group in report.groups.iter_mut().rev() {
            group.dv = group.stage.delta_v(&mut spent);
            report.dv += group.dv;
        }
        report
    }
}

impl Stage {
    pub(crate) fn delta_v(&self, spent: &mut Option<usize>) -> f64 {
        if self.thrust == 0. || *spent == Some(self.feed) {
            return 0.;
        }
        *spent = Some(self.feed);
        self.isp * self.axis.len() * G0 * (self.fuel / self.dry).ln_1p()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Flight;

    #[test]
    fn separate_radial_pairs_keep_their_own_hardware_and_fuel() {
        let mut craft = Craft::empty();
        craft.insert(Core, 0).unwrap();
        craft.insert(Main, 1).unwrap();
        let first = craft.attach(Radial, 0, 0, 0, 2).unwrap();
        let a = craft.mount(Booster, first).unwrap();
        let second = craft.attach(Radial, 0, 90, 0, 2).unwrap();
        let b = craft.mount(Booster, second).unwrap();
        assert_eq!(craft.stage_rows(), [vec![first, second], vec![1, a, b]]);
        let craft = craft
            .insert_stage(1)
            .unwrap()
            .assign_stage(first, 1)
            .unwrap();
        assert_eq!(
            craft.stage_rows(),
            [vec![second], vec![first], vec![1, a, b]]
        );
        let report = craft.check();
        let mid = &report.groups[1];
        assert!(mid.instances.iter().all(|v| ![first, a].contains(&v.index)));
        assert_eq!(
            mid.instances
                .iter()
                .filter(|v| v.index == b && v.firing)
                .count(),
            2
        );
        let mut f = Flight::try_new(&craft).unwrap();
        assert_eq!(f.mass(), 35_820.);
        f.launch();
        assert_eq!(f.stages()[2].thrust, 880_000.);
        f.step(1.);
        assert!(f.stages()[2].fuel < 9_000.);
        f.step(33.);
        assert_eq!(f.fuel_fraction(), 0.);
        assert_eq!(f.mass(), 26_820.);
        assert!(f.stage());
        assert_eq!(f.throttle, 1.);
        assert_eq!(f.mass(), 25_930.);
        assert_eq!(f.stages()[1].fuel, 9_000.);
        assert_eq!(f.stages()[1].thrust, 620_000.);
        f.step(1.);
        assert!(f.stages()[1].fuel < 9_000.);
        f.step(47.);
        assert_eq!(f.fuel_fraction(), 0.);
        assert!(f.stage());
        assert_eq!(f.throttle, 1.);
        assert_eq!(f.mass(), 16_040.);
        assert_eq!(f.stages()[0].fuel, 14_500.);
        assert_eq!(f.stages()[0].thrust, 360_000.);
    }

    #[test]
    fn ignition_and_empty_events_never_refill_or_double_count_the_same_tanks() {
        let demo = Craft::default();
        let craft = demo
            .insert_stage(2)
            .unwrap()
            .assign_stage(7, 2)
            .unwrap()
            .insert_stage(2)
            .unwrap();
        let report = craft.check();
        assert_eq!(craft.stage_rows(), [vec![3, 4], vec![8], vec![], vec![7]]);
        assert!((report.dv - demo.check().dv).abs() < 1e-9);
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.step(1.);
        let before = (f.mass(), f.fuel_fraction(), f.delta_v());
        assert!(before.1 < 1.);
        for thrust in [360_000., 620_000.] {
            assert!(f.stage());
            assert_eq!(f.stages().last().unwrap().thrust, thrust);
            assert_eq!(f.throttle, 1.);
            assert_eq!(before, (f.mass(), f.fuel_fraction(), f.delta_v()));
        }
        assert!(f.stage());
        assert_eq!(f.mass(), 4_000.);
        assert_eq!(f.throttle, 1.);
        assert_eq!(f.stages()[0].thrust, 65_000.);
    }

    #[test]
    fn unpowered_first_rows_wait_on_the_pad_and_keep_launch_throttle() {
        let craft = Craft::default()
            .insert_stage(2)
            .unwrap()
            .insert_stage(2)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.set_autopilot(true);
        f.launch();
        for count in [4, 3] {
            f.step(1.);
            assert!(f.grounded() && !f.autopilot);
            assert_eq!(f.mass(), 30_000.);
            assert_eq!(f.stages().len(), count);
            assert!(f.stage());
        }
        f.step(1.);
        assert!(!f.grounded());
        assert!(f.mass() < 30_000.);
    }

    #[test]
    fn first_row_cut_happens_on_launch_and_discarded_engines_cannot_fire() {
        let craft = Craft::default().assign_stage(4, 1).unwrap();
        let report = craft.check();
        assert_eq!(report.instances().len(), craft.count());
        assert_eq!(report.groups[1].instances.len(), 4);
        assert_eq!(report.groups[1].stage.thrust, 0.);
        let mut f = Flight::try_new(&craft).unwrap();
        assert_eq!(f.mass(), 30_000.);
        f.launch();
        f.step(1.);
        assert!(f.grounded());
        assert_eq!(f.mass(), 4_000.);
        assert!(f.stage());
        f.step(1.);
        assert!(f.mass() < 4_000.);
        assert!(!f.grounded());
    }
}
