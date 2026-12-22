//! Optional mixed-control stress run. No graphics or pacing.
//! Run with a course count followed by "pair" for two vehicles. Add
//! --restart to measure a checkpoint and reload once per simulated second.
//! --trace FILE writes a length-prefixed KTR checkpoint after every tick.
//! Use - for stdout to pipe directly to cmp. Time runs without trace I/O.
//! On macOS, add --cpu to record the current thread and report hitches.
use klone::flight::{
    mechanism::RunningGear,
    road::{BALL, Input, MountState, Pedal, Road},
};
use std::{
    fs::File,
    io::{BufWriter, Write},
    time::Instant,
};

#[cfg(target_os = "macos")]
fn thread_ns() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    // SAFETY: Darwin's CLOCK_THREAD_CPUTIME_ID from <time.h>. This
    // reads a supported clock on the calling thread with no pointers.
    unsafe { clock_gettime_nsec_np(16) }
}

#[cfg(not(target_os = "macos"))]
fn thread_ns() -> u64 {
    panic!("--cpu needs macOS");
}

fn main() {
    let mut state = 0x7fff93ab_u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state >> 8
    };
    let mut elapsed = Vec::new();
    let cpu = std::env::args_os().any(|arg| arg == "--cpu");
    let mut thread = Vec::new();
    let mut saves = Vec::new();
    let mut restores = Vec::new();
    let mut largest = 0;
    let restart = std::env::args().any(|arg| arg == "--restart");
    let mut args = std::env::args_os();
    let mut streaming = false;
    let mut trace = args.any(|arg| arg == "--trace").then(|| {
        let path = args.next().expect("--trace requires a new file path");
        streaming = path == "-";
        let writer: Box<dyn Write> = if streaming {
            Box::new(std::io::stdout().lock())
        } else {
            Box::new(File::create_new(path).expect("create new rover trace"))
        };
        BufWriter::new(writer)
    });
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
            let thread_start = cpu.then(thread_ns);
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
            let wall = start.elapsed().as_nanos() as u64;
            if let Some(before) = thread_start {
                let work = thread_ns().checked_sub(before).expect("thread clock");
                thread.push(work);
                if wall > 33_333_333 {
                    eprintln!("hitch course={course} tick={i} wall={wall} cpu={work} ns");
                }
            }
            elapsed.push(wall);
            if let Some(file) = &mut trace {
                let bytes = rig.checkpoint().unwrap();
                file.write_all(&(bytes.len() as u32).to_le_bytes()).unwrap();
                file.write_all(&bytes).unwrap();
            }
            if restart && i % 60 == 59 {
                let start = Instant::now();
                let bytes = rig.checkpoint().unwrap();
                saves.push(start.elapsed().as_nanos() as u64);
                let start = Instant::now();
                let next = Road::from_checkpoint(&bytes).unwrap();
                restores.push(start.elapsed().as_nanos() as u64);
                largest = largest.max(bytes.len());
                assert_eq!(next.checkpoint().unwrap(), bytes);
                rig = next;
            }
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
                    assert!(
                        w.stroke.abs() < RunningGear::TRAVEL_LIMIT + 0.0002,
                        "suspension {course} {i} {w:?}"
                    );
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
    if let Some(mut file) = trace {
        file.flush().unwrap();
        if streaming {
            return;
        }
    }
    let (at, _) = elapsed.iter().enumerate().max_by_key(|(_, t)| *t).unwrap();
    println!(
        "slowest course={} tick={}, over 5 ms={}",
        at / 1800,
        at % 1800,
        elapsed.iter().filter(|&&t| t > 5_000_000).count()
    );
    if cpu {
        println!(
            "slowest wall tick used {:.2} µs of thread CPU time",
            thread[at] as f64 * 0.001
        );
        let (at, _) = thread.iter().enumerate().max_by_key(|(_, t)| *t).unwrap();
        thread.sort_unstable();
        let percentile = |p: usize| thread[p * thread.len() / 100] as f64 * 0.001;
        println!(
            "thread CPU p50/p95/p99 {:.2}/{:.2}/{:.2} µs, max {:.2} µs course={} tick={}",
            percentile(50),
            percentile(95),
            percentile(99),
            *thread.last().unwrap() as f64 * 0.001,
            at / 1800,
            at % 1800
        );
    }
    if restart {
        println!("{} checkpoints, maximum {largest} bytes", saves.len());
        for (name, mut samples) in [("encode", saves), ("restore", restores)] {
            samples.sort_unstable();
            let at = |p: usize| samples[p * samples.len() / 100] as f64 * 0.001;
            println!(
                "{name} p50/p95/p99 {:.2}/{:.2}/{:.2} µs",
                at(50),
                at(95),
                at(99)
            );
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
