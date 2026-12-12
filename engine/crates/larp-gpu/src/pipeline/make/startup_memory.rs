//! Memory admission for bulk pipeline preparation, before workers take jobs.
use std::time::{Duration, Instant};

const GIB: u64 = 1 << 30;
const BURST_RESERVE: u64 = 3 * GIB;
// Budget more than the usual 400–600 MiB driver working set for every
// concurrent job, including jobs already in flight.
const BYTES_PER_JOB: u64 = 768 << 20;
pub(super) const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);

pub(super) fn burst_cap(ram_gib: Option<u64>) -> usize {
    match ram_gib {
        Some(25..=32) => 16,
        _ => super::memory_cap(ram_gib),
    }
}

pub(super) struct MemoryStatus {
    pub total: u64,
    pub physical: u64,
    pub commit: u64,
}

pub(super) struct StartupBudget {
    pub active: usize,
    checked_at: Option<Instant>,
    requested: Option<usize>,
    base: usize,
    burst: usize,
    throttled: bool,
}

impl StartupBudget {
    pub const fn new() -> Self {
        Self { active: 0, checked_at: None, requested: None, base: 8, burst: 0, throttled: false }
    }

    pub fn request_threads(&mut self, count: usize) {
        self.requested = Some(count.max(1));
        self.checked_at = None;
    }

    pub fn has_slot(&mut self, now: Instant, read: impl FnOnce() -> Option<MemoryStatus>) -> bool {
        if self.checked_at.is_none_or(|last| now.duration_since(last) >= SAMPLE_INTERVAL) {
            self.checked_at = Some(now);
            // A stale or missing sample never authorizes extra jobs.
            self.burst = 0;
            if let Some(memory) = read() {
                let ram_gib = Some(memory.total.div_ceil(GIB));
                self.base = super::memory_cap(ram_gib);
                let min_headroom = memory.physical.min(memory.commit);
                let threshold = if self.throttled { BURST_RESERVE } else { 2 * GIB };
                self.throttled = min_headroom < threshold;
                if self.requested.is_some_and(|count| count > self.base) {
                    let affordable = min_headroom.saturating_sub(BURST_RESERVE) / BYTES_PER_JOB;
                    self.burst = burst_cap(ram_gib).min(affordable as usize);
                }
            }
        }
        let limit = if self.throttled { 2 } else { self.base.max(self.burst) };
        self.active < self.requested.map_or(limit, |count| count.min(limit))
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
    fn startup_burst_requires_an_explicit_request_and_two_fresh_memory_pools() {
        let now = Instant::now();
        let mut budget = StartupBudget::new();
        budget.active = 8;
        assert!(!budget.has_slot(now, || Some(sample(32, 24, 24))));
        budget.request_threads(20);
        budget.active = 15;
        assert!(budget.has_slot(now, || Some(sample(32, 15, 20))));
        budget.active = 16;
        assert!(!budget.has_slot(now, || panic!("reuse the fresh memory sample")));
        budget.active = 12;
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL, || Some(sample(32, 20, 12))));
        budget.active = 11;
        assert!(budget.has_slot(now + SAMPLE_INTERVAL, || panic!("reuse the fresh memory sample")));
        budget.active = 8;
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL * 2, || Some(sample(32, 9, 20))));
        assert!(budget.has_slot(now + SAMPLE_INTERVAL * 3, || Some(sample(32, 20, 20))));
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL * 4, || None));
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL * 5, || Some(sample(24, 20, 20))));
    }

    #[test]
    fn burst_obeys_the_launcher_limit_and_recovers_after_pressure() {
        let now = Instant::now();
        let mut budget = StartupBudget::new();
        budget.request_threads(10);
        budget.active = 10;
        assert!(!budget.has_slot(now, || Some(sample(32, 20, 20))));
        budget.active = 2;
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL, || Some(sample(32, 20, 1))));
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL * 2, || Some(sample(32, 2, 20))));
        assert!(budget.has_slot(now + SAMPLE_INTERVAL * 3, || Some(sample(32, 3, 3))));
        budget.active = 9;
        assert!(budget.has_slot(now + SAMPLE_INTERVAL * 4, || Some(sample(32, 20, 20))));
        budget.request_threads(4);
        budget.active = 4;
        assert!(!budget.has_slot(now + SAMPLE_INTERVAL * 5, || Some(sample(32, 20, 20))));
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
