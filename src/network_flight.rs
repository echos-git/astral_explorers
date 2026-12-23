//! Keep socket service, the host clock and bounded guest replay off AppKit.
//! Only complete, verified pilot views enter the existing frame mailbox.
use super::*;
use crate::editor::Connection;
use astral_explorers::{
    craft::Craft,
    flight::Flight,
    pilot::multiplayer::{
        Brief, Input, Order, PILOTS, Request, Stamp,
        lan::{Guest, Host},
    },
};
use std::{io, net::SocketAddr};

enum Link {
    Opening(Connection, Craft),
    Hosting(Box<Host>),
    Joined(Box<Guest>),
    Closed(&'static str),
}

#[derive(Clone)]
struct Snapshot {
    run: Run,
    status: Result<Option<Brief>, &'static str>,
}

impl Link {
    fn poll(&mut self) -> io::Result<()> {
        if let Self::Opening(c, craft) = self {
            *self = match c.guest {
                Some(ticket) => {
                    Self::Joined(Box::new(Guest::connect(c.address, ticket, craft, c.site)?))
                }
                None => Self::Hosting(Box::new(Host::bind(c.address, craft, c.site)?)),
            };
        }
        match self {
            Self::Hosting(s) => s.poll(Instant::now()),
            Self::Joined(c) => c.poll(Instant::now()),
            _ => Ok(()),
        }
    }

    fn fail(&mut self, e: io::Error) {
        eprintln!("LAN flight ended ({e})");
        *self = Self::Closed(match e.kind() {
            io::ErrorKind::AddrInUse => "Another flight is using this address.",
            io::ErrorKind::AddrNotAvailable => "Choose this Mac's LAN address to host.",
            io::ErrorKind::ConnectionRefused => "No flight is listening at this address.",
            io::ErrorKind::InvalidData => "Flight mismatch. Check the build and part catalogue.",
            io::ErrorKind::TimedOut => "No response from the host.",
            io::ErrorKind::PermissionDenied => "Check local network access for Astral Explorers.",
            _ => "Connection closed. Check the host and free ship slots.",
        });
    }
}

impl physics_worker::Simulation for Link {
    type Command = Order;
    type View = Snapshot;

    fn command(&mut self, order: Order) {
        let result = match self {
            Self::Hosting(host) => host.send(order),
            Self::Joined(guest) => guest.send(order),
            _ => return,
        };
        if let Err(e) = result {
            self.fail(e);
        }
    }

    fn running(&self) -> bool {
        !matches!(self, Self::Closed(_))
    }

    fn tick(&mut self) -> bool {
        if let Err(e) = self.poll() {
            self.fail(e);
        }
        false
    }

    fn publish(&self, view: &mut Self::View) {
        let current = match self {
            Self::Opening(..) => None,
            Self::Hosting(s) => Some((s.session(), 0)),
            Self::Joined(c) => c.current(),
            Self::Closed(why) => {
                view.status = Err(why);
                return;
            }
        };
        view.status = Ok(current.and_then(|(s, id)| s.publish(id, &mut view.run)));
    }
}

pub(super) struct Network {
    writer: Worker<Link>,
    view: Visible<Snapshot>,
    address: SocketAddr,
    sequence: u64,
    displayed: Option<Stamp>,
    current: Option<Brief>,
}

impl Network {
    pub(super) fn brief(&self) -> Option<Brief> {
        self.current
    }

    pub(super) fn send(&mut self, input: Input) {
        let Some(seen) = self.displayed else { return };
        self.sequence += 1;
        self.writer.send(Order {
            seen,
            sequence: self.sequence,
            input,
        });
    }

    pub(super) fn refresh(&mut self, run: &mut Run) -> bool {
        // Input edges belong to the previous drawable. In particular an
        // increase cannot acknowledge a ballot arriving during this refresh.
        self.displayed = self.brief().map(|b| b.seen);
        if !self.writer.refresh(&mut self.view) {
            return false;
        }
        match self.view.status {
            Ok(Some(b)) => {
                self.current = Some(b);
                std::mem::swap(run, &mut self.view.run);
                true
            }
            // A frame can span TCP reads. Keep the previous verified
            // presentation and its input stamp until the next checksum.
            Ok(None) => false,
            Err(_) => {
                self.current = None;
                false
            }
        }
    }
}

impl Mission {
    pub(crate) fn network(editor: &Editor, connection: Connection) -> Result<Self, &'static str> {
        let run = Run::new(Flight::formation(&editor.craft, connection.site)?);
        let mut mission = Self::from_run(run.clone());
        let initial = Snapshot {
            run,
            status: Ok(None),
        };
        let writer = Worker::try_start(&initial, Link::Opening(connection, editor.craft.clone()))
            .map_err(|_| "Could not start the network worker")?;
        mission.network = Some(Box::new(Network {
            writer,
            view: Visible::new(initial),
            address: connection.address,
            sequence: 0,
            displayed: None,
            current: None,
        }));
        Ok(mission)
    }

