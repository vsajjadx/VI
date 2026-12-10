use std::time::Duration;

pub(super) const GAMEPLAY_WAIT_LIMIT: Duration = Duration::from_millis(8);

/// An unfinished job receives its allowance once, including queue and compiler time.
pub(super) fn remaining_for_job(requested_us: u64, now_us: u64) -> Duration {
    GAMEPLAY_WAIT_LIMIT.saturating_sub(Duration::from_micros(now_us.saturating_sub(requested_us)))
}

/// One wait allowance shared by all recording threads in the same frame.
pub(super) struct FrameBudget {
    frame: u64,
    spent: Duration,
}

impl FrameBudget {
    pub(super) const fn new() -> Self {
        Self { frame: 0, spent: Duration::ZERO }
    }

    pub(super) fn take(&mut self, frame: u64, budget: Duration) -> Duration {
        if frame < self.frame {
            return Duration::ZERO;
        }
        if frame > self.frame {
            self.frame = frame;
            self.spent = Duration::ZERO;
        }
        let left = budget.saturating_sub(self.spent);
        self.spent += left;
        left
    }

    pub(super) fn give_back(&mut self, frame: u64, unused: Duration) {
        if frame == self.frame {
            self.spent = self.spent.saturating_sub(unused);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unfinished_job_consumes_its_allowance_once_even_before_native_creation() {
        assert_eq!(remaining_for_job(10_000, 10_000), GAMEPLAY_WAIT_LIMIT);
        assert_eq!(remaining_for_job(10_000, 13_500), Duration::from_micros(4_500));
        assert_eq!(remaining_for_job(10_000, 18_000), Duration::ZERO);
        assert_eq!(remaining_for_job(10_000, 20_000_000), Duration::ZERO);
        assert_eq!(remaining_for_job(0, 40_000), Duration::ZERO);
    }

    #[test]
    fn simultaneous_draws_share_one_wait_and_reuse_unused_time() {
        let mut budget = FrameBudget::new();
        let limit = Duration::from_millis(8);
        assert_eq!(budget.take(5, limit), limit);
        assert_eq!(budget.take(5, limit), Duration::ZERO);
        let unused = Duration::from_millis(3);
        budget.give_back(5, unused);
        assert_eq!(budget.take(5, limit), unused);
        assert_eq!(budget.take(5, limit), Duration::ZERO);
    }

    #[test]
    fn delayed_recording_thread_cannot_reopen_or_refund_another_frame() {
        let mut budget = FrameBudget::new();
        let limit = Duration::from_millis(8);
        assert_eq!(budget.take(5, limit), limit);
        assert_eq!(budget.take(6, limit), limit);
        budget.give_back(5, limit);
        assert_eq!(budget.take(5, limit), Duration::ZERO);
        assert_eq!(budget.take(6, limit), Duration::ZERO);
        assert_eq!(budget.take(7, limit), limit);
    }
}
