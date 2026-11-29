//! Profiling with Tracy; only the `tracy` feature sends anything.

#[cfg(feature = "tracy")]
pub fn layer<S>() -> impl tracing_subscriber::Layer<S>
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    use tracing_subscriber::{Layer as _, filter::Targets};

    tracing_tracy::TracyLayer::default()
        .with_filter(Targets::new().with_target("island", tracing::Level::TRACE))
}

#[cfg(feature = "tracy")]
pub fn gpu_wait() -> bool {
    static WAIT: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("ISLAND_TRACY_GPU_WAIT").is_some());
    *WAIT
}

#[cfg(feature = "tracy")]
pub fn skipped(kind: f32) -> bool {
    static SKIP: std::sync::LazyLock<Vec<f32>> = std::sync::LazyLock::new(|| {
        std::env::var("ISLAND_TRACY_SKIP")
            .unwrap_or_default()
            .split(',')
            .filter_map(|kind| kind.trim().parse().ok())
            .collect()
    });
    SKIP.iter().any(|skip| (skip - kind).abs() < 0.5)
}

#[cfg(feature = "tracy")]
pub fn no_blur() -> bool {
    static NO_BLUR: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("ISLAND_TRACY_NO_BLUR").is_some());
    *NO_BLUR
}

#[cfg(feature = "tracy")]
pub fn latency() -> Option<u32> {
    static LATENCY: std::sync::LazyLock<Option<u32>> = std::sync::LazyLock::new(|| {
        std::env::var("ISLAND_TRACY_LATENCY")
            .ok()
            .and_then(|latency| latency.parse().ok())
    });
    *LATENCY
}

#[cfg(feature = "tracy")]
pub fn fifo() -> bool {
    static FIFO: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("ISLAND_TRACY_FIFO").is_some());
    *FIFO
}

pub fn frame() {
    #[cfg(feature = "tracy")]
    if let Some(client) = tracing_tracy::client::Client::running() {
        client.frame_mark();
    }
}
