//! Single-writer control authority. Each target owns its own lease and
//! queue. Group control sends one independently checked order per target.
//! This module checks ownership and scheduling. The caller authenticates
//! the pilot and validates the physical demand for this vehicle.
#[path = "rover_order.rs"]
mod rover_order;
pub use rover_order::RoverOrderError;

const WINDOW: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    pub world: u64,
    pub timeline: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lease {
    session: Session,
    unit: u32,
    topology: u64,
    generation: u64,
    owner: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order<D> {
    pub lease: Lease,
    pub sequence: u64,
    /// First control boundary affected. Never silently retime an order.
    pub effective: u64,
    pub demand: D,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejection {
    WrongTarget,
    StaleLease,
    WrongOwner,
    Replayed,
    Late,
    TooEarly,
    Reordered,
    Expired,
}

/// One replaceable setpoint per boundary, up to eight ticks ahead. Ordered
/// samples persist until superseded or revoked. One-shot operations such
/// as stage separation must use an event queue, never a held setpoint.
#[derive(Clone, Debug)]
pub struct Port<D: Copy> {
    session: Session,
    unit: u32,
    topology: u64,
    generation: u64,
    owner: Option<u32>,
    next: u64,
    deadline: u64,
    latest: Option<(u64, u64)>,
    held: Option<D>,
    queue: [Option<D>; WINDOW],
}

impl<D: Copy> Port<D> {
    pub fn new(session: Session, unit: u32, topology: u64, next: u64) -> Self {
        Self {
            session,
            unit,
            topology,
            generation: 0,
            owner: None,
            next,
            deadline: u64::MAX,
            latest: None,
            held: None,
            queue: [None; WINDOW],
        }
    }

    pub fn boundary(&self) -> u64 {
        self.next
    }
    pub fn topology(&self) -> u64 {
        self.topology
    }
    pub fn lease(&self) -> Option<Lease> {
        self.owner.map(|owner| Lease {
            session: self.session,
            unit: self.unit,
            topology: self.topology,
            generation: self.generation,
            owner,
        })
    }

    fn revoke(&mut self) {
        self.owner = None;
        self.deadline = u64::MAX;
        self.latest = None;
        self.held = None;
        self.queue.fill(None);
    }

    /// Issue fresh authority even when reconnecting the same pilot.
    pub fn grant(&mut self, owner: u32) -> Lease {
        self.revoke();
        self.generation = self
            .generation
            .checked_add(1)
            .expect("control term overflow");
        self.owner = Some(owner);
        self.lease().unwrap()
    }

    /// A split or capture invalidates outstanding orders and requires a
    /// new explicit grant. Merely losing fuel does not change topology.
    pub fn reconfigure(&mut self, topology: u64) {
        if self.topology != topology {
            self.revoke();
            self.topology = topology;
        }
    }

    fn validate(&self, lease: Lease) -> Result<(), Rejection> {
        if lease.session != self.session
            || lease.unit != self.unit
            || lease.topology != self.topology
        {
            return Err(Rejection::WrongTarget);
        }
        if self.lease() != Some(lease) {
            return Err(Rejection::StaleLease);
        }
        Ok(())
    }

    /// Revoke at the beginning of this boundary. An earlier deadline
    /// cannot be extended by a later disconnect notice.
    pub fn disconnect(&mut self, lease: Lease, at: u64) -> Result<(), Rejection> {
        self.validate(lease)?;
        if at < self.next {
            return Err(Rejection::Late);
        }
        if at == self.next {
            self.revoke();
        } else {
            self.deadline = self.deadline.min(at);
        }
        Ok(())
    }

    /// Rejects are side-effect free. A retry that failed validation does
    /// not consume its sequence number or displace previously accepted work.
    pub fn submit(&mut self, sender: u32, order: Order<D>) -> Result<(), Rejection> {
        self.validate(order.lease)?;
        if order.lease.owner != sender {
            return Err(Rejection::WrongOwner);
        }
        let at = order.effective;
        if at < self.next {
            return Err(Rejection::Late);
        }
        if at >= self.deadline {
            return Err(Rejection::Expired);
        }
        if at - self.next >= WINDOW as u64 {
            return Err(Rejection::TooEarly);
        }
        if let Some((seq, tick)) = self.latest {
            if order.sequence <= seq {
                return Err(Rejection::Replayed);
            }
            if at < tick {
                return Err(Rejection::Reordered);
            }
        }
        self.latest = Some((order.sequence, at));
        self.queue[at as usize % WINDOW] = Some(order.demand);
        Ok(())
    }

    /// Call once per accepted control boundary, before advancing that
    /// target's simulation. A disconnected unit receives no active drive.
    pub fn sample(&mut self) -> Option<D> {
        let i = self.next as usize % WINDOW;
        if let Some(d) = self.queue[i].take() {
            self.held = Some(d);
        }
        let value = self.held;
        self.next = self.next.checked_add(1).expect("control tick overflow");
        if self.next == self.deadline {
            self.revoke();
        }
        value
    }
}

#[test]
fn t06_leases_reject_late_duplicates_future_replays_and_stale_owners() {
    use Rejection::*;
    let session = Session {
        world: 11,
        timeline: 8,
    };
    let mut p = Port::new(session, 3, 17, 41);
    let lease = p.grant(7);
    let order = |sequence, effective, demand| Order {
        lease,
        sequence,
        effective,
        demand,
    };
    let first = order(1, 41, 2);
    assert_eq!(p.submit(8, first), Err(WrongOwner));
    for mut stale in [
        Port::new(
            Session {
                world: 10,
                ..session
            },
            3,
            17,
            41,
        ),
        Port::new(
            Session {
                timeline: 7,
                ..session
            },
            3,
            17,
            41,
        ),
        Port::new(session, 4, 17, 41),
    ] {
        stale.grant(7);
        assert_eq!(stale.submit(7, first), Err(WrongTarget));
    }
    p.submit(7, first).unwrap();
    assert_eq!(p.submit(7, first), Err(Replayed));
    p.submit(7, order(2, 41, 3)).unwrap();
    assert_eq!(p.sample(), Some(3));
    assert_eq!(p.submit(7, order(3, 41, 0)), Err(Late));
    assert_eq!(p.submit(7, order(3, 50, 0)), Err(TooEarly));
    p.submit(7, order(3, 43, 4)).unwrap();
    assert_eq!(p.submit(7, order(4, 42, 0)), Err(Reordered));
    p.submit(7, order(4, 44, 9)).unwrap();
    p.disconnect(lease, 44).unwrap();
    p.disconnect(lease, 49).unwrap();
    assert_eq!(p.submit(7, order(5, 44, 7)), Err(Expired));
    assert_eq!(
        [p.sample(), p.sample(), p.sample()],
        [Some(3), Some(4), None]
    );
    assert!(p.lease().is_none());
    let second = p.grant(7);
    assert_eq!(p.submit(7, order(6, 45, 1)), Err(StaleLease));
    assert_eq!(p.disconnect(lease, 45), Err(StaleLease));
    let new = Order {
        lease: second,
        ..order(1, 45, 1)
    };
    p.submit(7, new).unwrap();
    p.reconfigure(18);
    assert_eq!(p.submit(7, new), Err(WrongTarget));
    assert_eq!(p.sample(), None);
    assert!(p.lease().is_none());
}
