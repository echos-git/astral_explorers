//! Optional mixed-control stress run. No graphics or pacing.
//! Run with a course count followed by "pair" for two vehicles.
use klone::flight::{
    mechanism::RunningGear,
    road::{BALL, Input, MountState, Pedal, Road},
};
use std::time::Instant;

fn main() {
    let mut state = 0x7fff93ab_u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state >> 8
    };
    let mut elapsed = Vec::new();
    let mut peak_spin = 0f64;
    let mut peak_speed = 0f64;
    let mut worst_height = 0f64;
    let mut worst_travel = 0f64;
    let mut floor_depth = 0f64;
    let mut detached = 0;
    let runs = std::env::args()
        .nth(1)
        .map_or(24, |n| n.parse::<usize>().unwrap());
    let paired = std::env::args().nth(2).as_deref() == Some("pair");
    assert!(runs > 0);
    for course in 0..runs {
        let mut rig = if paired {
            Road::paired()
        } else {
            Road::new([0., -7., 7.][course % 3])
        };
        let mut command = Input {
            pedal: Pedal::Forward,
            steering: 0,
        };
        for i in 0..1800 {
            if i % 83 == 0 && i > 0 {
                let pedal = match random() % 9 {
                    0 => Pedal::Coast,
                    1 => Pedal::Brake,
                    2 | 3 => Pedal::Reverse,
                    4 => Pedal::Crawl,
                    _ => Pedal::Forward,
                };
                command = Input {
                    pedal,
                    steering: (random() % 3) as i8 - 1,
                };
            }
            let start = Instant::now();
            // Alternate broadcast, solo and opposing turns.
            let other = match (i / 83 + course) % 4 {
                0 => Input {
                    steering: -command.steering,
                    ..command
                },
                2 => Input::default(),
                _ => command,
            };
            rig.drive(command, other)
                .unwrap_or_else(|e| panic!("course={course} i={i} {e:?}"));
            let v = rig.view();
            let peer = rig.partner();
            elapsed.push(start.elapsed().as_nanos() as u64);
            for v in std::iter::once(v).chain(peer) {
                assert!(v.frame.center.len().is_finite() && v.motor_work.is_finite());
                peak_speed = peak_speed.max(v.speed.abs());
                worst_height = worst_height.max(v.frame.center.y.abs());
                assert!(
                    v.ball.center.y >= BALL - 0.0002,
                    "ball {course} {i} {:?}",
                    v.ball
                );
                for w in v.wheels {
                    let height = if w.mount == MountState::Detached {
                        detached += 1;
                        let axis = w.pose.ahead.cross(w.pose.up);
                        RunningGear::WIDTH * 0.5 * axis.y.abs()
                            + RunningGear::RADIUS * axis.x.hypot(axis.z)
                    } else {
                        RunningGear::RADIUS
                    };
                    let depth = height - w.pose.center.y;
                    floor_depth = floor_depth.max(depth);
                    assert!(depth < 0.0002, "wheel {course} {i} depth={depth} {w:?}");
                    peak_spin = peak_spin.max(w.spin.abs());
                    worst_travel = worst_travel.max(w.stroke.abs());
                }
                assert!(
                    v.frame.center.y > -0.1
                        && v.frame.center.y < 5.
                        && v.speed.abs() < 30.
                        && v.frame.center.x.abs() < 56.
                        && v.frame.center.z.abs() < 17.,
                    "{course} {i} {v:?}"
                );
            }
        }
        if course % 10 == 9 {
            eprintln!("ran {} courses", course + 1);
        }
    }
    elapsed.sort_unstable();
    let count = elapsed.len();
    println!(
        "{detached} detached wheel samples, peak tire intrusion {:.5} mm",
        1000. * floor_depth
    );
    let at = |p: usize| elapsed[p * count / 100] as f64 * 0.001;
    println!(
        "{count} ticks: p50/p95/p99 {:.2}/{:.2}/{:.2} µs, max {:.2} µs",
        at(50),
        at(95),
        at(99),
        elapsed[count - 1] as f64 * 0.001
    );
    println!(
        "peak |speed| {peak_speed:.5} m/s, height {worst_height:.5} m, spin {peak_spin:.5} rad/s, suspension {worst_travel:.7} m"
    );
}
