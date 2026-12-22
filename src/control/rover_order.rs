//! Replay record for one rover setpoint. Version 1 stores the tag,
//! two little-endian u32 IDs, six little-endian u64 fields, a pedal
//! code and a signed steering byte. The effective time is a 60 Hz tick.
use super::{Lease, Order, Session};
use crate::flight::road::{Input, Pedal};

const HEADER: &[u8; 4] = b"RVR\x01";
const SIZE: usize = 4 + 2 * 4 + 6 * 8 + 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoverOrderError {
    Header,
    Length,
    Pedal,
    Steering,
}

impl Order<Input> {
    pub fn encode(self) -> Result<[u8; SIZE], RoverOrderError> {
        let lease = self.lease;
        let mut record = [0; SIZE];
        let (head, body) = record.split_at_mut(12);
        head.as_chunks_mut::<4>().0.copy_from_slice(&[
            *HEADER,
            lease.unit.to_le_bytes(),
            lease.owner.to_le_bytes(),
        ]);
        let (fields, input) = body.as_chunks_mut::<8>();
        fields.copy_from_slice(&[
            lease.session.world.to_le_bytes(),
            lease.session.timeline.to_le_bytes(),
            lease.topology.to_le_bytes(),
            lease.generation.to_le_bytes(),
            self.sequence.to_le_bytes(),
            self.effective.to_le_bytes(),
        ]);
        input[0] = match self.demand.pedal {
            Pedal::Coast => 0,
            Pedal::Forward => 1,
            Pedal::Reverse => 2,
            Pedal::Brake => 3,
            Pedal::Crawl => 4,
        };
        if !(-1..=1).contains(&self.demand.steering) {
            return Err(RoverOrderError::Steering);
        }
        input[1] = self.demand.steering as u8;
        Ok(record)
    }

    /// Decode without refreshing the original lease. The caller must still
    /// pass the authenticated sender and this order to [super::Port::submit].
    pub fn decode(record: &[u8]) -> Result<Self, RoverOrderError> {
        use RoverOrderError::{Header, Length, Steering};
        let bytes = record.strip_prefix(HEADER).ok_or(Header)?;
        let (unit, rest) = bytes.split_first_chunk().ok_or(Length)?;
        let (owner, body) = rest.split_first_chunk().ok_or(Length)?;
        let ([world, timeline, topology, generation, sequence, effective], [pedal, steering]) =
            body.as_chunks::<8>()
        else {
            return Err(Length);
        };
        let pedal = match pedal {
            0 => Pedal::Coast,
            1 => Pedal::Forward,
            2 => Pedal::Reverse,
            3 => Pedal::Brake,
            4 => Pedal::Crawl,
            _ => return Err(RoverOrderError::Pedal),
        };
        let steering = *steering as i8;
        if !(-1..=1).contains(&steering) {
            return Err(Steering);
        }
        Ok(Self {
            lease: Lease {
                session: Session {
                    world: u64::from_le_bytes(*world),
                    timeline: u64::from_le_bytes(*timeline),
                },
                unit: u32::from_le_bytes(*unit),
                topology: u64::from_le_bytes(*topology),
                generation: u64::from_le_bytes(*generation),
                owner: u32::from_le_bytes(*owner),
            },
            sequence: u64::from_le_bytes(*sequence),
            effective: u64::from_le_bytes(*effective),
            demand: Input { pedal, steering },
        })
    }
}

#[test]
fn t01_stale_order_round_trip() {
    use super::{Port, Rejection};
    let session = Session {
        world: 3,
        timeline: 4,
    };
    let mut port = Port::new(session, 1, 5, 60_000_000_000_000);
    let first = Order {
        lease: port.grant(2),
        sequence: u64::MAX - 1,
        effective: port.boundary() + 1,
        demand: Input {
            pedal: Pedal::Brake,
            steering: -1,
        },
    };
    let record = first.encode().unwrap();
    let replay = || Order::decode(&record).unwrap();
    assert_eq!(replay(), first);
    assert_eq!(port.submit(1, replay()), Err(Rejection::WrongOwner));
    port.submit(2, replay()).unwrap();
    assert_eq!(port.submit(2, replay()), Err(Rejection::Replayed));
    assert_eq!(port.sample(), None);

    // The same owner regains control while the old order is still on time.
    let current = Order {
        lease: port.grant(2),
        sequence: 1,
        demand: Input {
            pedal: Pedal::Forward,
            steering: 1,
        },
        ..first
    };
    let fresh = Order::decode(&current.encode().unwrap()).unwrap();
    port.submit(2, fresh).unwrap();
    assert_eq!(port.submit(2, replay()), Err(Rejection::StaleLease));
    let mut intact = port.clone();
    assert_eq!(intact.sample(), Some(current.demand));
    // A topology change at that same boundary also cancels the fresh order.
    port.reconfigure(6);
    port.grant(2);
    assert_eq!(port.submit(2, fresh), Err(Rejection::WrongTarget));
    assert_eq!(port.sample(), None);
}

#[test]
fn t01_rover_order_format() {
    use super::Port;
    let mut port = Port::<Input>::new(
        Session {
            world: 3,
            timeline: 4,
        },
        1,
        5,
        8,
    );
    let mut order = Order {
        lease: port.grant(2),
        sequence: 7,
        effective: 8,
        demand: Input::default(),
    };
    let mut bytes = [0; 62];
    bytes[..12].copy_from_slice(b"RVR\x01\x01\0\0\0\x02\0\0\0");
    for (i, first_byte) in [3, 4, 5, 1, 7, 8].into_iter().enumerate() {
        bytes[12 + i * 8] = first_byte;
    }
    for (code, pedal) in [
        (0, Pedal::Coast),
        (1, Pedal::Forward),
        (2, Pedal::Reverse),
        (3, Pedal::Brake),
        (4, Pedal::Crawl),
    ] {
        for steering in -1..=1 {
            order.demand = Input { pedal, steering };
            bytes[60] = code;
            bytes[61] = steering as u8;
            assert_eq!(order.encode().unwrap(), bytes);
            assert_eq!(Order::decode(&bytes), Ok(order));
        }
    }
    for prefix in 0..bytes.len() {
        assert!(Order::decode(&bytes[..prefix]).is_err());
    }
    assert_eq!(
        Order::decode(&[bytes.as_slice(), &[0]].concat()),
        Err(RoverOrderError::Length)
    );
    bytes[3] += 1;
    assert_eq!(Order::decode(&bytes), Err(RoverOrderError::Header));
    bytes[3] -= 1;
    bytes[61] = 2;
    assert_eq!(Order::decode(&bytes), Err(RoverOrderError::Steering));
    bytes[60] = 5;
    assert_eq!(Order::decode(&bytes), Err(RoverOrderError::Pedal));
    order.demand.steering = -2;
    assert_eq!(order.encode(), Err(RoverOrderError::Steering));
}
