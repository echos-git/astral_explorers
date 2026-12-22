//! Resolve an edit against the current design. Only a complete, validated
//! design can replace it, whether the edit came from a drag or a shortcut.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    New(Part),
    Existing(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    First,
    Node {
        index: usize,
        top: bool,
    },
    Surface {
        host: usize,
        degrees: u16,
        offset: i16,
        copies: u8,
    },
    Rail(usize),
    /// Fit radial decouplers between an existing ring and its host.
    UnderRing(usize),
}

#[derive(Clone, Copy)]
pub(super) enum Location {
    Center(usize),
    Rail(usize),
    Side(usize, usize),
}
use Location::*;
type Edit<T> = Result<T, &'static str>;

fn joint(above: Part, below: Part) -> bool {
    // An engine may be shrouded against a structural ring. Its nozzle
    // cannot itself serve as an inline attachment.
    above.axial()
        && below.axial()
        && !below.pod()
        && (!above.motor()
            || matches!(
                below.spec().profile,
                Profile::Separator | Profile::Adapter { .. }
            ))
}
fn compatible(stack: &[Piece], slot: usize, part: Part) -> bool {
    part.axial()
        && slot <= stack.len()
        && (slot == 0 || joint(stack[slot - 1].part, part))
        && (slot == stack.len() || joint(part, stack[slot].part))
}

impl Craft {
    pub(super) fn locate(&self, index: usize) -> Option<Location> {
        if index < self.stack.len() {
            return Some(Center(index));
        }
        let mut offset = index - self.stack.len();
        for (b, r) in self.rings.iter().enumerate() {
            if offset < r.len() {
                return Some(if r.rail.is_some() && offset == 0 {
                    Rail(b)
                } else {
                    Side(b, offset - usize::from(r.rail.is_some()))
                });
            }
            offset -= r.len();
        }
        None
    }
    fn first(&self, b: usize) -> usize {
        self.stack.len() + self.rings[..b].iter().map(Ring::len).sum::<usize>()
    }
    pub fn part(&self, index: usize) -> Option<Part> {
        if self.is_floating(index) {
            return self.floating_part(index);
        }
        Some(match self.locate(index)? {
            Center(i) => self.stack[i].part,
            Rail(b) => self.rings[b].rail?,
            Side(b, i) => self.rings[b].stack[i].part,
        })
    }
    pub fn copies(&self, index: usize) -> u8 {
        if self.is_floating(index) {
            return self.floating_copies(index);
        }
        match self.locate(index) {
            Some(Rail(b) | Side(b, _)) => self.rings[b].copies,
            _ => 1,
        }
    }
    pub fn degrees(&self, index: usize) -> u16 {
        if self.is_floating(index) {
            return self.floating_degrees(index);
        }
        match self.locate(index) {
            Some(Center(i)) => u16::from(self.stack[i].turn) * 15,
            Some(Side(b, i)) if i != self.rings[b].anchor => {
                u16::from(self.rings[b].stack[i].turn) * 15
            }
            Some(Rail(b) | Side(b, _)) => self.rings[b].degrees,
            _ => 0,
        }
    }
    pub fn open_rail(&self, index: usize) -> bool {
        matches!(self.locate(index),Some(Rail(b)) if self.rings[b].stack.is_empty())
    }
    pub fn direct_mount(&self, index: usize) -> bool {
        matches!(self.locate(index), Some(Side(b,i)) if self.rings[b].rail.is_none() && self.rings[b].anchor==i)
    }
    pub fn held_part(&self, src: Source) -> Option<Part> {
        match src {
            Source::New(part) => Some(part),
            Source::Existing(i) => self.part(i),
        }
    }
    pub fn is_mount(&self, index: usize) -> bool {
        if self.is_floating(index) {
            return self.floating_mount(index);
        }
        match self.locate(index) {
            Some(Rail(_)) => true,
            Some(Side(b, i)) => self.rings[b].anchor == i,
            _ => false,
        }
    }
    pub fn can_surface(&self, source: Source) -> bool {
        match source {
            Source::New(p) => p.surface(),
            Source::Existing(i) if self.is_floating(i) => self.part(i).is_some_and(Part::surface),
            Source::Existing(i) => self.is_mount(i),
        }
    }

