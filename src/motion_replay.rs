use super::*;
use crate::{
    encounter::Piece,
    epoch::Epoch,
    flight::{Body, OrbitalState},
};

#[test]
fn t09_motion_replay_preserves_two_impacts_in_a_moving_frame() {
    const DT: f64 = 1. / 120.;
    let scene = || {
        let mut rig = Mechanism::default();
        let wall = rig.insert(Rigid::fixed(Vec3::X * 0.125));
        let slab = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.125, 2., 1.));
        // The nearer ball is registered second. The wall's front face is at x = 0.
        let lanes = [(0.34, -1.), (0.16, 1.)].map(|(gap, y)| {
            let center = Vec3::new(-0.25 - gap, y, 0.);
            let ball = rig.insert(Rigid::sphere(center, 0.25, 2.).moving(Vec3::X * 1.5, Vec3::Z));
            let pair = rig.collide([wall, ball], [slab, Piece::sphere(Vec3::ZERO, 0.25)], 0.);
            (ball, pair)
        });
        (rig, lanes)
    };
    let key = FrameKey {
        id: 42,
        revision: 7,
    };
    let frame = OrbitalState {
        primary: Body::Vale,
        epoch: Epoch::new(1_000_000_000_000, 912_345_678).unwrap(),
        position: Vec3::X * 150_000_000_000.,
        velocity: Vec3::X * 7500.,
    };
    let (mut live, lanes) = scene();
    live.step(4. * DT, Vec3::ZERO).unwrap();
    live.recenter(lanes[0].0, Origin::new(Vec3::X * 64.));
    let restart = |saved: &[u8], expected_frame| {
        let (mut replay, _) = scene();
        let restored = replay.restore_motion(key, saved).unwrap();
        assert_eq!(restored, expected_frame);
        assert_eq!(replay.save_motion(key, restored).unwrap(), saved);
        replay
    };
    let mut replay = restart(&live.save_motion(key, frame).unwrap(), frame);

    let mut strikes = Vec::new();
    for tick in 1..=32 {
        let now = OrbitalState {
            epoch: frame.epoch.at_tick(tick, 120).unwrap(),
            position: frame.position + frame.velocity * (tick as f64 * DT),
            ..frame
        };
        live.step(DT, Vec3::ZERO).unwrap();
        replay.step(DT, Vec3::ZERO).unwrap();
        // The record includes each pose, rate, retained contact and reading.
        let expected = live.save_motion(key, now).unwrap();
        assert_eq!(
            replay.save_motion(key, now).unwrap(),
            expected,
            "tick {tick}"
        );
        for (lane, &(_, pair)) in lanes.iter().enumerate() {
            let hit = replay.contact(pair);
            if hit.impulse.len() > 1e-6 {
                assert!((hit.impulse + Vec3::X * 3.).len() < 1e-9);
                strikes.push((tick, lane, hit.last_impact.unwrap().ordinal()));
                // Resume with a retained contact and a nonzero impulse.
                replay = restart(&expected, now);
            } else {
                assert_eq!(hit.last_impact, None);
            }
        }
    }
    // The gaps close at ticks 12.8 and 27.2. The first save was at tick 4.
    assert_eq!(strikes, [(9, 1, 1), (24, 0, 2)]);
}

#[test]
fn t01_simultaneous_contacts_share_an_id_and_support_does_not_consume_one() {
    let mut rig = Mechanism::default();
    let floor = rig.insert(Rigid::fixed(Vec3::Y * -0.125));
    let slab = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(3., 0.125, 1.));
    let pairs = [-1., 1.].map(|x| {
        let ball = rig.insert(
            Rigid::sphere(Vec3::new(x, 0.25, 0.), 0.25, 1.).moving(Vec3::Y * -1., Vec3::ZERO),
        );
        rig.collide([floor, ball], [slab, Piece::sphere(Vec3::ZERO, 0.25)], 0.)
    });
    let gravity = Vec3::Y * -9.;
    let mut full = rig.clone();
    full.impact_cursor = u64::MAX;
    let stop = full.step(1. / 120., gravity).unwrap_err();
    assert_eq!(stop.elapsed, 0.);
    assert_eq!(stop.pair, pairs[0]);
    assert_eq!(full.impact_cursor, u64::MAX);
    for p in pairs {
        assert_eq!(full.contact(p).impulse, Vec3::ZERO);
    }

    rig.step(1. / 120., gravity).unwrap();
    for pair in pairs {
        let hit = rig.contact(pair);
        assert!(hit.impulse.y >= 1.);
        assert_eq!(hit.last_impact.unwrap().ordinal(), 1);
    }
    rig.step(1. / 120., gravity).unwrap();
    for pair in pairs {
        let steady = rig.contact(pair);
        assert!(steady.impulse.y > 0.);
        assert_eq!(steady.last_impact, None);
    }
    assert_eq!(rig.impact_cursor, 1);
}
