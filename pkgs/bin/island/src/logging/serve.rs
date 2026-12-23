use std::{
    fs,
    io::{BufRead, BufReader, Read},
    net::Shutdown,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use tracing::{debug, error, warn};

use crate::supervisor::{self, Ended};

use super::{
    filter::Spec,
    hub::{FILTERS, HUB},
    wire::{Ask, Greeting, Levels, Watch, say, socket_path},
};

const MOST_REQUEST: u64 = 4096;
const REQUEST_WITHIN: Duration = Duration::from_secs(5);

struct Client(u64);

impl Drop for Client {
    fn drop(&mut self) {
        HUB.release(self.0);
    }
}

fn asked(reader: &mut BufReader<UnixStream>) -> Option<Ask> {
    reader
        .get_ref()
        .set_read_timeout(Some(REQUEST_WITHIN))
        .ok()?;
    let mut line = String::new();
    reader
        .by_ref()
        .take(MOST_REQUEST)
        .read_line(&mut line)
        .ok()?;
    reader.get_ref().set_read_timeout(None).ok()?;
    serde_json::from_str(&line).ok()
}

pub fn serve_client(mut stream: UnixStream, client: u64) {
    let Ok(mut reader) = stream.try_clone().map(BufReader::new) else {
        return;
    };
    let changed = match asked(&mut reader) {
        Some(Ask::Watch(watch)) => return serve_watch(stream, reader, client, &watch),
        Some(Ask::Levels) => Ok(()),
        Some(Ask::Set(spec)) => HUB.set(&spec),
        Some(Ask::Reset) => HUB.reset(),
        None => return,
    };
    let answer: Result<Levels, String> = changed.map(|()| HUB.levels());
    say(&mut stream, &answer);
}

fn serve_watch(
    mut stream: UnixStream,
    mut reader: BufReader<UnixStream>,
    client: u64,
    watch: &Watch,
) {
    debug!(client, raise = ?watch.raise, follow = watch.follow, "log client connected");
    let _client = Client(client);
    if watch.follow {
        HUB.raise(client, Spec::from_wire(&watch.raise));
    }
    let in_journal = FILTERS.get().is_some_and(|filters| filters.journal);
    let (recent, receiver) = HUB.subscribe(client, watch.backlog || !in_journal, watch.follow);
    let greeting = Greeting {
        backlog: recent.len(),
    };
    if !say(&mut stream, &greeting) || !recent.iter().all(|entry| say(&mut stream, &**entry)) {
        return;
    }
    let Some(receiver) = receiver else {
        return;
    };
    supervisor::spawn("island-log-reader", move || {
        let _ = reader.read(&mut [0u8; 1]);
        HUB.release(client);
    });
    for entry in receiver {
        if !say(&mut stream, &*entry) {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
    debug!(client, "log client left");
}

pub fn serve() {
    let Some(path) = socket_path() else {
        warn!("XDG_RUNTIME_DIR is not set; island logs will not work");
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    HUB.share();
    let _ = fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(error) => {
            error!(path = %path.display(), "cannot open the log socket: {error}");
            return;
        }
    };
    debug!(path = %path.display(), "serving logs");
    static CLIENTS: AtomicU64 = AtomicU64::new(0);
    let served = supervisor::supervise("logs", move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let client = CLIENTS.fetch_add(1, Ordering::Relaxed);
                    supervisor::spawn("island-log-client", move || serve_client(stream, client));
                }
                Err(error) => return Ended::Failed(error.to_string()),
            }
        }
        Ended::Failed("the log socket closed".to_owned())
    });
    if let Err(error) = served {
        error!("cannot serve logs: {error}");
    }
}

#[cfg(test)]
#[path = "serve_test.rs"]
mod tests;
