//! Detached hardware belongs to the design and its undo history, but not
//! the launch vehicle. Use a separate index range for whole-group picking.
use super::{assembly::Location::*, *};
use std::fmt::Write;

type Edit<T> = Result<T, &'static str>;
const INVALID: &str = "Invalid floating assembly";
const MISSING: &str = "Missing floating part";

/// A detached column uses the same attachment rules and codec as a rocket.
/// A detached branch keeps a single copy on its original tank as a local
/// frame. The frame (and any rail left on the rocket) isn't shown or counted.
/// The bay shows one representative until the symmetry group is reattached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Floating {
    position: [i32; 3], // root center before local offsets, cm above deck
    copies: u8,
    root: usize,
    local: Craft,
}

impl Floating {
    fn mounted(&self) -> bool {
        self.root >= self.local.stack.len()
    }

    fn count(&self) -> usize {
        let n = if !self.mounted() {
            self.local.count()
        } else {
            let r = &self.local.rings[0];
            r.stack.len() + usize::from(r.rail.is_some() && self.root == 1)
        };
        n * usize::from(self.copies)
    }

    fn validate(&self) -> Edit<()> {
        if !SYMMETRY.contains(&self.copies)
            || self.position.iter().any(|p| p.unsigned_abs() > 100_000)
            || self.local.stack.is_empty()
            || !self.local.floating.is_empty()
            || !self.local.welds.is_empty()
        {
            return Err(INVALID);
        }
        if !self.mounted() {
            // A copied side column may extend upward from its root.
            if self.root != 0 && self.root + 1 != self.local.stack.len() {
                return Err(INVALID);
            }
        } else if self.local.stack.len() != 1
            || self.local.rings.len() != 1
            || self.local.rings[0].copies != 1
            || !self.local.is_mount(self.root)
        {
            return Err(INVALID);
        }
        self.local.validate()
    }

    fn instances(&self, index: usize, axial: f32, out: &mut Vec<Instance>) {
        let mut layout = self.local.layout();
        let origin = layout[self.root];
        let [x, y, z] = self.position.map(|v| v as f32 * 0.01);
        let center = origin.depth + origin.part.spec().height * 0.5;
        // Only the branch's attachment frame is hidden, never its payload.
        let skip = if !self.mounted() {
            0
        } else {
            1 + usize::from(self.local.rings[0].rail.is_some() && self.root != 1)
        };
        // Selection and the transform gizmo use the first representative.
        // Side-mounted tanks can have other nodes above their attachment.
        layout.swap(skip, self.root);
        for mut v in layout.into_iter().skip(skip) {
            v.index = index;
            v.floating = true;
            v.x += x - origin.x;
            v.z += z - origin.z;
            v.depth += axial - y - center;
            out.push(v);
        }
    }
}

impl Craft {
    fn floating_slot(&self, index: usize) -> Edit<usize> {
        let slot = index.checked_sub(MAX_PARTS).ok_or(MISSING)?;
        (slot < self.floating.len()).then_some(slot).ok_or(MISSING)
    }

    pub(super) fn floating_config(&self, index: usize) -> Option<Config> {
        let f = &self.floating[self.floating_slot(index).ok()?];
        f.local.config(f.root)
    }
    pub(super) fn set_floating_config(&mut self, index: usize, config: Config) -> Edit<()> {
        let slot = self.floating_slot(index)?;
        let f = &mut self.floating[slot];
        f.local.set_config(f.root, config)
    }

    pub fn is_floating(&self, index: usize) -> bool {
        self.floating_slot(index).is_ok()
    }

    pub fn floating_count(&self) -> usize {
        self.floating.iter().map(Floating::count).sum()
    }

    /// Parked actions have no icons, but their explicit assignments still
    /// follow the same stage rows as their attached counterparts.
    pub(super) fn remap_floating_stages(&mut self, remap: impl Fn(u8) -> Option<u8>) {
        for f in &mut self.floating {
            f.local.stage_count = self.stage_count;
            for i in 0..f.local.logical_len() {
                if let Some(row) = f.local.action_stage(i) {
                    f.local.set_action_stage(i, remap(row));
                }
            }
        }
    }

    pub fn floating_part(&self, index: usize) -> Option<Part> {
        let f = &self.floating[self.floating_slot(index).ok()?];
        f.local.part(f.root)
    }

