use std::sync::Once;
use tracing_subscriber::{
    Layer, filter::filter_fn, fmt, layer::SubscriberExt, util::SubscriberInitExt,
};

static TRACING: Once = Once::new();

pub(crate) fn init_test_subscriber(env_filter: &str) {
    TRACING.call_once(|| {
        let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(env_filter));
        let formatting_layer = tracing_subscriber::fmt::layer()
            .json()
            .flatten_event(true)
            .with_target(true)
            .with_level(true)
            .with_current_span(false)
            .with_span_list(true)
            .with_ansi(false)
            .with_test_writer(); // hides logs for successfull integration test cases.

        let performance_timing_layer = tracing_subscriber::fmt::layer()
            .json()
            .flatten_event(true)
            .with_target(true)
            .with_level(true)
            .with_current_span(false)
            .with_span_list(true)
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
    });
}
