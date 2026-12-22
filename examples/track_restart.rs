//! T09. Exercise the real desktop executable in separate processes. Time
//! the first offscreen Metal frame and qualify it against an uninterrupted
//! track, the full checked motion record and the original BGRA readback.
use astral_explorers::{
    checkpoint::CheckpointStore,
    flight::road::{Input, Pedal, Road},
};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const LIMIT: usize = 64 * 1024;

fn capture(game: &Path, out: &Path) -> Command {
    let mut cmd = Command::new(game);
    cmd.env_remove("ASTRAL_EXPLORERS_PANEL")
        .env_remove("ASTRAL_EXPLORERS_RECORD_FRAME")
        .env_remove("ASTRAL_EXPLORERS_PROFILE")
        .env_remove("ASTRAL_EXPLORERS_PRESENT")
        .env_remove("ASTRAL_EXPLORERS_CLOUDS")
        .env_remove("ASTRAL_EXPLORERS_TERRAIN")
        .env_remove("ASTRAL_EXPLORERS_UI_SCALE")
        .env("ASTRAL_EXPLORERS_FIRST_FRAME", "bgra")
        .arg("--capture")
        .arg(out)
        .arg("track");
    cmd
}

fn reference(dir: &Path) -> io::Result<String> {
    // Sample controls directly. On this straight run a topology change
    // drops that driver's link for all subsequent ticks.
    let mut road = Road::paired();
    let go = Input {
        pedal: Pedal::Forward,
        steering: 0,
    };
    for _ in 0..516 {
        let [lead, peer] = road.revisions().map(|r| (r == 0).then_some(go));
        road.drive_units(lead, peer).unwrap();
    }
    assert_eq!(road.revisions(), [1, 1]);
    let (generation, payload) =
        CheckpointStore::open(dir)?.restore(LIMIT, |bytes| Ok(bytes.to_vec()))?;
    assert_eq!(generation, 1);
    // KTS v1, both selected but disconnected. Require all bytes of the
    // embedded KTR to match the independent effective control schedule.
    assert_eq!(&payload[..6], b"KTS\x01\0\0");
    assert_eq!(&payload[30..], road.checkpoint().unwrap());
    Ok(format!(
        "track generation=1 tick={} time={:.9} impacts={} revisions=[1, 1] links=[false, false]",
        road.control_tick(),
        road.view().time,
        road.impact_cursor()
    ))
}

struct Frame {
    ready: Duration,
    exit: Duration,
    rss: u64,
    state: String,
    pixels: Vec<u8>,
}

fn render(cmd: &mut Command) -> io::Result<Frame> {
    cmd.stderr(Stdio::piped()).stdout(Stdio::piped());
    let mut pixels = vec![0; 1440 * 900 * 4];
    let start = Instant::now();
    let mut child = cmd.spawn()?;
    let mut frame = None;
    let mut state = None;
    for line in BufReader::new(child.stderr.take().unwrap()).lines() {
        let line = line?;
        if let Some(rss) = line.strip_prefix("ASTRAL_EXPLORERS_FIRST_FRAME ") {
            assert!(frame.is_none());
            frame = Some((start.elapsed(), rss.parse::<u64>().unwrap()));
            child.stdout.take().unwrap().read_exact(&mut pixels)?;
        } else if line.starts_with("track generation=") {
            assert!(state.replace(line).is_none());
        } else {
            eprintln!("{line}");
        }
    }
    let status = child.wait()?;
    let exit = start.elapsed();
    assert!(status.success(), "{status}");
    let (ready, rss) = frame.expect("missing first-frame report");
    assert!(rss > 0);
    Ok(Frame {
        ready,
        exit,
        rss,
        state: state.expect("missing track state"),
        pixels,
    })
}

// Unchanged 4x MSAA captures occasionally differ by one level
// in one color channel. Reject alpha changes, larger errors or drift
// in more than one byte across the entire 1440 x 900 image.
fn compare(a: &[u8], b: &[u8]) -> Result<Option<usize>, usize> {
    if a.len() != b.len() {
        return Err(a.len().min(b.len()));
    }
    if a == b {
        return Ok(None);
    }
    let mut change = None;
    for (i, (&x, &y)) in a.iter().zip(b).enumerate() {
        if x != y {
            if i % 4 == 3 || x.abs_diff(y) != 1 || change.is_some() {
                return Err(i);
            }
            change = Some(i);
        }
    }
    Ok(change)
}

