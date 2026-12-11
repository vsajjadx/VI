//! Memory admission for bulk pipeline preparation, before workers take jobs.
use std::time::{Duration, Instant};

const GIB: u64 = 1 << 30;
pub(super) const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);

pub(super) struct MemoryStatus {
    pub total: u64,
    pub physical: u64,
    pub commit: u64,
}

pub(super) struct StartupBudget {
    pub active: usize,
    checked_at: Option<Instant>,
    limit: usize,
    throttled: bool,
}

impl StartupBudget {
    pub const fn new() -> Self {
        Self { active: 0, checked_at: None, limit: 8, throttled: false }
    }

    pub fn has_slot(&mut self, now: Instant, read: impl FnOnce() -> Option<MemoryStatus>) -> bool {
        if self.checked_at.is_none_or(|last| now.duration_since(last) >= SAMPLE_INTERVAL) {
            self.checked_at = Some(now);
            if let Some(memory) = read() {
                self.limit = match memory.total.div_ceil(GIB) {
                    0..=16 => 4,
                    17..=24 => 6,
                    25..=32 => 8,
                    33..=64 => 16,
                    _ => 24,
                };
                let min_headroom = memory.physical.min(memory.commit);
                let threshold = if self.throttled { 3 * GIB } else { 2 * GIB };
                self.throttled = min_headroom < threshold;
            }
        }
        let limit = if self.throttled { 2 } else { self.limit };
        self.active < limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(total: u64, physical: u64, commit: u64) -> MemoryStatus {
        MemoryStatus { total: total * GIB, physical: physical * GIB, commit: commit * GIB }
    }

    #[test]
    fn startup_workers_follow_system_ram() {
        let now = Instant::now();
        for (total, cap) in [(16, 4), (24, 6), (32, 8), (64, 16), (128, 24)] {
            let mut budget = StartupBudget::new();
            budget.active = cap - 1;
            assert!(budget.has_slot(now, || Some(sample(total, 4, 4))));
            budget.active = cap;
            assert!(!budget.has_slot(now, || panic!("reuse the fresh memory sample")));
        }
    }

    #[test]
    fn either_low_pool_throttles_and_both_must_recover() {
        let now = Instant::now();
        let mut budget = StartupBudget::new();
        let mut status = sample(32, 2, 6);
        status.physical -= 1;
        budget.active = 2;
        assert!(!budget.has_slot(now, || Some(status)));
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL, || Some(sample(32, 3, 2))));
        budget.active = 1;
        assert!(budget.has_slot(now + SAMPLE_INTERVAL, || panic!("reuse the low sample")));
        budget.active = 2;
        assert!(budget.has_slot(now + SAMPLE_INTERVAL * 2, || Some(sample(32, 3, 3))));
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL * 3, || Some(sample(32, 5, 1))));
    }

    #[test]
    fn unavailable_sample_keeps_a_safe_limit_and_leaves_workers_running() {
        let now = Instant::now();
        let mut budget = StartupBudget::new();
        budget.active = 8;
        assert!(!budget.has_slot(now, || None));
        budget.active = 2;
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL, || Some(sample(32, 1, 1))));
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL * 2, || None));
        budget.active = 1;
        assert!(budget.has_slot(now + SAMPLE_INTERVAL * 2, || panic!("reuse the low sample")));
    }
}
