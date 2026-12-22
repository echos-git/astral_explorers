//! Effective demands at 60 Hz, after lease checks and revocation.
//! These samples reproduce physical inputs. They never renew a lease
//! or authorize a command against a live driver's port.
use super::{Input, Pedal, Road, Unresolved};

type Pair = [Option<Input>; 2];

/// RDL version 1. The scene, first tick and count precede two one-byte
/// samples per boundary in lead, partner order. All numbers are little endian.
const TAG: &[u8; 4] = b"RDL\x01";
const PEDALS: [Pedal; 5] = [
    Pedal::Coast,
    Pedal::Forward,
    Pedal::Reverse,
    Pedal::Brake,
    Pedal::Crawl,
];

#[derive(Debug, Clone, PartialEq)]
pub struct InputLog {
    lane: f64,
    paired: bool,
    first: u64,
    entries: Vec<Pair>,
}

#[derive(Debug)]
pub enum InputLogError {
    Format,
    Scene,
    Tick,
    Steering,
    Capacity,
    Unresolved(Unresolved),
}

impl InputLog {
    /// Start recording at the next control boundary, including mid-run.
    pub fn new(road: &Road) -> Self {
        Self {
            lane: road.lane,
            paired: road.partner.is_some(),
            first: road.control_tick,
            entries: Vec::new(),
        }
    }

    pub fn first_tick(&self) -> u64 {
        self.first
    }

    pub fn samples(&self) -> impl ExactSizeIterator<Item = Pair> + '_ {
        self.entries.iter().copied()
    }

    fn cursor(&self, road: &Road) -> Result<usize, InputLogError> {
        if self.paired != road.partner.is_some() || self.lane != road.lane {
            return Err(InputLogError::Scene);
        }
        let offset = road
            .control_tick
            .checked_sub(self.first)
            .ok_or(InputLogError::Tick)?;
        usize::try_from(offset).map_err(|_| InputLogError::Tick)
    }

    /// Consume the two samples together. Reserve before moving the world.
    /// An unresolved final cast keeps its demand so replay stops there too.
    pub fn record(&mut self, road: &mut Road, inputs: Pair) -> Result<(), InputLogError> {
        use InputLogError::*;
        if self.cursor(road)? != self.entries.len() || road.control_tick == u64::MAX {
            return Err(Tick);
        }
        if !self.paired && inputs[1].is_some() {
            return Err(Scene);
        }
        if inputs
            .iter()
            .flatten()
            .any(|i| !(-1..=1).contains(&i.steering))
        {
            return Err(Steering);
        }
        self.entries.try_reserve(1).map_err(|_| Capacity)?;
        self.entries.push(inputs);
        road.drive_units(inputs[0], inputs[1]).map_err(Unresolved)
    }

    /// Resume at the supplied checkpoint's next control boundary. The caller
    /// must supply the same run, including its physical state up to that tick.
    pub fn replay(&self, road: &mut Road) -> Result<(), InputLogError> {
        let next = self.cursor(road)?;
        for &[lead, peer] in self.entries.get(next..).ok_or(InputLogError::Tick)? {
            road.drive_units(lead, peer)
                .map_err(InputLogError::Unresolved)?;
        }
        Ok(())
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(29 + 2 * self.entries.len());
        out.extend_from_slice(TAG);
        out.push(self.paired as u8);
        out.extend_from_slice(&self.lane.to_le_bytes());
        out.extend_from_slice(&self.first.to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u64).to_le_bytes());
        for &sample in self.entries.iter().flatten() {
            // Zero releases drive and steering. Codes 1..=15 include linked coast.
            out.push(sample.map_or(0, |i| {
                let pedal = PEDALS.iter().position(|&p| p == i.pedal).unwrap();
                3 * pedal as u8 + (2 + i.steering) as u8
            }));
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, InputLogError> {
        use InputLogError::*;
        let data = bytes.strip_prefix(TAG).ok_or(Format)?;
        let (&paired, data) = data.split_first().ok_or(Format)?;
        let (header, data) = data.split_first_chunk::<24>().ok_or(Format)?;
        let (fields, _) = header.as_chunks::<8>();
        let lane = f64::from_le_bytes(fields[0]);
        let first = u64::from_le_bytes(fields[1]);
        let count = u64::from_le_bytes(fields[2]);
        if paired > 1 || !(-13.0..=13.0).contains(&lane) || (paired == 1 && lane != 0.) {
            return Err(Scene);
        }
        let (pairs, trailing) = data.as_chunks::<2>();
        if !trailing.is_empty() || count != pairs.len() as u64 || first.checked_add(count).is_none()
        {
            return Err(Format);
        }
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(pairs.len())
            .map_err(|_| Capacity)?;
        for &[a, b] in pairs {
            if paired == 0 && b != 0 {
                return Err(Scene);
            }
            entries.push([unpack(a)?, unpack(b)?]);
        }
        Ok(Self {
            lane,
            paired: paired == 1,
            first,
            entries,
        })
    }
}

