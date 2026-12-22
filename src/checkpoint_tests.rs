use super::MotionStore;
use crate::{
    epoch::Epoch,
    flight::{
        Body, OrbitalState, Vec3,
        mechanism::{FrameKey, Mechanism, Rigid},
    },
};
use std::{fs, path::Path};

const KEY: FrameKey = FrameKey { id: 6, revision: 7 };

fn in_directory(name: &str, test: impl FnOnce(&Path)) {
    let root = std::env::temp_dir().join(format!("klone-{name}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    test(&root.join("checkpoints"));
    fs::remove_dir_all(root).unwrap();
}

fn scene(n: u32) -> Mechanism {
    let mut rig = Mechanism::default();
    rig.insert(Rigid::sphere(Vec3::X * f64::from(n), 0.5, 3.).moving(Vec3::Y, Vec3::Z));
    rig
}

fn frame(n: u32) -> OrbitalState {
    OrbitalState {
        primary: Body::Vale,
        epoch: Epoch::new(1_000_000_000_000, n).unwrap(),
        position: Vec3::X * 150_000_000_000.,
        velocity: Vec3::X * 7500.,
    }
}

fn check(store: &MotionStore, generation: u64, n: u32) {
    let mut restored = scene(0);
    let (found, instant) = store.restore(&mut restored).unwrap();
    assert_eq!((found, instant), (generation, frame(n)));
    assert_eq!(
        restored.save_motion(KEY, instant).unwrap(),
        scene(n).save_motion(KEY, frame(n)).unwrap()
    );
}

fn check_rejected(store: &MotionStore) {
    let mut live = scene(42);
    let before = live.save_motion(KEY, frame(42)).unwrap();
    assert!(store.restore(&mut live).is_err());
    assert_eq!(live.save_motion(KEY, frame(42)).unwrap(), before);
}

#[test]
fn t09_reopen_uses_the_last_publication_and_excludes_competing_writers() {
    in_directory("reopen", |dir| {
        let mut store = MotionStore::open(dir, KEY).unwrap();
        check_rejected(&store);
        assert!(MotionStore::open(dir, KEY).is_err());
        // Rewinding simulation time still publishes a newer generation.
        for (generation, n) in [(1, 8), (2, 9), (3, 5)] {
            assert_eq!(store.publish(&scene(n), frame(n)).unwrap(), generation);
        }
        let mut invalid = frame(6);
        invalid.position.x = f64::NAN;
        assert!(store.publish(&scene(6), invalid).is_err());
        drop(store);
        let other = FrameKey { revision: 8, ..KEY };
        let mut incompatible = MotionStore::open(dir, other).unwrap();
        check_rejected(&incompatible);
        assert!(incompatible.publish(&scene(7), frame(7)).is_err());
        drop(incompatible);
        check(&MotionStore::open(dir, KEY).unwrap(), 3, 5);
    });
}

#[test]
fn t09_unpublished_data_is_invisible_even_if_complete() {
    in_directory("pending", |dir| {
        let mut store = MotionStore::open(dir, KEY).unwrap();
        store.publish(&scene(1), frame(1)).unwrap();
        store.publish(&scene(2), frame(2)).unwrap();
        drop(store);
        let pending = dir.join("pending.kms");
        fs::rename(dir.join("0.kms"), &pending).unwrap();
        let mut store = MotionStore::open(dir, KEY).unwrap();
        check(&store, 1, 1);
        // Fail a write between validating the candidate and renaming it.
        fs::remove_file(&pending).unwrap();
        fs::create_dir(&pending).unwrap();
        assert!(store.publish(&scene(3), frame(3)).is_err());
        check(&store, 1, 1);
        fs::remove_dir(&pending).unwrap();
        fs::write(&pending, b"KMS").unwrap();
        assert_eq!(store.publish(&scene(4), frame(4)).unwrap(), 2);
        check(&store, 2, 4);
    });
}

#[test]
fn t09_damaged_newest_slot_can_be_replaced_without_losing_the_good_record() {
    in_directory("fallback", |dir| {
        let mut store = MotionStore::open(dir, KEY).unwrap();
        store.publish(&scene(1), frame(1)).unwrap();
        store.publish(&scene(2), frame(2)).unwrap();
        drop(store);

        // Flip a mantissa bit. The resulting velocity still passes finite checks.
        let newest = dir.join("0.kms");
        let mut bytes = fs::read(&newest).unwrap();
        let offset = bytes
            .windows(8)
            .position(|b| b == 7500_f64.to_le_bytes())
            .unwrap();
        bytes[offset] ^= 1;
        fs::write(&newest, bytes).unwrap();

        let mut store = MotionStore::open(dir, KEY).unwrap();
        check(&store, 1, 1);
        let replacement = store.publish(&scene(3), frame(3)).unwrap();
        check(&store, replacement, 3);
        drop(store);
        fs::write(newest, b"KMS").unwrap();
        check(&MotionStore::open(dir, KEY).unwrap(), 1, 1);
        fs::write(dir.join("1.kms"), b"KMS").unwrap();
        check_rejected(&MotionStore::open(dir, KEY).unwrap());
    });
}
