pub(crate) enum HandleResult<S, R> {
    Succeeded(S),
    Skipped(R),

    /// The handler discovered that this worker no longer owns the job.
    /// No settlement should be attempted.
    Abandoned,
}
