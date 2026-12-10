use std::time::Duration;

/// One wait allowance shared by all graphics recording threads in the same frame.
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