    pub fn floating_copies(&self, index: usize) -> u8 {
        self.floating_slot(index)
            .map_or(0, |i| self.floating[i].copies)
    }

    pub(super) fn floating_mount(&self, index: usize) -> bool {
        self.floating_slot(index)
            .is_ok_and(|i| self.floating[i].mounted())
    }

    pub fn floating_pose(&self, index: usize) -> Option<Pose> {
        let f = &self.floating[self.floating_slot(index).ok()?];
        f.local.pose(f.root)
    }

    pub fn set_floating_pose(&mut self, index: usize, pose: Pose) -> Edit<()> {
        let i = self.floating_slot(index)?;
        let f = &mut self.floating[i];
        f.local.set_pose(f.root, pose)
    }

    pub(super) fn floating_degrees(&self, index: usize) -> u16 {
        self.floating_slot(index).map_or(0, |i| {
            let f = &self.floating[i];
            f.local.degrees(f.root)
        })
    }

    pub(super) fn turn_floating(&mut self, index: usize, turns: u8) -> Edit<()> {
        let i = self.floating_slot(index)?;
        let f = &mut self.floating[i];
        f.local.turn(f.root, turns)
    }

    pub(super) fn nudge_floating(&self, index: usize, up: bool) -> Edit<(Self, usize)> {
        let mut next = self.clone();
        let i = self.floating_slot(index)?;
        next.floating[i].position[1] += if up { 10 } else { -10 };
        next.validate_floating()?;
        Ok((next, index))
    }

    pub fn floating_instances(&self, axial: f32) -> Vec<Instance> {
        let mut out = Vec::with_capacity(self.floating_count());
        for (i, f) in self.floating.iter().enumerate() {
            f.instances(MAX_PARTS + i, axial, &mut out);
        }
        out
    }

    pub fn discard_floating(&self, index: usize) -> Edit<Self> {
        let mut next = self.clone();
        next.floating.remove(self.floating_slot(index)?);
        Ok(next)
    }

    fn copy_attachment(&self, index: usize, include_tail: bool) -> Edit<Floating> {
        let mut local = Self {
            stage_count: self.stage_count,
            ..Self::empty()
        };
        let root = match self.locate(index).ok_or(MISSING)? {
            Center(i) => {
                let end = if include_tail {
                    self.stack.len()
                } else {
                    i + 1
                };
                local.stack.extend_from_slice(&self.stack[i..end]);
                for r in &self.rings {
                    if (i..end).contains(&r.host) {
                        local.rings.push(Ring {
                            host: r.host - i,
                            ..r.clone()
                        });
                    }
                }
                0
            }
            Side(b, i) if i != self.rings[b].anchor => {
                // Children run away from the wall joint in both directions.
                let ring = &self.rings[b];
                let start = if include_tail && i < ring.anchor {
                    0
                } else {
                    i
                };
                let end = if include_tail && i > ring.anchor {
                    ring.stack.len()
                } else {
                    i + 1
                };
                local.stack.extend_from_slice(&ring.stack[start..end]);
                i - start
            }
            mount @ (Rail(b) | Side(b, _)) => {
                let r = &self.rings[b];
                local.stack.push(self.stack[r.host]);
                local.rings.push(Ring {
                    host: 0,
                    copies: 1,
                    ..r.clone()
                });
                if matches!(mount, Rail(_)) {
                    1
                } else {
                    1 + usize::from(r.rail.is_some()) + r.anchor
                }
            }
        };
        Ok(Floating {
            position: [0; 3],
            copies: self.copies(index),
            local,
            root,
        })
    }

    /// Copy a parked group or every descendant of the selected attachment.
    /// The source stays in place.
    pub fn duplicated(&self, index: usize, position: [i32; 3]) -> Edit<(Self, usize)> {
        let group = match self.floating_slot(index) {
            Ok(slot) => self.floating[slot].clone(),
            Err(_) => self.copy_attachment(index, true)?,
        };
        let mut next = self.clone();
        let id = MAX_PARTS + next.floating.len();
        next.floating.push(Floating { position, ..group });
        next.validate()?;
        Ok((next, id))
    }