fn unpack(code: u8) -> Result<Option<Input>, InputLogError> {
    let Some(n) = code.checked_sub(1) else {
        return Ok(None);
    };
    let pedal = *PEDALS
        .get(usize::from(n / 3))
        .ok_or(InputLogError::Format)?;
    Ok(Some(Input {
        pedal,
        steering: (n % 3) as i8 - 1,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compare(a: &Road, b: &Road) {
        assert_eq!(a.control_tick, b.control_tick);
        assert_eq!(a.revisions(), b.revisions());
        assert_eq!(a.view(), b.view());
        assert_eq!(a.partner(), b.partner());
        for vehicle in std::iter::once(&a.lead).chain(a.partner.as_deref()) {
            let running = &vehicle.rover;
            for id in [a.ball, running.frame]
                .into_iter()
                .chain(running.wheels.map(|w| w.disk))
            {
                assert_eq!(a.rig.body(id).velocity(), b.rig.body(id).velocity());
                assert_eq!(a.rig.body(id).spin(), b.rig.body(id).spin());
            }
        }
    }

    #[test]
    fn t09_replay_the_remaining_effective_inputs_in_order() {
        let mut live = Road::paired();
        let go = Some(Input {
            pedal: Pedal::Forward,
            steering: 0,
        });
        let coast = Some(Input {
            pedal: Pedal::Coast,
            steering: 1,
        });
        live.drive_units(go, go).unwrap();
        let mut begin = live.clone();
        let mut log = InputLog::new(&live);
        for _ in 0..6 {
            log.record(&mut live, [go, go]).unwrap();
        }
        for _ in 6..15 {
            log.record(&mut live, [None, coast]).unwrap();
        }
        let mut middle = live.clone();
        for _ in 15..23 {
            log.record(&mut live, [coast, None]).unwrap();
        }
        let brake = Some(Input {
            pedal: Pedal::Brake,
            steering: -1,
        });
        for _ in 23..36 {
            log.record(&mut live, [brake, go]).unwrap();
        }
        let restored = InputLog::decode(&log.encode()).unwrap();
        assert_eq!(restored, log);
        assert_eq!(restored.first_tick(), 1);
        assert_eq!(restored.samples().nth(6), Some([None, coast]));
        assert!(matches!(
            restored.replay(&mut Road::paired()),
            Err(InputLogError::Tick)
        ));
        restored.replay(&mut begin).unwrap();
        restored.replay(&mut middle).unwrap();
        compare(&live, &begin);
        compare(&live, &middle);
        restored.replay(&mut middle).unwrap();
        compare(&live, &middle);
        for _ in 0..4 {
            live.drive_units(None, go).unwrap();
            middle.drive_units(None, go).unwrap();
            compare(&live, &middle);
        }
        assert!(matches!(
            restored.replay(&mut middle),
            Err(InputLogError::Tick)
        ));
        assert!(matches!(
            log.record(&mut live, [go, go]),
            Err(InputLogError::Tick)
        ));
    }

    #[test]
    fn t09_reject_invalid_records_before_moving_the_rover() {
        let mut road = Road::new(-7.);
        let mut log = InputLog::new(&road);
        let invalid = Some(Input {
            pedal: Pedal::Forward,
            steering: -2,
        });
        assert!(matches!(
            log.record(&mut road, [invalid, None]),
            Err(InputLogError::Steering)
        ));
        assert!(matches!(
            log.record(&mut road, [None, Some(Input::default())]),
            Err(InputLogError::Scene)
        ));
        assert_eq!(log.samples().len(), 0);
        assert_eq!(road.control_tick, 0);

        for pedal in PEDALS {
            for steering in -1..=1 {
                log.record(&mut road, [Some(Input { pedal, steering }), None])
                    .unwrap();
            }
        }
        let bytes = log.encode();
        assert_eq!(&bytes[..5], b"RDL\x01\x00");
        assert_eq!(
            &bytes[29..],
            (1..=15).flat_map(|n| [n, 0]).collect::<Vec<u8>>()
        );
        assert_eq!(InputLog::decode(&bytes).unwrap(), log);
        for n in 0..bytes.len() {
            assert!(InputLog::decode(&bytes[..n]).is_err());
        }
        for (i, bad) in [(3, 2), (4, 1), (4, 2), (21, 0), (29, 16), (30, 1)] {
            let mut data = bytes.clone();
            data[i] = bad;
            assert!(InputLog::decode(&data).is_err());
        }
        for i in [5, 13, 21] {
            let mut data = bytes.clone();
            data[i..i + 8].fill(255);
            assert!(InputLog::decode(&data).is_err());
        }
        let mut extra = bytes;
        extra.push(0);
        assert!(InputLog::decode(&extra).is_err());
        for mut other in [Road::new(7.), Road::paired()] {
            assert!(matches!(log.replay(&mut other), Err(InputLogError::Scene)));
            assert_eq!(other.control_tick, 0);
        }
    }
}
