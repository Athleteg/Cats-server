use tracing_subscriber::{
    Layer, filter::filter_fn, fmt, layer::SubscriberExt, util::SubscriberInitExt,
};

/// Compose multiple layers into a `tracing`'s subscriber and
/// register a subscriber as global default to process span data.
///
/// # Notes
///
/// It should only be called once!
///
pub fn init_subscriber(env_filter: &str) {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(env_filter));
    let formatting_layer = fmt::layer()
        .json()
        .flatten_event(true)
        .with_target(true)
        .with_level(true)
        .with_current_span(false)
        .with_span_list(true)
        .with_ansi(false);

    // TODO: Add an OpenTelemetry tracing layer with an OTLP
    // exporter for staging/production. OpenTelemetry should collect normal
    // spans with their names, hierarchy and durations. Keep production JSON
    // logs event-oriented and do not enable `FmtSpan::CLOSE` globally.
    //
    // Once OpenTelemetry is available for local diagnostics, this layer can
    // be removed.
    // It checks on `performance_timing` field in a span to allow outputing.
    let performance_timing_layer = fmt::layer()
        .json()
        .flatten_event(true)
        .with_target(true)
        .with_level(true)
        .with_current_span(false)
        .with_span_list(false)
        .with_ansi(false)
        .with_test_writer() // hides logs for successfull integration test cases.
        .with_span_events(fmt::format::FmtSpan::CLOSE)
        .with_filter(filter_fn(|metadata| {
            metadata.is_span() && metadata.fields().field("performance_timing").is_some()
        }));

    tracing_subscriber::registry()
        .with(env_filter)
        .with(formatting_layer)
        .with(performance_timing_layer)
        .try_init()
        .expect("Failed to init the subscriber");
}

/// Creates a selectively timed `DEBUG` span for local performance diagnostics.
///
/// The generated target has the following form:
///
/// ```text
/// <call-site module>::performance::<operation name>
/// ```
///
/// For example:
///
/// ```text
/// cats::routes::admin::announcements::performance::Verifying the admin password hash
/// ```
///
/// # Development and test use only
///
/// This macro is intended for temporary investigation in development and tests.
/// It should not be used as the basis for production monitoring, ornreproducible benchmarks.
///
/// The corresponding telemetry layer emits a synthetic `CLOSE` event containing
/// `time.busy` and `time.idle`. The event's message remains `"close"`; the
/// generated target identifies the operation.
#[macro_export]
macro_rules! debug_performance_span {
    ($name:literal) => {
        tracing::debug_span!(
            target: concat!("PERFORMANCE::", module_path!(), "::", $name),
            $name,
            performance_timing = true
        )
    };
    ($name:literal, $($fields:tt)+) => {
        tracing::debug_span!(
            target: concat!("PERFORMANCE::", module_path!(), "::", $name),
            $name,
            performance_timing = true,
            $($fields)+
        )
    }
}