    /// Park just the selected piece and the hardware mounted to it. When
    /// removing it would leave an invalid joint, take the lower column too.
    fn detach(&self, index: usize) -> Edit<(Self, Floating)> {
        let mut remaining = self.removed(index);
        let include_tail = remaining.is_err();
        if include_tail && let Some(Center(i)) = self.locate(index) {
            let mut upper = self.clone();
            upper.begin_geometry_edit();
            upper.stack.truncate(i);
            upper.rings.retain(|r| r.host < i);
            upper.validate()?;
            upper.finish_geometry_edit();
            remaining = Ok(upper);
        }
        Ok((remaining?, self.copy_attachment(index, include_tail)?))
    }

    /// A new drop or reposition uses centimetres from the center of the
    /// turntable. Repositioning keeps the same group and pick index.
    pub fn parked(&self, index: usize, position: [i32; 3], turns: u8) -> Edit<(Self, usize)> {
        let (mut next, i) = if let Ok(slot) = self.floating_slot(index) {
            (self.clone(), slot)
        } else {
            let (mut next, f) = self.detach(index)?;
            let i = next.floating.len();
            next.floating.push(f);
            (next, i)
        };
        let id = MAX_PARTS + i;
        next.turn_floating(id, turns)?;
        next.position_floating(id, position)?;
        next.validate()?;
        Ok((next, id))
    }

    pub fn position_floating(&mut self, index: usize, position: [i32; 3]) -> Edit<()> {
        let i = self.floating_slot(index)?;
        if position.iter().any(|v| v.unsigned_abs() > 100_000) {
            return Err(INVALID);
        }
        self.floating[i].position = position;
        Ok(())
    }

    /// Apply the normal socket and Ctrl rules to the root first, then graft
    /// its children in one edit. The receiving rail supplies its own symmetry.
    pub fn reattach(
        &self,
        index: usize,
        target: Placement,
        ctrl: bool,
        turns: u8,
    ) -> Edit<(Self, usize)> {
        let mut base = self.clone();
        let f = base.floating.remove(self.floating_slot(index)?);
        let mounted = f.mounted();
        let part = f.local.part(f.root).ok_or(INVALID)?;
        let (mut next, id) = base.placed_rotated(Source::New(part), target, ctrl, turns)?;
        next.begin_geometry_edit();
        let mut local = f.local;
        // A stage may have been removed while the hardware was detached.
        for i in 0..local.logical_len() {
            if local.action_stage(i).is_some_and(|s| s >= next.stage_count) {
                local.set_action_stage(i, None);
            }
        }

        let destination = next.locate(id).ok_or(MISSING)?;
        if matches!(
            target,
            Placement::Surface { .. } | Placement::Rail(_) | Placement::UnderRing(_)
        ) && mounted
        {
            let b = match destination {
                Rail(b) | Side(b, _) => b,
                _ => return Err(INVALID),
            };
            let source = local.rings.pop().ok_or(INVALID)?;
            let ring = &mut next.rings[b];
            if part.rail() {
                ring.rail_pose = source.rail_pose;
                ring.rail_stage = source.rail_stage;
                ring.rail_config = source.rail_config;
            }
            if matches!(target, Placement::UnderRing(_)) {
                if !source.stack.is_empty() {
                    return Err("Use an empty rail");
                }
            } else {
                ring.stack = source.stack;
                ring.anchor = source.anchor;
            }
            let selected = id + if part.rail() { 0 } else { ring.anchor };
            next.validate()?;
            next.finish_geometry_edit();
            return Ok((next, selected));
        }
        let (mut stack, root) = if mounted {
            let r = local.rings.pop().ok_or(INVALID)?;
            if r.stack.len() != 1 {
                return Err("Attach this group to a tank wall");
            }
            (r.stack, r.anchor)
        } else {
            (local.stack, f.root)
        };
        if matches!(target, Placement::First | Placement::Node { .. }) {
            let piece = &mut stack[root];
            piece.turn = (piece.turn + turns % 24) % 24;
        }
        // Replace the provisional root with the complete branch. Its local
        // index selects the clicked piece even when children extend above it.
        let extra = stack.len() - 1;
        match destination {
            Center(i) => {
                next.stack.splice(i..=i, stack);
                for r in &mut next.rings {
                    if r.host > i {
                        r.host += extra;
                    }
                }
                for mut r in local.rings {
                    r.host += i;
                    next.rings.push(r);
                }
            }
            Side(b, i) if local.rings.is_empty() => {
                let r = &mut next.rings[b];
                r.stack.splice(i..=i, stack);
                if r.anchor == i {
                    r.anchor += root;
                } else if r.anchor > i {
                    r.anchor += extra;
                }
            }
            _ => return Err("Attach this group to a central node"),
        }
        next.validate()?;
        next.finish_geometry_edit();
        Ok((next, id + root))
    }