    pub(crate) fn brief(&self) -> Option<Brief> {
        self.network.as_ref()?.brief()
    }

    pub(super) fn connecting(&self, g: &mut Canvas) -> Option<Action> {
        let network = self.network.as_ref()?;
        if network.brief().is_some() {
            return None;
        }
        g.fill(rect(0., 0., g.w, g.h), INK);
        let r = rect(g.w * 0.5 - 221., g.h * 0.5 - 100., 442., 200.);
        panel(g, r);
        g.center(
            r.cx(),
            r.y + 22.,
            16.,
            WHITE,
            BOLD,
            format_args!("LAN    {}", network.address),
        );
        let (color, message) = match network.view.status {
            Err(why) => (GOLD, why),
            _ => (BLUE, "Connecting and synchronizing flight..."),
        };
        g.center(r.cx(), r.y + 78., 14., color, NORMAL, message);
        Some(
            if key(
                g,
                rect(r.x + 61., r.y + 134., 320., 42.),
                "RETURN TO ASSEMBLY    ESC",
                true,
            ) || g.hit(27)
            {
                Action::Revert
            } else {
                Action::Stay
            },
        )
    }

    pub(super) fn lan_panel(g: &Canvas) -> Rect {
        rect(265., 4., (g.w * 0.5 - 440.).min(160.), 74.)
    }

    pub(super) fn next_ship(&mut self) {
        if let Some(n) = &mut self.network {
            n.send(Input::NextTarget);
        }
    }

    pub(super) fn network_hud(&mut self, g: &mut Canvas) {
        let Some(b) = self.brief() else { return };
        let r = Self::lan_panel(g);
        panel(g, r);
        g.center(
            r.cx(),
            r.y + 8.,
            13.,
            WHITE,
            BOLD,
            format_args!("LAN    P{}", b.pilot + 1),
        );
        g.center(
            r.cx(),
            r.y + 25.,
            11.,
            BLUE,
            MONO,
            format_args!("{} ONLINE", b.active.count_ones()),
        );
        if let Some(id) = b.target {
            if key(
                g,
                rect(r.x + 5., r.y + 40., r.w - 10., 28.),
                format_args!("TGT  P{}    5", id + 1),
                false,
            ) {
                self.next_ship();
            }
        } else {
            g.center(r.cx(), r.y + 48., 11., GOLD, BOLD, "HOSTING");
        }
        if b.vote.is_some() {
            let y = if self.view == View::Map { 112. } else { 172. };
            self.warp_notice(g, rect(g.w * 0.5 - 175., y, 350., 72.));
        }
    }

