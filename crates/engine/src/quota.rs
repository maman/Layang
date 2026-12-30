// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Per-account token bucket that keeps us under Gmail's 6,000 units a minute per user.

/// Request classes, most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// P0: opening a thread, user ops.
    Interactive,
    /// P1: incremental sync.
    Incremental,
    /// P2: body prefetch.
    Prefetch,
    /// P3: backfill; draws only while the bucket stays above half full.
    Backfill,
}

/// Refill rate: 90 units/s is 90 milli-units per millisecond, 10% under Google's limit.
const REFILL_MILLI_PER_MS: u64 = 90;
const CAPACITY_MILLI: u64 = 1_500 * 1_000;

/// Tokens are kept in milli-units so refill needs no floating point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenBucket {
    milli: u64,
    last_ms: u64,
}

impl TokenBucket {
    #[must_use]
    pub fn full(now_ms: u64) -> TokenBucket {
        TokenBucket { milli: CAPACITY_MILLI, last_ms: now_ms }
    }

    /// Reserves `units` before a request is sent, or returns how many milliseconds to wait.
    pub fn try_take(&mut self, units: u32, priority: Priority, now_ms: u64) -> Result<(), u64> {
        let elapsed = now_ms.saturating_sub(self.last_ms);
        self.milli = (self.milli + elapsed * REFILL_MILLI_PER_MS).min(CAPACITY_MILLI);
        self.last_ms = self.last_ms.max(now_ms);
        let floor = if priority == Priority::Backfill { CAPACITY_MILLI / 2 } else { 0 };
        let need = u64::from(units) * 1_000 + floor;
        if self.milli >= need {
            self.milli -= u64::from(units) * 1_000;
            Ok(())
        } else {
            Err((need - self.milli).div_ceil(REFILL_MILLI_PER_MS))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backfill_stops_at_half_while_interactive_drains_the_rest_and_refill_is_90_units_per_second() {
        let mut b = TokenBucket::full(0);
        // 37 backfill calls of 20 units take 740 of 1,500; the 38th would cross half.
        for _ in 0..37 {
            assert_eq!(b.try_take(20, Priority::Backfill, 0), Ok(()));
        }
        // 760 left, 770 needed (20 + the 750 floor): 10 units at 90/s is 112 ms.
        assert_eq!(b.try_take(20, Priority::Backfill, 0), Err(112));
        assert_eq!(b.try_take(760, Priority::Interactive, 0), Ok(()));
        assert_eq!(b.try_take(1, Priority::Interactive, 0), Err(12));
        // After one second, 90 units are back.
        assert_eq!(b.try_take(90, Priority::Interactive, 1_000), Ok(()));
        assert_eq!(b.try_take(1, Priority::Interactive, 1_000), Err(12));
    }
}