    pub(super) fn validate_floating(&self) -> Edit<()> {
        for f in &self.floating {
            f.validate()?;
        }
        Ok(())
    }

    pub(super) fn encode_floating(&self) -> String {
        let mut text = String::new();
        for f in &self.floating {
            if !text.is_empty() {
                text.push('\n');
            }
            let [x, y, z] = f.position;
            write!(
                text,
                "{x},{y},{z},{},{},{}",
                f.copies,
                f.root,
                f.local.encode_attached()
            )
            .unwrap();
        }
        text
    }

    pub(super) fn decode_floating(&mut self, text: &str) -> Edit<()> {
        let mut remaining = MAX_PARTS.checked_sub(self.count()).ok_or(INVALID)?;
        for line in text.lines() {
            let mut fields = line.splitn(6, ',');
            let mut field = || fields.next().ok_or(INVALID);
            let f = Floating {
                position: [
                    field()?.parse().map_err(|_| INVALID)?,
                    field()?.parse().map_err(|_| INVALID)?,
                    field()?.parse().map_err(|_| INVALID)?,
                ],
                copies: field()?.parse().map_err(|_| INVALID)?,
                root: field()?.parse().map_err(|_| INVALID)?,
                local: Craft::decode_attached(field()?)?,
            };
            f.validate()?;
            remaining = remaining.checked_sub(f.count()).ok_or(INVALID)?;
            self.floating.push(f);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Placement::{Node, Surface};
    use Source::Existing;

    #[test]
    fn duplicate_follows_side_nodes_away_from_the_mount_in_both_directions() {
        let c = Craft::decode("KSP6 0 Fa 0,0,0,2,0,2,AaBaBaBaDa")
            .unwrap()
            .insert_stage(0)
            .unwrap();
        let mut built = c.clone();
        let tank = built.attach(Tank, 0, 90, 0, 1).unwrap();
        for (source, target, top, head, tip) in [
            (2, tank, true, tank + 1, Capsule),
            (4, tank + 2, false, tank + 3, Engine),
        ] {
            let (copy, id) = built.duplicated(source, [0; 3]).unwrap();
            assert_eq!(copy.floating_count(), 4);
            let parts = copy.floating_instances(0.);
            assert_eq!(parts.len(), 2);
            assert_eq!(parts[0].part, Tank);
            assert_eq!(parts[1].part, tip);
            assert_eq!(copy.discard_floating(id).unwrap(), built);
            let loaded = Craft::decode(&copy.encode()).unwrap();
            let (next, selected) = loaded
                .reattach(id, Node { index: target, top }, false, 0)
                .unwrap();
            assert_eq!(selected, head);
            assert_eq!(next.part(selected), Some(Tank));
            built = next;
        }
        assert_eq!(built.rings[1].stack, c.rings[0].stack);
        assert_eq!(built.rings[1].anchor, 2);
        assert_eq!(built.count(), c.count() + 5);
    }

    #[test]
    fn duplicate_carries_the_lower_stack_and_rebases_its_mounts() {
        let mut c = Craft::default().insert_stage(0).unwrap();
        c.rotate(6, false).unwrap();
        c.set_pose(
            7,
            Pose {
                offset: [10, 2, -3],
                ..Pose::default()
            },
        )
        .unwrap();
        // The separator alone could be removed. Copying it still includes
        // the adapter, core, engine and both boosters below it.
        assert!(c.removed(4).is_ok());
        let (p, id) = c.duplicated(4, [300, 980, -75]).unwrap();
        assert_eq!(p.part(id), Some(Split));
        assert_eq!(p.floating_count(), 6);
        assert_eq!(p.floating_instances(0.).len(), 6);
        assert_eq!(p.check().mass, c.check().mass);
        assert_eq!(p.stage_rows(), c.stage_rows());
        assert_eq!(p.discard_floating(id).unwrap(), c);
        let p = Craft::decode(&p.encode()).unwrap();
        let dock = Node {
            index: 7,
            top: false,
        };
        let (built, first) = p.placed(Existing(id), dock, false).unwrap();
        assert_eq!(first, 8);
        assert_eq!(&built.stack[first..], &c.stack[4..]);
        assert_eq!(built.rings[0], c.rings[0]);
        let mut copied = c.rings[0].clone();
        copied.host = first + 2;
        assert_eq!(built.rings[1], copied);
        assert_eq!(built.count(), c.count() + 6);
        assert_eq!(built.floating_count(), 0);
    }

    #[test]
    fn copied_rails_and_their_parked_duplicates_are_independent() {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let rail = c.attach(Radial, 0, 0, 0, 2).unwrap();
        let payload = c.mount(Booster, rail).unwrap();
        let c = c.insert_stage(0).unwrap();
        let (side, boosters) = c.duplicated(payload, [0, 500, 400]).unwrap();
        assert_eq!(side.part(boosters), Some(Booster));
        assert_eq!(side.floating_count(), 2);
        let (p, a) = c.duplicated(rail, [500, 500, 0]).unwrap();
        let (mut p, b) = p.duplicated(a, [-500, 500, 0]).unwrap();
        assert_ne!(a, b);
        assert_eq!(p.floating_count(), 8);
        assert_eq!(p.copies(b), 2);
        p.rotate(a, false).unwrap();
        assert_eq!(p.degrees(a), 15);
        assert_eq!(p.degrees(b), 0);
        assert_eq!(p.degrees(rail), 0);
        let p = Craft::decode(&p.encode()).unwrap();
        let groups = p.floating_instances(0.);
        assert!((groups[0].center()[0] - 5.).abs() < 1e-5);
        assert!((groups[2].center()[0] + 5.).abs() < 1e-5);
        let wall = Surface {
            host: 0,
            degrees: 90,
            offset: 0,
            copies: 2,
        };
        let (built, second) = p.placed(Existing(b), wall, false).unwrap();
        assert_eq!(built.part(second), Some(Radial));
        assert_eq!(built.part(second + 1), Some(Booster));
        assert_eq!(built.action_stage(second), c.action_stage(rail));
        assert_eq!(built.action_stage(second + 1), c.action_stage(payload));
        assert_eq!(built.floating_count(), 4);
        assert_eq!(built.degrees(a), 15);
    }

    #[test]
    fn duplicates_share_the_limit_and_validate_positions() {
        let c = Craft::decode(&format!("KSP6 0 {}", "Ba".repeat(MAX_PARTS / 2))).unwrap();
        assert!(c.duplicated(usize::MAX, [0; 3]).is_err());
        assert!(c.duplicated(0, [i32::MIN; 3]).is_err());
        let (p, id) = c.duplicated(0, [500, 500, 500]).unwrap();
        assert_eq!(p.count() + p.floating_count(), MAX_PARTS);
        assert!(p.duplicated(0, [0; 3]).is_err());
        assert!(p.duplicated(id, [0; 3]).is_err());
        assert_eq!(Craft::decode(&p.encode()), Ok(p));
    }

    #[test]
    fn center_mount_moves_with_children_and_does_not_fly_while_parked() {
        let c = Craft::default();
        let (parked, i) = c.parked(6, [720, 430, -90], 0).unwrap();
        assert_eq!(parked.part(i), Some(Core));
        assert_eq!(parked.count() + parked.floating_count(), c.count());
        assert_eq!(parked.floating_count(), 3);
        let report = parked.check();
        assert_eq!(report.mass, 4960.);
        assert!(report.instances().iter().all(|v| !v.floating));
        let group = parked.floating_instances(0.);
        assert_eq!(group.len(), 3);
        assert!(group.iter().all(|v| v.index == i && v.floating));
        assert!((group[0].center()[1] - 4.30).abs() < 1e-5);
        let (parked, j) = parked.parked(i, [375, 983, 150], 0).unwrap();
        assert_eq!(i, j);
        assert_eq!(Craft::decode(&parked.encode()), Ok(parked.clone()));
        let seam = Node {
            index: 6,
            top: true,
        };
        assert!(parked.placed(Existing(i), seam, false).is_err());
        assert_eq!(parked.placed(Existing(i), seam, true).unwrap().0, c);
    }

    #[test]
    fn rail_payload_and_its_parent_each_keep_their_children() {
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let rail = c.attach(Radial, 0, 90, 0, 2).unwrap();
        let tank = c.mount(Tank, rail).unwrap();
        let (c, _) = c
            .placed(
                Source::New(Engine),
                Node {
                    index: tank,
                    top: false,
                },
                false,
            )
            .unwrap();
        let (mut c, _) = c
            .placed(
                Source::New(Capsule),
                Node {
                    index: tank,
                    top: true,
                },
                false,
            )
            .unwrap();
        let tank = tank + 1;
        let pose = Pose {
            offset: [11, -4, 5],
            rotation: [0, 0, -17],
        };
        c.set_pose(tank, pose).unwrap();
        let c = c.insert_stage(0).unwrap();
        let (p, i) = c.parked(tank, [450, 820, 260], 0).unwrap();
        assert!(p.open_rail(rail));
        assert_eq!(p.part(i), Some(Tank));
        assert_eq!(p.copies(i), 2);
        assert_eq!(p.pose(i), Some(pose));
        assert_eq!(p.floating_count(), 6);
        let group = p.floating_instances(2.);
        assert_eq!(group[0].part, Tank);
        assert_eq!(group.len(), 3);
        let (back, j) = p.placed(Existing(i), Placement::Rail(rail), false).unwrap();
        assert_eq!(back, c);
        assert_eq!(j, tank);
        let (p, i) = c.parked(rail, [190, 535, -465], 0).unwrap();
        assert_eq!(p.count(), 1);
        assert_eq!(p.floating_count(), 8);
        let wall = Surface {
            host: 0,
            degrees: 90,
            offset: 0,
            copies: 2,
        };
        let loaded = Craft::decode(&p.encode()).unwrap();
        assert_eq!(loaded, p);
        assert_eq!(loaded.placed(Existing(i), wall, false).unwrap().0, c);
        assert_eq!(p.removed(i).unwrap(), c.removed(rail).unwrap());
    }

    #[test]
    fn opening_an_incompatible_joint_keeps_the_lower_stage_intact() {
        let mut c = Craft::empty();
        for p in [Tank, Engine, Split, Core, Main] {
            c.insert(p, c.stack_len()).unwrap();
        }
        assert!(c.removed(2).is_err());
        let (p, i) = c.parked(2, [350, 590, 80], 0).unwrap();
        assert_eq!(p.count(), 2);
        assert_eq!(p.floating_count(), 3);
        let dock = Node {
            index: 1,
            top: false,
        };
        assert_eq!(p.placed(Existing(i), dock, false).unwrap().0, c);
    }

    #[test]
    fn parked_engine_follows_row_edits_through_save_and_reattachment() {
        let c = Craft::default().insert_stage(2).unwrap();
        let (p, id) = c.parked(7, [430, 760, 20], 0).unwrap();
        let restore = |parked: Craft| {
            let loaded = Craft::decode(&parked.encode()).unwrap();
            let socket = Node {
                index: 6,
                top: false,
            };
            loaded.placed(Existing(id), socket, false).unwrap().0
        };
        // Main must stay with the boosters when the separation row moves.
        for (parked, attached) in [
            (p.insert_stage(0), c.insert_stage(0)),
            (p.remove_stage(1), c.remove_stage(1)),
            (p.swap_stages(1, 2), c.swap_stages(1, 2)),
            (p.assign_stage(3, 2), c.assign_stage(3, 2)),
        ] {
            assert_eq!(restore(parked.unwrap()), attached.unwrap());
        }
        assert_eq!(restore(p.auto_staging()), c.auto_staging());
        let reset = p.swap_stages(1, 2).unwrap().auto_staging();
        assert_eq!(
            restore(reset.insert_stage(2).unwrap()).stage_rows(),
            c.stage_rows()
        );
    }

    #[test]
    fn detached_records_require_a_valid_root_and_share_the_part_limit() {
        for line in [
            "1,2,3,1,0,KSP6 0 -",
            "1,2,3,1,9,KSP6 0 Fa",
            "1,2,3,5,0,KSP6 0 Ba",
            "1,2,3,1,18446744073709551615,KSP6 0 Fa",
        ] {
            assert!(Craft::decode(&format!("KSP6 0 -\n{line}")).is_err());
        }
        let too_many = format!("KSP6 0 Aa{}", "\n1,2,3,8,0,KSP6 0 Ba".repeat(8));
        assert!(Craft::decode(&too_many).is_err());
    }
}
