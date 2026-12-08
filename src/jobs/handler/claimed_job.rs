#[derive(Debug)]
pub(crate) struct ClaimedJob<J> {
    job: J,
    lease_token: uuid::Uuid,
    attempt: u8,
    jitter_seed: u64,
}

impl<J> ClaimedJob<J> {
    pub(crate) fn new(job: J, lease_token: uuid::Uuid, attempt: u8, jitter_seed: u64) -> Self {
        Self {
            job,
            lease_token,
            attempt,
            jitter_seed,
        }
    }
}

impl<J> ClaimedJob<J> {
    pub(crate) fn job(&self) -> &J {
        &self.job
    }

    pub(crate) fn lease_token(&self) -> uuid::Uuid {
        self.lease_token
    }

    pub(crate) fn attempt(&self) -> u8 {
        self.attempt
    }

    pub(crate) fn jitter_seed(&self) -> u64 {
        self.jitter_seed
    }
}