    fn warp_notice(&self, g: &mut Canvas, r: Rect) {
        let b = self.brief().unwrap();
        let v = b.vote.unwrap();
        panel(g, r);
        let n = v.proposer + 1;
        match v.request {
            Request::Rate(mode, index) => {
                let name = if mode == WarpMode::Physics {
                    "physics"
                } else {
                    "time"
                };
                g.center(
                    r.cx(),
                    r.y + 7.,
                    15.,
                    GOLD,
                    BOLD,
                    format_args!("P{n} requests {:.0}x {name} warp", mode.rates()[index]),
                );
            }
            Request::Node(time) => g.center(
                r.cx(),
                r.y + 7.,
                15.,
                GOLD,
                BOLD,
                format_args!("P{n} requests warp to MET {time:.1} s"),
            ),
        }
        let waiting = b.active & !v.agreed;
        struct Waiting(u8);
        impl std::fmt::Display for Waiting {
            fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                for i in 0..PILOTS {
                    if self.0 & (1 << i) != 0 {
                        write!(fmt, "  P{}", i + 1)?;
                    }
                }
                Ok(())
            }
        }
        let names = Waiting(waiting);
        g.center(
            r.cx(),
            r.y + 29.,
            12.,
            WHITE,
            MONO,
            format_args!(
                "{} / {} agreed    Waiting for{names}",
                v.agreed.count_ones(),
                b.active.count_ones()
            ),
        );
        let hint = if waiting & (1 << b.pilot) != 0 {
            "Period   Agree       Comma   Decline / slow"
        } else {
            "Comma   Cancel / slow"
        };
        g.center(r.cx(), r.y + 49., 13., BLUE, BOLD, hint);
    }

    pub(super) fn network_menu(&self, g: &mut Canvas, r: Rect) {
        let b = self.brief().unwrap();
        if b.vote.is_some() {
            self.warp_notice(g, r);
        } else {
            well(g, r);
            let role = if b.pilot == 0 { "HOST" } else { "GUEST" };
            let address = self.network.as_ref().unwrap().address;
            g.center(
                r.cx(),
                r.y + 13.,
                14.,
                WHITE,
                MONO,
                format_args!("{role}   P{}   {address}", b.pilot + 1),
            );
            g.center(
                r.cx(),
                r.y + 41.,
                13.,
                GOLD,
                BOLD,
                "Flight continues while the menu is open",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{flight::Site, pilot::multiplayer::lan::Ticket};
    use std::{net::TcpListener, thread, time::Duration};

    fn wait(m: &mut Mission, ready: impl Fn(Brief) -> bool) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            m.refresh(None);
            let status = m.network.as_ref().unwrap().view.status.unwrap();
            if status.is_some_and(&ready) {
                // Allow an input edge against the displayed ballot.
                m.refresh(None);
                return;
            }
            assert!(Instant::now() < until, "last LAN view {status:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn shows(m: &mut Mission, label: &str) {
        let mut frame = platform::Frame::default();
        let input = platform::test_input();
        let mut g = Canvas::new(&mut frame, &input);
        assert!(matches!(
            m.draw(&mut g, 0., &mut None, &mut CloudQuality::default()),
            Action::Stay
        ));
        assert!(
            g.f.texts[..g.text_count]
                .iter()
                .any(|t| t.text.contains(label)),
            "missing {label}"
        );
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_desktop_flight_map_and_menu_share_the_ballot() {
        let address = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let mut c = Connection {
            address,
            site: Site::Orbit,
            guest: None,
        };
        let mut editor = Editor::default();
        let mut host = Mission::network(&editor, c).unwrap();
        wait(&mut host, |b| b.active == 1);
        editor.load_jets();
        c.guest = Some(Ticket::new().unwrap());
        let mut guest = Mission::network(&editor, c).unwrap();
        wait(&mut guest, |b| b.active == 3);
        wait(&mut host, |b| b.active == 3);
        assert!(!host.translation_keys && guest.translation_keys);
        assert!(guest.run.sim.target().is_some());
        assert!(host.run.sim.target().is_some());

        press_warp(&mut guest, b'.', true);
        wait(&mut host, |b| b.vote.is_some());
        shows(&mut host, "P2 requests 2x physics warp");
        host.toggle_view();
        shows(&mut host, "Period   Agree");
        assert_eq!(host.warp_rate(), 1.);
        press_warp(&mut host, b'.', false);
        wait(&mut guest, |b| b.rate == 2.);
        wait(&mut host, |b| b.rate == 2.);
        guest.set_menu(true);
        shows(&mut guest, "Flight continues");
        press_warp(&mut guest, b',', false);
        wait(&mut host, |b| b.vote.is_none() && b.rate == 1.);
        press_warp(&mut host, b'.', true);
        wait(&mut guest, |b| b.vote.is_some());
        shows(&mut guest, "P1 requests");
        press_warp(&mut guest, b'.', false);
        wait(&mut host, |b| b.rate == 2.);
        drop(guest);
        wait(&mut host, |b| b.active == 1 && b.rate == 1.);
        // Editing the design in the bay cannot replace an existing ship.
        let mut guest = Mission::network(&Editor::default(), c).unwrap();
        wait(&mut guest, |b| b.active == 3 && b.seen.lease == 2);
        assert!(guest.translation_keys && guest.run.sim.has_rcs());
        drop(host);
        let deadline = Instant::now() + Duration::from_secs(5);
        while guest.brief().is_some() {
            guest.refresh(None);
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        shows(&mut guest, "RETURN TO ASSEMBLY");
    }
}