    pub(super) fn validate(&self) -> Edit<()> {
        if self.count() + self.floating_count() > MAX_PARTS {
            return Err("Part limit reached");
        }
        self.validate_floating()?;
        self.validate_sequence()?;
        let check_stack = |stack: &[Piece]| {
            stack.iter().all(|p| p.turn < 24 && p.part.axial())
                && stack
                    .windows(2)
                    .all(|pair| joint(pair[0].part, pair[1].part))
        };
        if !check_stack(&self.stack) {
            return Err("Incompatible stack nodes");
        }
        for r in &self.rings {
            let parent = self.stack.get(r.host).ok_or("Missing radial parent")?.part;
            if !parent.tank() {
                return Err("Attach to a tank wall");
            }
            if r.degrees >= 360
                || !SYMMETRY.contains(&r.copies)
                || f32::from(r.offset).abs() > parent.spec().height * 50. - 5.
            {
                return Err("Invalid surface position");
            }
            if r.stack.is_empty() {
                if r.rail.is_none() || r.anchor != 0 {
                    return Err("Missing radial part");
                }
                continue;
            }
            let root = r.stack.get(r.anchor).ok_or("Missing radial root")?;
            if (root.part.booster() || root.part.jet()) && r.stack.len() == 1 && root.turn == 0 {
                continue;
            }
            if !root.part.tank()
                || !check_stack(&r.stack)
                || r.stack.iter().any(|p| p.part.separator())
            {
                return Err("Incompatible side stack");
            }
        }
        // Cylindrical envelopes for the load-bearing hulls. Decorative fins
        // and folded gear remain outside this coarse clearance check.
        let layout = self.layout();
        for (i, a) in layout.iter().enumerate() {
            for b in &layout[..i] {
                if a.column == b.column
                    || a.depth >= b.bottom() - 0.001
                    || b.depth >= a.bottom() - 0.001
                {
                    continue;
                }
                let radius = |v: &Instance| {
                    if v.part.rail() && (!a.part.rail() || !b.part.rail()) {
                        RAIL_DEPTH * 0.5
                    } else {
                        v.part.spec().width * 0.5
                    }
                };
                if (a.x - b.x).hypot(a.z - b.z) + 0.001 < radius(a) + radius(b) {
                    return Err("Parts overlap");
                }
            }
        }
        Ok(())
    }

    // Every node, including one on an outboard tank, is addressed by the
    // piece on one side of it. Interior seams are never ordinary sockets.
    fn node(
        &self,
        source: Source,
        index: usize,
        top: bool,
        ctrl: bool,
    ) -> Edit<(Option<usize>, usize)> {
        let part = self.held_part(source).ok_or("Missing part")?;
        let (branch, i, stack) = match self.locate(index) {
            Some(Center(i)) => (None, i, &self.stack),
            Some(Side(b, i)) if !part.separator() => (Some(b), i, &self.rings[b].stack),
            _ => return Err("No stack node"),
        };
        let slot = i + usize::from(!top);
        if slot != 0 && slot != stack.len() && !(ctrl && part.inline()) {
            return Err("Hold Ctrl to insert");
        }
        if let Source::Existing(from) = source {
            let old = match self.locate(from) {
                Some(Center(j)) if branch.is_none() => j,
                Some(Side(b, j)) if branch == Some(b) => j,
                _ => return Err("Move within this stack"),
            };
            if slot == old || slot == old + 1 {
                return Err("Already attached here");
            }
        }
        if !compatible(stack, slot, part) {
            return Err("Incompatible stack nodes");
        }
        Ok((branch, slot))
    }
    pub fn can_node(&self, source: Source, index: usize, top: bool, ctrl: bool) -> bool {
        if let Source::Existing(i) = source
            && self.is_floating(i)
        {
            return self
                .part(i)
                .is_some_and(|p| self.node(Source::New(p), index, top, ctrl).is_ok());
        }
        self.node(source, index, top, ctrl).is_ok()
    }

