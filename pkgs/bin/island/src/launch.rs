use std::{
    env,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::paths;
use tracing::{error, info, warn};
use zbus::{Connection, Variant, block_on};

pub struct Launch {
    /// The desktop file name without `.desktop`; names the unit.
    pub id: String,
    pub name: String,
    pub argv: Vec<String>,
    pub directory: Option<PathBuf>,
}

/// Variables that belong to island's own service, not to the apps and programs it starts.
pub const PRIVATE_ENV: [&str; 8] = [
    "INVOCATION_ID",
    "JOURNAL_STREAM",
    "NOTIFY_SOCKET",
    "MANAGERPID",
    "SYSTEMD_EXEC_PID",
    "LISTEN_PID",
    "LISTEN_FDS",
    "LISTEN_FDNAMES",
];

/// As its own transient user service, so it outlives island and logs under its own name; a
/// detached process when the user manager cannot be reached.
pub fn spawn(launch: Launch) {
    thread::spawn(move || {
        let Some(program) = resolve(&launch.argv[0]) else {
            error!(
                app = launch.name,
                program = launch.argv[0],
                "cannot launch: program not found in PATH"
            );
            return;
        };
        match transient_unit(&launch, &program) {
            Ok(unit) => info!(app = launch.name, unit, "launched"),
            Err(error) => {
                warn!(
                    app = launch.name,
                    "systemd launch failed, starting it directly: {error}"
                );
                detached(&launch, &program);
            }
        }
    });
}

/// Opens `address` in whatever the desktop opens it with. Only web links: addresses come from
/// calendars, notifications and other people's data, and another scheme could open a local file
/// or start any handler.
pub fn open(address: &str, name: &str) {
    if !web_link(address) {
        warn!(app = name, "not opening a link that is not http or https");
        return;
    }
    spawn(Launch {
        id: "xdg-open".to_owned(),
        name: name.to_owned(),
        argv: vec!["xdg-open".to_owned(), address.to_owned()],
        directory: None,
    });
}

fn web_link(address: &str) -> bool {
    let Some((scheme, rest)) = address.split_once("://") else {
        return false;
    };
    (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        && !rest.is_empty()
        && !address.chars().any(char::is_control)
}

pub fn resolve(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_path_buf());
    }
    env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

/// The XDG naming systemd and desktops use for launched apps.
fn unit_name(id: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let escaped: String = id
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b':' | b'_' | b'.' => {
                (byte as char).to_string()
            }
            _ => format!("\\x{byte:02x}"),
        })
        .collect();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos() as u64);
    let random =
        nanos ^ (u64::from(std::process::id()) << 32) ^ COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("app-{escaped}@{random:016x}.service")
}

fn transient_unit(launch: &Launch, program: &Path) -> zbus::Result<String> {
    let environment: Vec<String> = env::vars()
        .filter(|(key, _)| !PRIVATE_ENV.contains(&key.as_str()))
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    let exec_start = vec![(
        program.to_string_lossy().into_owned(),
        launch.argv.clone(),
        vec!["no-env-expand"],
    )];
    let directory = launch.directory.as_ref().map_or_else(
        || "~".to_owned(),
        |directory| directory.to_string_lossy().into_owned(),
    );
    let properties: Vec<(&str, Variant)> = vec![
        ("Description", Variant::from(launch.name.as_str())),
        ("Slice", Variant::from("app.slice")),
        ("Type", Variant::from("exec")),
        ("ExitType", Variant::from("cgroup")),
        ("OOMPolicy", Variant::from("continue")),
        ("CollectMode", Variant::from("inactive-or-failed")),
        ("WorkingDirectory", Variant::from(directory)),
        ("Environment", Variant::from(environment)),
        ("ExecStartEx", Variant::from(exec_start)),
    ];
    let auxiliary: Vec<(&str, Vec<(&str, Variant)>)> = Vec::new();
    let unit = unit_name(&launch.id);
    block_on(async {
        Connection::session()
            .await?
            .call_method(
                Some("org.freedesktop.systemd1"),
                "/org/freedesktop/systemd1",
                Some("org.freedesktop.systemd1.Manager"),
                "StartTransientUnit",
                &(unit.as_str(), "fail", properties, auxiliary),
            )
            .await
    })?;
    Ok(unit)
}

fn detached_command(launch: &Launch, program: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .args(&launch.argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("NOTIFY_SOCKET");
    if let Some(directory) = &launch.directory {
        command.current_dir(directory);
    } else {
        command.current_dir(paths::home().as_deref().unwrap_or(Path::new("/")));
    }
    // A process group alone would keep the controlling terminal. Between fork and
    // exec, only run the setsid syscall and convert its errno without allocating.
    #[expect(unsafe_code)]
    unsafe {
        command.pre_exec(|| rustix::process::setsid().map(|_| ()).map_err(Into::into));
    }
    command
}

fn detached(launch: &Launch, program: &Path) {
    match detached_command(launch, program).spawn() {
        Ok(mut child) => {
            info!(app = launch.name, pid = child.id(), "launched directly");
            let _ = child.wait();
        }
        Err(error) => error!(app = launch.name, "launch failed: {error}"),
    }
}

/// Per the Desktop Entry spec. Field codes are dropped, since island never passes files or URLs;
/// `%c` becomes the app name.
pub fn parse_exec(exec: &str, name: &str) -> Option<Vec<String>> {
    let mut argv = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(char) = chars.next() {
        match char {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            '%' => match chars.next() {
                Some('%') => current.push('%'),
                Some('c') => {
                    current.push_str(name);
                    started = true;
                }
                _ => {}
            },
            char if char.is_whitespace() && !quoted => {
                if started || !current.is_empty() {
                    argv.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            char => {
                current.push(char);
                started = true;
            }
        }
    }
    if started || !current.is_empty() {
        argv.push(current);
    }
    let argv: Vec<String> = argv.into_iter().filter(|arg| !arg.is_empty()).collect();
    (!argv.is_empty() && !quoted).then_some(argv)
}

#[cfg(test)]
#[path = "launch_test.rs"]
mod tests;
