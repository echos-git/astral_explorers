use super::*;

fn chain(n: usize) -> Graph {
    let members = (0..n)
        .map(|i| Member {
            id: i as u64,
            mass: i as f64 + 1.,
            damage: 0.,
        })
        .collect();
    Graph::new(members, (1..n).map(|i| [i - 1, i]).collect()).unwrap()
}

fn unchanged(graph: &Graph, expected: &Snapshot) {
    let live = graph.snapshot();
    assert_eq!(live.timeline, expected.timeline);
    assert_eq!(live.revision(), expected.revision());
    assert!(Arc::ptr_eq(&live.members, &expected.members));
    assert!(Arc::ptr_eq(&live.topology, &expected.topology));
    assert!(Arc::ptr_eq(&live.changes, &expected.changes));
}

#[test]
fn t09_failed_reservations_recycled_slots_and_restored_revisions() {
    for n in [256, 65_536] {
        let mut graph = chain(n);
        let saved = graph.snapshot();
        let old = saved.handle(n - 1).unwrap();
        let neighbor = saved.handle(n - 2).unwrap();
        let replacement = Member {
            id: n as u64,
            mass: 12.,
            damage: 0.,
        };
        let delayed = || saved.prepare(&[Edit::Damage(old, 0.75)]).unwrap();
        let queued = delayed();
        let edits = [
            Edit::Cut([old, neighbor]),
            Edit::Damage(neighbor, 0.25),
            Edit::Replace(old, replacement),
        ];

        // Fail each reservation separately, including the final labels
        // after the cut and replacement have been applied privately.
        let mut bytes = 0;
        for request in [
            edits.len() * size_of::<Change>(),
            n * size_of::<Member>(),
            (n - 1) * size_of::<[usize; 2]>(),
            n * size_of::<usize>(),
            n * size_of::<u64>(),
        ] {
            bytes += request;
            assert_eq!(
                saved.prepare_bounded(&edits, bytes - 1).unwrap_err(),
                Error::Capacity
            );
            unchanged(&graph, &saved);
        }
        assert_eq!(
            saved
                .prepare(&[Edit::Replace(old, replacement)])
                .unwrap_err(),
            Error::InvalidLink
        );
        assert_eq!(
            saved
                .prepare(&[edits[0], edits[2], Edit::Damage(old, 1.)])
                .unwrap_err(),
            Error::StaleHandle
        );
        unchanged(&graph, &saved);
        let pending = saved.prepare_bounded(&edits, bytes).unwrap();
        unchanged(&graph, &saved);
        let now = graph.commit(pending).unwrap();
        assert_eq!(now.revision(), 1);
        assert_eq!(now.members()[n - 1], replacement);
        assert_eq!(now.components()[n - 1], replacement.id);
        assert_eq!(now.members()[n - 2].damage, 0.25);
        assert_eq!(
            now.changes(),
            &[
                Change::Cut([neighbor.id, old.id]),
                Change::Damage(neighbor.id, 0.25),
                Change::Replace(old.id, replacement),
            ]
        );
        assert_eq!(graph.commit(queued).unwrap_err(), Error::StaleRevision);
        assert_eq!(
            now.prepare(&[Edit::Damage(old, 1.)]).unwrap_err(),
            Error::StaleHandle
        );
        unchanged(&graph, &now);

        let fresh = now.handle(n - 1).unwrap();
        let abandoned = now.prepare(&[Edit::Join([fresh, neighbor])]).unwrap();
        let restored = graph.restore(&saved).unwrap();
        assert_eq!(restored.revision(), saved.revision());
        assert_eq!(restored.members(), saved.members());
        assert_eq!(restored.links(), saved.links());
        assert_eq!(restored.components(), saved.components());
        assert_eq!(restored.changes(), saved.changes());
        // Same logical IDs and revision. Neither branch can write into
        // the restored world, even after the revision number catches up.
        assert_eq!(graph.commit(delayed()).unwrap_err(), Error::StaleRevision);
        assert_eq!(
            restored.prepare(&[Edit::Damage(old, 1.)]).unwrap_err(),
            Error::StaleHandle
        );
        unchanged(&graph, &restored);
        let fixed = restored
            .prepare(&[Edit::Damage(restored.handle(n - 1).unwrap(), 0.125)])
            .unwrap();
        let corrected = graph.commit(fixed).unwrap();
        assert_eq!(corrected.revision(), now.revision());
        assert_eq!(graph.commit(abandoned).unwrap_err(), Error::StaleRevision);
        assert_eq!(corrected.members()[n - 1].damage, 0.125);
        assert!(Arc::ptr_eq(&restored.topology, &corrected.topology));
        unchanged(&graph, &corrected);
    }
}

