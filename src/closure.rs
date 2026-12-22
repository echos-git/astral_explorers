//! Force method for rigidly joined frames with redundant connections.
//! The first n-1 links are a spanning tree. A load at a redundant socket
//! contributes equal and opposite wrenches along its unique tree path D.
//! Compatibility gives (C_extra + Dᵀ C_tree D) q = Dᵀ u_tree - rest_extra.
//! The small dense factor depends only on rest geometry and material.
//! Changing fuel, spin or plastic offsets changes only the right hand side.
use super::{Deflection, Joint, Loads, MAX_PARTS, Set, Vec3, factor::Factor};

#[derive(Clone, Copy, Debug)]
struct Leg {
    index: usize,
    arm: Vec3,
    sign: f64,
}

impl Leg {
    /// Carry a test wrench at the closing socket back to this cut.
    fn back(self, w: Loads) -> Loads {
        Loads {
            force: w.force * self.sign,
            torque: (w.torque + self.arm.cross(w.force)) * self.sign,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Closure {
    legs: Vec<Leg>,
    offsets: Vec<usize>,
    pub cycles: Cycles,
    factor: Factor,
}

/// Each extra attachment closes one path in the spanning tree. Only
/// the tree needs to fit in a word, regardless of the number of welds.
#[derive(Clone, Debug, Default)]
pub(super) struct Cycles {
    tree: usize,
    paths: Vec<u64>,
}

impl Cycles {
    /// A tree edge can be bypassed iff some extra link crosses its
    /// cut. Prefer the shortest such fundamental cycle for display.
    /// Return its other connections as a set, in stable index order.
    pub fn bypass(&self, index: usize) -> Option<impl Iterator<Item = usize> + use<>> {
        let (mut path, extra) = if index < self.tree {
            let bit = 1 << index;
            let (i, &mask) = self
                .paths
                .iter()
                .enumerate()
                .filter(|&(_, &m)| m & bit != 0)
                .min_by_key(|&(_, &m)| m.count_ones())?;
            (mask ^ bit, Some(self.tree + i))
        } else {
            (*self.paths.get(index - self.tree)?, None)
        };
        Some(
            std::iter::from_fn(move || {
                if path == 0 {
                    return None;
                }
                let i = path.trailing_zeros() as usize;
                path &= path - 1;
                Some(i)
            })
            .chain(extra),
        )
    }
}

pub(super) fn packed(x: &[f64]) -> Loads {
    Loads {
        force: Vec3::new(x[0], x[1], x[2]),
        torque: Vec3::new(x[3], x[4], x[5]),
    }
}

fn components(d: Deflection) -> [f64; 6] {
    let a = d.translation;
    let b = d.rotation;
    [a.x, a.y, a.z, b.x, b.y, b.z]
}

impl Closure {
    pub fn new(tree: &[Joint], extra: &[Joint]) -> Self {
        if extra.is_empty() {
            return Self::default();
        }
        let mut descendants = [0_u64; MAX_PARTS];
        for j in tree {
            descendants[j.child] |= 1 << j.child;
            descendants[j.parent] |= descendants[j.child];
        }
        let mut shape = Self::default();
        shape.cycles.tree = tree.len();
        shape.cycles.paths.reserve_exact(extra.len());
        for link in extra {
            shape.offsets.push(shape.legs.len());
            let mut mask = 0;
            for (index, j) in tree.iter().enumerate() {
                let subtree = descendants[j.child];
                let a = subtree & (1 << link.child) != 0;
                let b = subtree & (1 << link.parent) != 0;
                if a != b {
                    mask |= 1 << index;
                    shape.legs.push(Leg {
                        index,
                        arm: link.socket - j.socket,
                        sign: if a { 1. } else { -1. },
                    });
                }
            }
            shape.cycles.paths.push(mask);
        }
        shape.offsets.push(shape.legs.len());

        // Probe a unit load once per row. Reciprocity lets us store
        // just the lower triangle, including bending/twist coupling.
        let mut twist = [Deflection::default(); MAX_PARTS];
        let mut local = Deflection::default();
        shape.factor = Factor::bake(6 * extra.len(), |r, c| {
            let source = r / 6;
            let target = c / 6;
            if c == 0 {
                let mut unit = [0.; 6];
                unit[r % 6] = 1.;
                let w = packed(&unit);
                twist[..tree.len()].fill(Deflection::default());
                for leg in shape.path(source) {
                    twist[leg.index] = tree[leg.index].flexibility.displacement(leg.back(w));
                }
                local = extra[source].flexibility.displacement(w);
            }
            let mut d = shape.delta(target, &twist);
            if source == target {
                d = d + local;
            }
            components(d)[c % 6]
        });
        shape
    }

    fn path(&self, i: usize) -> &[Leg] {
        &self.legs[self.offsets[i]..self.offsets[i + 1]]
    }

    fn delta(&self, i: usize, twist: &[Deflection]) -> Deflection {
        let mut d = Deflection::default();
        for leg in self.path(i) {
            d = d + twist[leg.index].shifted(leg.arm) * leg.sign;
        }
        d
    }

    /// Add sign * D q. The undo pass is only needed if a section
    /// acquires new permanent set during this same interval.
    pub fn apply(&self, tree: &[Joint], loads: &mut [Loads], q: &[f64], sign: f64) {
        for (i, x) in q.chunks_exact(6).enumerate() {
            let w = packed(x);
            for &leg in self.path(i) {
                let delta = leg.back(w);
                let out = &mut loads[tree[leg.index].child];
                out.force = out.force + delta.force * sign;
                out.torque = out.torque + delta.torque * sign;
            }
        }
    }

    #[inline(never)]
    pub fn enforce(
        &self,
        tree: &[Joint],
        extra: &[Joint],
        loads: &mut [Loads],
        history: &[Set],
        q: &mut [f64],
    ) {
        let mut twist = [Deflection::default(); MAX_PARTS];
        for (d, j) in twist.iter_mut().zip(tree) {
            *d = j.flexibility.displacement(loads[j.child]) + j.rest(&history[j.id]);
        }
        for (i, (x, j)) in q.chunks_exact_mut(6).zip(extra).enumerate() {
            x.copy_from_slice(&components(self.delta(i, &twist) - j.rest(&history[j.id])));
        }
        self.factor.solve(q);
        self.apply(tree, loads, q, -1.);
    }
}
