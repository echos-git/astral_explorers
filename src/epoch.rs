//! Simulation instants. Subtract the integer parts before converting a
//! local interval to seconds. A single f64 at 10¹² s has 122 µs spacing.
use std::time::Duration;

const BILLION: i128 = 1_000_000_000;

/// Signed whole seconds and a nonnegative fractional second. The instant
/// one nanosecond before zero is (-1, 999_999_999).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Epoch {
    seconds: i64,
    nanos: u32,
}

impl Epoch {
    pub const ZERO: Self = Self {
        seconds: 0,
        nanos: 0,
    };

    pub const fn new(seconds: i64, nanos: u32) -> Option<Self> {
        if nanos < 1_000_000_000 {
            Some(Self { seconds, nanos })
        } else {
            None
        }
    }

    pub const fn parts(self) -> (i64, u32) {
        (self.seconds, self.nanos)
    }

    pub fn nanos_since(self, earlier: Self) -> i128 {
        (i128::from(self.seconds) - i128::from(earlier.seconds)) * BILLION + i128::from(self.nanos)
            - i128::from(earlier.nanos)
    }

    pub fn checked_add_nanos(self, delta: i128) -> Option<Self> {
        let total = self.nanos_since(Self::ZERO).checked_add(delta)?;
        Some(Self {
            seconds: total.div_euclid(BILLION).try_into().ok()?,
            nanos: total.rem_euclid(BILLION) as u32,
        })
    }

    /// Offset from a fixed origin to tick n at a rational 1/hz interval.
    /// Round once to the nearest nanosecond, including the fractional carry.
    pub fn tick_offset(n: u64, hz: u32) -> Option<Duration> {
        let hz = u64::from(hz);
        let whole = n.checked_div(hz)?;
        let nanos = ((n % hz) * 1_000_000_000 + hz / 2) / hz;
        Some(Duration::new(whole, nanos as u32))
    }

    pub fn at_tick(self, n: u64, hz: u32) -> Option<Self> {
        self.checked_add_nanos(Self::tick_offset(n, hz)?.as_nanos() as i128)
    }

    /// Fixed little-endian field for command logs and checkpoints.
    pub fn to_bytes(self) -> [u8; 12] {
        let mut bytes = [0; 12];
        bytes[..8].copy_from_slice(&self.seconds.to_le_bytes());
        bytes[8..].copy_from_slice(&self.nanos.to_le_bytes());
        bytes
    }

    pub fn from_bytes(bytes: [u8; 12]) -> Option<Self> {
        let seconds = i64::from_le_bytes(bytes[..8].try_into().unwrap());
        let nanos = u32::from_le_bytes(bytes[8..].try_into().unwrap());
        Self::new(seconds, nanos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t01_epoch_rollover_and_microseconds_round_trip() {
        for second in [-1_000_000_000_000, -1, 0, 999_999_999_999] {
            let a = Epoch::new(second, 999_999_750).unwrap();
            let b = a.checked_add_nanos(1000).unwrap();
            assert_eq!(b.parts(), (second + 1, 750));
            assert_eq!(b.nanos_since(a), 1000);
            assert_eq!(a.nanos_since(b), -1000);
            assert_eq!(b.checked_add_nanos(-1000), Some(a));
            assert!(b > a);
            for t in [a, b] {
                assert_eq!(Epoch::from_bytes(t.to_bytes()), Some(t));
            }
        }
        let mut invalid = Epoch::ZERO.to_bytes();
        invalid[8..].copy_from_slice(&1_000_000_000_u32.to_le_bytes());
        assert_eq!(Epoch::from_bytes(invalid), None);
        let first = Epoch::new(i64::MIN, 0).unwrap();
        let last = Epoch::new(i64::MAX, 999_999_999).unwrap();
        assert_eq!(first.checked_add_nanos(-1), None);
        assert_eq!(last.checked_add_nanos(1), None);
        assert_eq!(last.checked_add_nanos(i128::MAX), None);
        assert_eq!(first.checked_add_nanos(last.nanos_since(first)), Some(last));
    }

    #[test]
    fn t01_epoch_control_ticks_keep_the_fractional_remainder() {
        let start = Epoch::new(1_000_000_000_000, 999_999_999).unwrap();
        for hz in [60, 120, 144] {
            for n in [1, 2, 3, 60, 120, 144, 120_000_000_000_001] {
                let at = start.at_tick(n, hz).unwrap();
                let residual = at.nanos_since(start) * i128::from(hz) - i128::from(n) * BILLION;
                assert!(residual.abs() * 2 <= i128::from(hz));
            }
            assert_eq!(
                start.at_tick(hz.into(), hz),
                start.checked_add_nanos(BILLION)
            );
        }
        assert!(start.at_tick(1, 0).is_none());
        assert!(start.at_tick(u64::MAX, 1).is_none());
    }
}
