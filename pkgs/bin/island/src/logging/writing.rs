use std::{
    backtrace::{Backtrace, BacktraceStatus},
    env, fmt,
    fs::File,
    io,
    os::{fd::AsFd, unix::fs::MetadataExt},
    thread,
};

use tracing::{Event, Subscriber, error};
use tracing_subscriber::{
    EnvFilter, Layer, Registry,
    fmt::{FmtContext, FormatEvent, FormatFields, format::Writer},
    layer::SubscriberExt,
    registry::LookupSpan,
    reload,
    util::SubscriberInitExt,
};

use crate::cli;

use super::{
    entry::entry,
    filter::{CRATE, DEFAULT, Spec},
    hub::{FILTERS, Filters, HUB, Rolling},
    shared, show,
    wire::Home,
};

fn stderr_is_journal() -> bool {
    let Some(stream) = env::var_os("JOURNAL_STREAM") else {
        return false;
    };
    let Some((device, inode)) = stream.to_str().and_then(|stream| stream.split_once(':')) else {
        return false;
    };
    let Ok(stderr) = io::stderr()
        .as_fd()
        .try_clone_to_owned()
        .map(File::from)
        .and_then(|file| file.metadata())
    else {
        return false;
    };
    device.parse() == Ok(stderr.dev()) && inode.parse() == Ok(stderr.ino())
}

struct Compact;

impl<S, N> FormatEvent<S, N> for Compact
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        _: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let color = writer.has_ansi_escapes();
        writeln!(
            writer,
            "{}",
            show::line(&entry(event), show::CLOCK).render(color)
        )
    }
}

pub fn start_beside() {
    if !start()
        && let Some(spec) = shared::read()
    {
        HUB.follow(&spec);
    }
}

pub fn start() -> bool {
    let spec = env::var("ISLAND_LOG")
        .ok()
        .filter(|spec| !spec.trim().is_empty());
    let home = if spec.is_some() {
        Home::Environment
    } else {
        Home::Config
    };
    init(spec.as_deref().unwrap_or(DEFAULT), home);
    catch_panics();
    spec.is_some()
}

fn init(spec: &str, home: Home) {
    let parse = |spec: &str| Spec::parse(spec).and_then(|spec| spec.filter());
    let invalid = parse(spec).err();
    let used = if invalid.is_none() { spec } else { DEFAULT };
    HUB.begin(used, home);
    let initial =
        || parse(used).unwrap_or_else(|_| EnvFilter::new(format!("warn,{CRATE}={DEFAULT}")));
    let (streams, streamed) = reload::Layer::new(initial());
    let (writes, written) = reload::Layer::new(initial());
    let journal = stderr_is_journal()
        .then(|| tracing_journald::layer().ok())
        .flatten();
    let in_journal = journal.is_some();
    let writer: Box<dyn Layer<Registry> + Send + Sync> = match journal {
        Some(journal) => journal.with_filter(writes).boxed(),
        None => tracing_subscriber::fmt::layer()
            .with_writer(io::stderr)
            .with_ansi(cli::colour(true))
            .event_format(Compact)
            .with_filter(writes)
            .boxed(),
    };
    let layers = vec![Rolling.with_filter(streams).boxed(), writer];
    let registry = Registry::default().with(layers);
    #[cfg(feature = "tracy")]
    let registry = registry.with(crate::tracy::layer());
    if registry.try_init().is_ok() {
        let _ = FILTERS.set(Filters {
            streamed,
            written,
            journal: in_journal,
        });
    }
    if let Some(error) = invalid {
        error!(spec, "invalid log filter, using the default: {error}");
    }
}

fn catch_panics() {
    std::panic::set_hook(Box::new(|info| {
        let thread = thread::current();
        let thread = thread.name().unwrap_or("unnamed");
        let message = info.payload_as_str().unwrap_or("unknown cause");
        let at = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_default();
        let backtrace = Backtrace::capture();
        if backtrace.status() == BacktraceStatus::Captured {
            error!(target: "island::panic", thread, at, "panicked: {message}\n{backtrace}");
        } else {
            error!(target: "island::panic", thread, at, "panicked: {message}");
        }
    }));
}
