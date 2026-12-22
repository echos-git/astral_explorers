//! T09. Flood the expected undirected edges independently of the graph's
//! component cache. Visit in stable ID order so each flood starts at its minimum.
use super::*;

fn check(snapshot: &Snapshot, members: &[Member], links: &[[usize; 2]]) {
    assert_eq!(snapshot.members(), members);
    assert_eq!(snapshot.links(), links);
    let mut neighbors = vec![Vec::new(); members.len()];
    for &[a, b] in links {
        neighbors[a].push(b);
        neighbors[b].push(a);
    }
    let mut order: Vec<_> = (0..members.len()).collect();
    order.sort_unstable_by_key(|&i| members[i].id);
    let mut labels = vec![None; members.len()];
    let mut stack = Vec::new();
    for root in order {
        stack.push(root);
        while let Some(i) = stack.pop() {
            if labels[i].is_none() {
                labels[i] = Some(members[root].id);
                stack.extend_from_slice(&neighbors[i]);
            }
        }
    }
    assert_eq!(snapshot.components().len(), members.len());
    for (slot, label) in labels.into_iter().enumerate() {
        assert_eq!(Some(snapshot.components()[slot]), label, "slot {slot}");
    }
}

#[test]
fn t09_cycle_then_bridge_preserves_member_state_in_either_order() {
    for n in [256_usize, 65_536] {
        let original: Vec<_> = (0..n)
            .map(|slot| Member {
                // An odd multiplier permutes slots at both power-of-two sizes.
                id: (1_u64 << 40) + ((slot * 593 + 41) % n) as u64,
                mass: 1. + slot as f64 / 16.,
                damage: (slot % 11) as f64 / 16.,
            })
            .collect();
        let mut ring: Vec<_> = (1..n).map(|i| [i - 1, i]).collect();
        ring.insert(1, [0, n - 1]);
        let (a, b) = (n / 4, 3 * n / 4);
        for [first, second] in [[a, b], [b, a]] {
            let mut graph = Graph::new(original.clone(), ring.clone()).unwrap();
            let base = graph.snapshot();
            let mut expected = original.clone();
            let mut links = ring.clone();
            for cut in [first, second] {
                let before = graph.snapshot();
                let edits = [
                    Edit::Cut([cut, cut - 1].map(|i| before.handle(i).unwrap())),
                    Edit::Damage(before.handle(cut).unwrap(), 0.875),
                ];
                let after = graph.commit(before.prepare(&edits).unwrap()).unwrap();
                links.retain(|&edge| edge != [cut - 1, cut]);
                expected[cut].damage = 0.875;
                check(&after, &expected, &links);
                let c = after.components();
                assert_eq!(c[a] == c[b], cut == first);
                assert_eq!(c[0], c[n - 1]);
            }
            let split = graph.snapshot();
            let seams = [second, first]
                .map(|i| Edit::Join([i, i - 1].map(|slot| split.handle(slot).unwrap())));
            let joined = graph.commit(split.prepare(&seams).unwrap()).unwrap();
            check(&joined, &expected, &ring);
            check(&base, &original, &ring);
        }
    }
}
