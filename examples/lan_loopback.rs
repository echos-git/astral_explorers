//! Optional four-process T10 check. The same executable runs the host
//! and three independent guests on an ephemeral loopback port.
//! cargo run --frozen --no-default-features --release --example lan_loopback
use astral_explorers::{
    craft::Craft,
    flight::Site,
    pilot::{
        Command, WarpMode,
        multiplayer::{
            Brief, Input, Order, Session,
            lan::{Guest, Host, Ticket},
        },
    },
};
use std::{
    env, io,
    net::SocketAddr,
    process::Command as Process,
    thread,
    time::{Duration, Instant},
};

fn order(b: Brief, sequence: u64, cmd: Command) -> Order {
    Order {
        seen: b.seen,
        sequence,
        input: Input::Flight(cmd),
    }
}

fn tick(start: Instant) {
    assert!(start.elapsed() < Duration::from_secs(15), "flight stalled");
    thread::sleep(Duration::from_secs_f64(1. / 60.));
}

fn vernier() -> Craft {
    Craft::decode(include_str!("vernier.craft")).unwrap()
}

// Each guest toggles its own SAS once it observes the unilateral brake.
// The host stops advancing at the first boundary with all three changes.
// A guest can only exit after it verifies that same clock and checksum.
fn arrived(s: &Session, b: Brief) -> bool {
    b.active == 0b1111
        && b.rate == 10.
        && s.world().sas()
        && s.world().ships().skip(1).all(|f| !f.sas())
}

fn step(up: bool) -> Command {
    Command::WarpStep { up, physics: false }
}

fn guest(addr: SocketAddr, n: usize) -> io::Result<()> {
    assert!(addr.ip().is_loopback());
    let craft = if n == 1 {
        vernier()
    } else {
        Craft::decode("KSP7 0 AaBaDa").unwrap()
    };
    let start = Instant::now();
    let mut guest = Guest::connect(addr, Ticket::new()?, &craft, Site::Orbit)?;
    let mut ready = false;
    let mut braked = false;
    let mut offered = None;
    let mut sequence = 0;
    loop {
        tick(start);
        guest.poll(Instant::now())?;
        let Some((s, id)) = guest.current() else {
            continue;
        };
        let b = s.brief(id).unwrap();
        if !ready {
            println!(
                "P{} confirmed tick {} after {} ms",
                id + 1,
                s.tick(),
                start.elapsed().as_millis()
            );
            ready = true;
        }
        if sequence == 0 && b.vote.is_some() {
            assert_eq!(b.rate, 1.);
            let seen = *offered.get_or_insert_with(Instant::now);
            if seen.elapsed() >= Duration::from_millis([0, 20, 80, 500][id]) {
                sequence += 1;
                guest.send(order(b, sequence, step(true)))?;
            }
        } else if sequence == 1 && b.rate == 50. && id == 3 {
            sequence += 1;
            guest.send(order(b, sequence, step(false)))?;
        } else if !braked && b.rate == 10. {
            assert!(sequence > 0);
            guest.send(order(b, sequence + 1, Command::Sas))?;
            braked = true;
        } else if braked && arrived(s, b) {
            println!("P{} confirmed 10x at tick {}", id + 1, s.tick());
            return Ok(());
        }
    }
}

fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    if let Some(addr) = args.next() {
        let usage = || io::Error::other("Run lan_loopback without arguments");
        let addr = addr.parse().map_err(|_| usage())?;
        let n = args
            .next()
            .and_then(|arg| arg.parse().ok())
            .ok_or_else(usage)?;
        return guest(addr, n);
    }
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &vernier(), Site::Orbit)?;
    for _ in 0..360 {
        host.poll(Instant::now())?;
    }
    let mut children = Vec::new();
    for n in 1..=3 {
        children.push(
            Process::new(env::current_exe()?)
                .arg(host.address()?.to_string())
                .arg(n.to_string())
                .spawn()?,
        );
    }
    let start = Instant::now();
    let mut proposal = None;
    let mut accelerated = false;
    loop {
        tick(start);
        host.poll(Instant::now())?;
        let s = host.session();
        let b = s.brief(0).unwrap();
        if proposal.is_none() && b.active == 0b1111 {
            proposal = Some(Instant::now());
            host.send(order(b, 1, Command::Select(WarpMode::Time, 3)))?;
        } else if b.vote.is_some() {
            assert_eq!(b.rate, 1.);
        } else if !accelerated && b.rate == 50. {
            let wait = proposal.unwrap().elapsed();
            assert!(wait >= Duration::from_millis(500));
            println!("unanimous 50x after {} ms", wait.as_millis());
            accelerated = true;
        } else if accelerated && arrived(s, b) {
            println!("P1 confirmed 10x at tick {}", s.tick());
            break;
        }
    }
    for mut child in children {
        assert!(child.wait()?.success());
    }
    Ok(())
}
