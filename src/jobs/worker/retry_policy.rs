use std::time::Duration;

const MINIMUM_JITTER_PERCENT: u64 = 80;
const JITTER_PERCENT_RANGE: u64 = 41;

pub(crate) struct RetryPolicy {
    initial_delay: Duration,
    maximum_delay: Duration,
}

impl RetryPolicy {
    pub(crate) fn new(initial_delay: Duration, maximum_delay: Duration) -> Self {
        Self {
            initial_delay,
            maximum_delay,
        }
    }
}

impl RetryPolicy {
    pub(super) fn initial_delay(&self) -> Duration {
        self.initial_delay
    }

    pub(super) fn maximum_delay(&self) -> Duration {
        self.maximum_delay
    }
}

impl RetryPolicy {
    pub(super) fn delay(&self, attempt: u8, jitter_seed: u64) -> Duration {
        let exponent = u32::from(attempt.saturating_sub(1));

        let multiplier = 2_u32.checked_pow(exponent).unwrap_or(u32::MAX);

        // 1. If exponential overflows or greater than - catch the maximum delay instead
        let exponential = self
            .initial_delay
            .checked_mul(multiplier)
            .unwrap_or(self.maximum_delay)
            .min(self.maximum_delay);

        let jitter_bucket = jitter_seed.wrapping_add(u64::from(attempt)) % JITTER_PERCENT_RANGE;

        let jitter_percent = (MINIMUM_JITTER_PERCENT + jitter_bucket) as f64;

        // 2. Apply jitter
        exponential
            .mul_f64(jitter_percent / 100.0)
            .min(self.maximum_delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> RetryPolicy {
        RetryPolicy::new(Duration::from_secs(10), Duration::from_secs(600))
    }

    #[test]
    fn first_attempt_is_within_80_to_120_percent() {
        for seed in 0..200 {
            let d = policy().delay(1, seed);
            assert!(
                (Duration::from_secs(8)..=Duration::from_secs(12)).contains(&d),
                "{d:?}"
            );
        }
    }

    #[test]
    fn never_exceeds_maximum_and_never_panics() {
        for attempt in [0, 1, 8, 32, 33, u8::MAX] {
            for seed in [0, 1, u64::MAX] {
                assert!(policy().delay(attempt, seed) <= Duration::from_secs(600));
            }
        }
    }
}