#[test]
fn t09_frame_tolerance_is_one_color_level_in_one_channel_only() {
    let a = &[40, 128, 20, 255];
    assert_eq!(compare(a, a), Ok(None));
    assert_eq!(compare(a, &[41, 128, 20, 255]), Ok(Some(0)));
    assert_eq!(compare(a, &[40, 128, 20, 254]), Err(3));
    assert_eq!(compare(a, &[40, 129, 19, 255]), Err(2));
    assert_eq!(compare(a, &[38, 128, 20, 255]), Err(0));
    assert_eq!(compare(a, &[40, 128, 20]), Err(3));
}

fn reject_units(game: &Path, dir: &Path, run: &Path) -> io::Result<()> {
    // Publish with a valid outer checksum. The nested KMF must still
    // reject a same-width change from metres to centimetres.
    let (_, mut payload) =
        CheckpointStore::open(run)?.restore(LIMIT, |bytes| Ok(bytes.to_vec()))?;
    let units = b"m |kg|s |rad";
    let offset = payload
        .windows(units.len())
        .position(|w| w == units)
        .unwrap();
    payload[offset..offset + 2].copy_from_slice(b"cm");
    let other = dir.join("wrong-units");
    CheckpointStore::open(&other)?.publish(LIMIT, &payload, |_| Ok(()))?;
    let out = dir.join("invalid.png");
    let failed = capture(game, &out).arg("resume").arg(other).output()?;
    let log = String::from_utf8_lossy(&failed.stderr);
    assert_eq!(failed.status.code(), Some(1), "{log}");
    assert!(log.contains("incompatible test track checkpoint"), "{log}");
    assert!(!log.contains("ASTRAL_EXPLORERS_FIRST_FRAME") && !out.try_exists()?);
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let game = args.next().expect("usage: track_restart GAME [RESTARTS]");
    let game = Path::new(&game);
    let count = args
        .next()
        .map_or(10, |s| s.to_str().unwrap().parse::<u32>().unwrap());
    assert!(args.next().is_none() && (1..=1000).contains(&count));
    let dir = env::temp_dir().join(format!(
        "astral-explorers-track-restart-{}",
        std::process::id()
    ));
    fs::create_dir(&dir)?;
    let run = dir.join("run");
    let first = dir.join("first.png");
    let saved = render(
        capture(game, &first)
            .args(["8.6", "pair", "--save"])
            .arg(&run),
    )?;
    let expected = reference(&run)?;
    assert_eq!(saved.state, expected);
    let png = fs::read(first)?;
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    reject_units(game, &dir, &run)?;
    // Leave a truncated next slot to exercise fallback on every restart.
    fs::write(run.join("0.kms"), b"KMS\x01\x02")?;
    eprintln!("{expected} units=rejected checksum_fallback=required");
    println!("restart,first_correct_us,exit_us,resident_bytes,exact_pixels,exact_png");
    let out = dir.join("resumed.png");
    for i in 1..=count {
        let f = render(capture(game, &out).arg("resume").arg(&run))?;
        assert_eq!(f.state, expected);
        let delta = compare(&saved.pixels, &f.pixels)
            .unwrap_or_else(|offset| panic!("restart {i} differs at BGRA byte {offset}"));
        if let Some(b) = delta {
            eprintln!(
                "restart={i} x={} y={} channel={} {} -> {}",
                b / 4 % 1440,
                b / 4 / 1440,
                b % 4,
                saved.pixels[b],
                f.pixels[b]
            );
        }
        let exact_png = fs::read(&out)? == png;
        fs::remove_file(&out)?;
        println!(
            "{i},{},{},{},{},{exact_png}",
            f.ready.as_micros(),
            f.exit.as_micros(),
            f.rss,
            delta.is_none()
        );
    }
    fs::remove_dir_all(dir)
}