    /// Build a private candidate from the same rules for preview and commit.
    pub fn placed(&self, source: Source, target: Placement, ctrl: bool) -> Edit<(Self, usize)> {
        self.placed_rotated(source, target, ctrl, 0)
    }
    pub fn placed_rotated(
        &self,
        source: Source,
        target: Placement,
        ctrl: bool,
        turns: u8,
    ) -> Edit<(Self, usize)> {
        if let Source::Existing(i) = source
            && self.is_floating(i)
        {
            return self.reattach(i, target, ctrl, turns);
        }
        let mut next = self.clone();
        next.begin_geometry_edit();
        let part = self.held_part(source).ok_or("Missing part")?;
        let selected = match target {
            Placement::First if self.is_empty() && part.axial() => {
                next.stack.push(Piece::new(part));
                0
            }
            Placement::First => return Err("Start with a stack part"),
            Placement::Node { index, top } => {
                let (branch, slot) = self.node(source, index, top, ctrl)?;
                let mut to = slot;
                let stack = match branch {
                    None => &mut next.stack,
                    Some(b) => &mut next.rings[b].stack,
                };
                let from = match source {
                    Source::New(_) => None,
                    Source::Existing(i) => Some(match self.locate(i).unwrap() {
                        Center(i) | Side(_, i) => i,
                        Rail(_) => unreachable!(),
                    }),
                };
                let piece = if let Some(i) = from {
                    to -= usize::from(i < slot);
                    stack.remove(i)
                } else {
                    Piece::new(part)
                };
                stack.insert(to, piece);
                let remap = |i: usize| {
                    if from == Some(i) {
                        return to;
                    }
                    let i = i - usize::from(from.is_some_and(|old| old < i));
                    i + usize::from(i >= to)
                };
                if let Some(b) = branch {
                    let r = &mut next.rings[b];
                    r.anchor = remap(r.anchor);
                    self.first(b) + usize::from(r.rail.is_some()) + to
                } else {
                    for r in &mut next.rings {
                        r.host = remap(r.host)
                    }
                    to
                }
            }
            Placement::Surface {
                host,
                degrees,
                offset,
                copies,
            } => {
                if !self.can_surface(source) {
                    return Err("Use a stack node");
                }
                match source {
                    Source::New(_) => {
                        let first = self.first(self.rings.len());
                        let rail = part.rail().then_some(part);
                        next.rings.push(Ring {
                            host,
                            degrees,
                            offset,
                            copies,
                            rail,
                            rail_pose: Pose::default(),
                            rail_stage: None,
                            rail_config: Config::default(),
                            anchor: 0,
                            stack: if rail.is_some() {
                                vec![]
                            } else {
                                vec![Piece::new(part)]
                            },
                        });
                        first
                    }
                    Source::Existing(i) => {
                        let Some(Rail(b) | Side(b, _)) = self.locate(i) else {
                            unreachable!()
                        };
                        let r = &mut next.rings[b];
                        (r.host, r.degrees, r.offset, r.copies) = (host, degrees, offset, copies);
                        i
                    }
                }
            }
            Placement::Rail(index) => {
                if !self.open_rail(index) || !self.can_surface(source) || part.rail() {
                    return Err("Need a free radial rail");
                }
                let Some(Rail(mut b)) = self.locate(index) else {
                    unreachable!()
                };
                match source {
                    Source::New(_) => next.rings[b].stack.push(Piece::new(part)),
                    Source::Existing(i) => {
                        let Some(Side(old, _)) = self.locate(i) else {
                            unreachable!()
                        };
                        next.rings[b].stack = std::mem::take(&mut next.rings[old].stack);
                        next.rings[b].anchor = std::mem::take(&mut next.rings[old].anchor);
                        if next.rings[old].rail.is_none() {
                            next.rings.remove(old);
                            b -= usize::from(old < b);
                        }
                    }
                }
                next.first(b) + 1 + next.rings[b].anchor
            }
            Placement::UnderRing(i) => {
                if !ctrl || !matches!(source, Source::New(p) if p.rail()) || !self.direct_mount(i) {
                    return Err("Ctrl fits a rail under a side part");
                }
                let Some(Side(b, _)) = self.locate(i) else {
                    unreachable!()
                };
                next.rings[b].rail = Some(part);
                next.first(b)
            }
        };
        // Rails dictate the azimuth and symmetry of their payload.
        if turns != 0 && !matches!(target, Placement::Rail(_) | Placement::UnderRing(_)) {
            next.turn(selected, turns)?;
        }
        next.validate()?;
        next.finish_geometry_edit();
        Ok((next, selected))
    }