#[test]
fn t09_bad_inputs_and_an_unrelated_writer_cannot_publish() {
    let mut graph = chain(2);
    let base = graph.snapshot();
    let a = base.handle(0).unwrap();
    let b = base.handle(1).unwrap();
    let other = chain(2).snapshot();
    let foreign = other
        .prepare(&[Edit::Damage(other.handle(0).unwrap(), 1.)])
        .unwrap();
    assert_eq!(graph.commit(foreign).unwrap_err(), Error::StaleRevision);
    for invalid in [
        Edit::Cut([a, a]),
        Edit::Join([a, b]),
        Edit::Damage(b, f64::NAN),
        Edit::Damage(a, 1.01),
    ] {
        assert!(base.prepare(&[Edit::Damage(a, 0.75), invalid]).is_err());
        unchanged(&graph, &base);
    }
    let m = base.members()[0];
    assert!(Graph::new(vec![m, m], vec![]).is_err());
    assert!(
        Graph::new(
            vec![Member {
                mass: f64::INFINITY,
                ..m
            }],
            vec![]
        )
        .is_err()
    );
    for edges in [vec![[0, 1], [1, 0]], vec![[0, 2]], vec![[1, 1]]] {
        assert!(Graph::new(base.members().to_vec(), edges).is_err());
    }
}

#[test]
fn t09_pad_graph_keeps_secondary_welds_and_individual_wet_masses() {
    let craft = Craft::decode("KSP7 0 BaBaDa 0,90,0,2,0,0,BaBa|1,4 1,6").unwrap();
    let mut graph = Graph::from_craft(&craft).unwrap();
    let base = graph.snapshot();
    assert_eq!(base.members().len(), 7);
    assert_eq!(
        base.members().iter().map(|m| m.mass).sum::<f64>(),
        craft.check().mass
    );
    assert_eq!(base.links().len(), 8);
    let cut = |slots: [usize; 2]| Edit::Cut(slots.map(|slot| base.handle(slot).unwrap()));
    let supported = graph.commit(base.prepare(&[cut([4, 3])]).unwrap()).unwrap();
    assert_eq!(supported.components(), &[0; 7]);
    let released = graph
        .commit(supported.prepare(&[cut([4, 1])]).unwrap())
        .unwrap();
    assert_eq!(released.components(), &[0, 0, 0, 0, 4, 0, 0]);
    assert!(Arc::ptr_eq(&released.members, &base.members));
}

#[test]
fn t09_worker_partitions_preserve_ordered_changes() {
    // One connected island. Only the first three members and the last
    // produce work, so some partitions supply empty output.
    let mut graph = chain(65_536);
    let original = graph.snapshot();
    let mut reference: Option<Snapshot> = None;
    for workers in [1, 2, 4, 8] {
        let base = graph.restore(&original).unwrap();
        let edits = std::thread::scope(|scope| {
            let n = base.members().len();
            let snapshot = &base;
            let jobs: Vec<_> = (0..workers)
                .map(|worker| {
                    scope.spawn(move || {
                        let mut changes = Vec::new();
                        for i in worker * n / workers..(worker + 1) * n / workers {
                            if i < 3 {
                                changes.push(Edit::Damage(
                                    snapshot.handle(i).unwrap(),
                                    (i + 1) as f64 / 8.,
                                ));
                            }
                            if i == n - 1 {
                                changes.push(Edit::Cut(
                                    [i, i - 1].map(|slot| snapshot.handle(slot).unwrap()),
                                ));
                            }
                        }
                        changes
                    })
                })
                .collect();
            // Merge in source range order, independent of completion order.
            jobs.into_iter()
                .flat_map(|j| j.join().unwrap())
                .collect::<Vec<_>>()
        });
        let next = graph.commit(base.prepare(&edits).unwrap()).unwrap();
        assert_eq!(
            next.changes(),
            &[
                Change::Damage(0, 0.125),
                Change::Damage(1, 0.25),
                Change::Damage(2, 0.375),
                Change::Cut([65534, 65535])
            ]
        );
        if let Some(expected) = &reference {
            assert_eq!(next.revision(), expected.revision());
            assert_eq!(next.members(), expected.members());
            assert_eq!(next.components(), expected.components());
            assert_eq!(next.links(), expected.links());
            assert_eq!(next.changes(), expected.changes());
        } else {
            reference = Some(next);
        }
    }
}