    /// Programmatic construction by explicit stack index.
    pub fn insert(&mut self, part: Part, index: usize) -> Edit<()> {
        let n = self.stack.len();
        if index > n {
            return Err("Invalid attachment point");
        }
        let target = if n == 0 {
            Placement::First
        } else if index == n {
            Placement::Node {
                index: n - 1,
                top: false,
            }
        } else {
            Placement::Node { index, top: true }
        };
        *self = self.placed(Source::New(part), target, true)?.0;
        Ok(())
    }
    pub fn attach(
        &mut self,
        part: Part,
        host: usize,
        degrees: u16,
        offset: i16,
        copies: u8,
    ) -> Edit<usize> {
        let (next, i) = self.placed(
            Source::New(part),
            Placement::Surface {
                host,
                degrees,
                offset,
                copies,
            },
            false,
        )?;
        *self = next;
        Ok(i)
    }
    pub fn mount(&mut self, part: Part, rail: usize) -> Edit<usize> {
        let (next, i) = self.placed(Source::New(part), Placement::Rail(rail), false)?;
        *self = next;
        Ok(i)
    }
    pub fn removed(&self, index: usize) -> Edit<Self> {
        if self.is_floating(index) {
            return self.discard_floating(index);
        }
        let mut next = self.clone();
        next.begin_geometry_edit();
        match self.locate(index).ok_or("Missing part")? {
            Center(i) => {
                next.stack.remove(i);
                next.rings.retain(|r| r.host != i);
                for r in &mut next.rings {
                    r.host -= usize::from(r.host > i)
                }
            }
            Rail(b) => {
                next.rings.remove(b);
            }
            Side(b, i) => {
                let r = &mut next.rings[b];
                if i != r.anchor {
                    r.stack.remove(i);
                    r.anchor -= usize::from(r.anchor > i);
                } else if r.rail.is_some() {
                    r.anchor = 0;
                    r.stack.clear();
                } else {
                    next.rings.remove(b);
                }
            }
        }
        next.validate()?;
        next.finish_geometry_edit();
        Ok(next)
    }
    pub fn rotate(&mut self, index: usize, left: bool) -> Edit<()> {
        let mut next = self.clone();
        next.turn(index, if left { 23 } else { 1 })?;
        next.validate()?;
        next.refit_welds();
        *self = next;
        Ok(())
    }
    pub(super) fn turn(&mut self, index: usize, turns: u8) -> Edit<()> {
        if self.is_floating(index) {
            return self.turn_floating(index, turns);
        }
        let twist = |p: &mut Piece| p.turn = (p.turn + turns % 24) % 24;
        match self.locate(index).ok_or("Missing part")? {
            Center(i) => twist(&mut self.stack[i]),
            Side(b, i) if self.rings[b].anchor != i => twist(&mut self.rings[b].stack[i]),
            Rail(b) | Side(b, _) => {
                let r = &mut self.rings[b];
                r.degrees = (r.degrees + u16::from(turns) * 15) % 360;
            }
        }
        Ok(())
    }
    pub fn nudge(&self, index: usize, up: bool, ctrl: bool) -> Edit<(Self, usize)> {
        if self.is_floating(index) {
            return self.nudge_floating(index, up);
        }
        if let Some(Rail(b) | Side(b, _)) = self.locate(index)
            && self.is_mount(index)
        {
            let mut next = self.clone();
            next.rings[b].offset += if up { -10 } else { 10 };
            next.validate()?;
            next.refit_welds();
            return Ok((next, index));
        }
        let adjacent = if up {
            index.checked_sub(1).ok_or("Already at top")?
        } else {
            index + 1
        };
        self.placed(
            Source::Existing(index),
            Placement::Node {
                index: adjacent,
                top: up,
            },
            ctrl,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Placement::*;
    use Source::*;

    #[test]
    fn both_sides_of_an_occupied_joint_require_ctrl_and_an_inline_piece() {
        let mut craft = Craft::empty();
        craft.insert(Tank, 0).unwrap();
        craft.insert(Core, 1).unwrap();
        for target in [
            Node {
                index: 0,
                top: false,
            },
            Node {
                index: 1,
                top: true,
            },
        ] {
            for p in PARTS {
                assert!(craft.placed(New(p), target, false).is_err());
                let edit = craft.placed(New(p), target, true);
                assert_eq!(edit.is_ok(), p.inline(), "{p:?}");
            }
        }
        let seam = Node {
            index: 1,
            top: true,
        };
        let (fixed, _) = craft.placed(New(Adapter), seam, true).unwrap();
        let (split, _) = craft.placed(New(Split), seam, true).unwrap();
        assert_eq!(fixed.check().groups.len(), 1);
        assert_eq!(split.check().groups.len(), 2);
        assert_eq!(fixed.removed(1).unwrap(), craft);
        assert_eq!(split.removed(1).unwrap(), craft);
        assert!(
            fixed
                .placed(
                    Existing(0),
                    Node {
                        index: 2,
                        top: true
                    },
                    false
                )
                .is_err()
        );
        assert!(fixed.nudge(0, false, false).is_err());
        assert!(fixed.nudge(0, false, true).is_ok());
        assert_eq!(Craft::default().removed(4).unwrap().check().groups.len(), 1);
    }

    #[test]
    fn cyclic_groups_are_even_and_clearance_is_atomic() {
        for copies in SYMMETRY {
            let mut c = Craft::empty();
            c.insert(Core, 0).unwrap();
            let handle = c.attach(Booster, 0, 23, -35, copies).unwrap();
            let report = c.check();
            let boosters = &report.instances()[1..];
            assert_eq!(boosters.len(), copies as usize);
            if copies.is_multiple_of(2) {
                let (first, opposite) = boosters.split_at(boosters.len() / 2);
                for (a, b) in first.iter().zip(opposite) {
                    assert_eq!((a.x, a.z), (-b.x, -b.z));
                }
            }
            for (i, v) in boosters.iter().enumerate() {
                let a = 23f32.to_radians() + std::f32::consts::TAU * i as f32 / f32::from(copies);
                assert_eq!(v.index, handle);
                assert!((v.x - 2.42 * a.sin()).abs() < 1e-5);
                assert!((v.z - 2.42 * a.cos()).abs() < 1e-5);
                assert!((v.depth + 0.88).abs() < 1e-5);
            }
            let before = c.clone();
            assert!(c.attach(Booster, 0, 23, -35, 1).is_err());
            assert_eq!(c, before);
            c.rotate(handle, false).unwrap();
            assert_eq!(c.degrees(handle), 38);
            c.rotate(0, false).unwrap();
            assert!((c.check().instances()[1].angle - 53f32.to_radians()).abs() < 1e-5);
            assert_eq!(c.removed(0).unwrap(), Craft::empty());
        }
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        let rail = c.attach(Radial, 0, 0, 0, 8).unwrap();
        assert!(c.mount(Core, rail).is_err());
        assert!(c.open_rail(rail));
        assert!(c.attach(Radial, 0, 15, 0, 1).is_err());
    }

    #[test]
    fn shifting_the_parent_keeps_its_children_and_stage() {
        let mut c = Craft::default();
        let initial = c.check();
        c.insert(Tank, 2).unwrap();
        let advanced = c.check();
        let root = |c: &Report| *c.instances().iter().find(|i| i.part == Booster).unwrap();
        let a = root(&initial);
        let b = root(&advanced);
        assert!((b.depth - a.depth - Tank.spec().height).abs() < 1e-5);
        assert_eq!(advanced.groups[1].stage.thrust, 620000.);
        assert_eq!(advanced.groups[0].stage.thrust, 65000.);
        assert_eq!(c.removed(2).unwrap(), Craft::default());
        assert!(c.placed(New(Radial), UnderRing(b.index), false).is_err());
        let rack = c.attach(Radial, 7, 0, 0, 2).unwrap();
        let (moved, booster) = c
            .placed(Existing(b.index), Placement::Rail(rack), false)
            .unwrap();
        assert_eq!(moved.part(booster), Some(Booster));
        assert_eq!(moved.part(booster - 1), Some(Radial));
        assert_eq!(moved.check().groups.len(), 3);
        let (nudged, _) = moved.nudge(booster, true, false).unwrap();
        for (v, old) in nudged
            .check()
            .instances()
            .iter()
            .zip(moved.check().instances())
        {
            let rise = if v.column > 0 { 0.1 } else { 0. };
            assert!((old.depth - v.depth - rise).abs() < 1e-5);
        }
    }
}
