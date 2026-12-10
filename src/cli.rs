//! The `gizlet` command, through its documented subcommands: `target` for
//! the packages this device takes, `network site` for the Gizlet site it
//! uses, `list` for what is installed, `install` for a downloaded package,
//! and `store install|upgrade|updates` on a Gizlet OS where apps no longer
//! run as root. `GIZLET_CLI` names another program (tests).

use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

pub fn program() -> String {
    std::env::var("GIZLET_CLI").unwrap_or_else(|_| "gizlet".into())
}

fn run(command: &mut Command) -> Result<String, String> {
    let out = command.output().map_err(|e| format!("cannot run {}: {e}", command.get_program().to_string_lossy()))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let err = err.trim().strip_prefix("gizlet: ").unwrap_or(err.trim());
    Err(if err.is_empty() { format!("gizlet exited with {}", out.status) } else { err.to_string() })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub target: String,
    pub tier: String,
}

/// `gizlet target` prints the target triple and tier, separated by a space.
pub fn parse_target(out: &str) -> Option<Target> {
    let mut words = out.split_whitespace();
    let target = words.next()?.to_string();
    let tier = words.next()?.to_string();
    Some(Target { target, tier })
}

pub fn target() -> Result<Target, String> {
    let out = run(Command::new(program()).arg("target"))?;
    parse_target(&out).ok_or_else(|| format!("unexpected output from gizlet target: {out:?}"))
}

/// `gizlet network site` prints one origin, such as `https://gizlet.cc`:
/// scheme and host, no path or trailing slash.
pub fn parse_site(out: &str) -> Option<String> {
    let origin = out.trim();
    let host = origin.strip_prefix("https://").or_else(|| origin.strip_prefix("http://"))?;
    let host_byte = |b: u8| b.is_ascii_alphanumeric() || b"-.:[]".contains(&b);
    (!host.is_empty() && host.bytes().all(host_byte)).then(|| origin.to_string())
}

/// The Gizlet site this handheld uses, as chosen in Settings → Network →
/// Gizlet services: a mirror such as `https://gizlet.cc`, or
/// `https://gizlet.io`. Gizlet OS before v0.4.47 has no such command.
pub fn site() -> Result<String, String> {
    let out = run(Command::new(program()).args(["network", "site"]))?;
    parse_site(&out).ok_or_else(|| format!("unexpected output from gizlet network site: {out:?}"))
}

/// `gizlet list` prints one installed app per line: ID, version and name,
/// separated by tabs.
pub fn parse_list(out: &str) -> HashMap<String, String> {
    out.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some((fields.next()?.trim().to_string(), fields.next()?.trim().to_string()))
        })
        .filter(|(id, version)| !id.is_empty() && !version.is_empty())
        .collect()
}

pub fn installed() -> Result<HashMap<String, String>, String> {
    run(Command::new(program()).arg("list")).map(|out| parse_list(&out))
}

/// Installs or updates from a `.gzl` file. The command verifies the package
/// and refuses one for another device, or an app that is running.
pub fn install(file: &Path) -> Result<(), String> {
    let mut command = Command::new(program());
    #[cfg(unix)]
    command.process_group(0);
    run(command.arg("install").arg(file)).map(|_| ())
}

/// True when the center runs without root, as every app does on a Gizlet OS
/// that runs apps as their own users. There `gizlet` passes the center's
/// commands to the system, which installs from the Store only after the
/// player confirms, and the center cannot install a file it downloaded.
/// Older Gizlet OS runs apps as root.
pub fn unprivileged() -> bool {
    #[cfg(unix)]
    return unsafe { libc::geteuid() } != 0;
    #[cfg(not(unix))]
    return true;
}

/// The exit status of `gizlet store install|upgrade` when the system cannot
/// ask for confirmation over the running app: the request waits for the
/// player on the Launcher's Home screen.
pub const DEFERRED: i32 = 75;

/// What `gizlet store install|upgrade` reports on standard error as it works.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StoreProgress {
    /// `downloading N%`
    Downloading(u32),
    /// `installing`
    Installing,
}

/// Why a Store install through the system did not happen.
#[derive(Clone, Debug, PartialEq)]
pub enum StoreFailure {
    /// Exit status [`DEFERRED`]: the player confirms it on the Home screen.
    Deferred,
    /// Refused or failed, with the command's message.
    Refused(String),
}

fn parse_progress(line: &str) -> Option<StoreProgress> {
    let line = line.trim();
    if line == "installing" {
        return Some(StoreProgress::Installing);
    }
    let percent = line.strip_prefix("downloading ")?.strip_suffix('%')?;
    percent.parse::<u32>().ok().map(|p| StoreProgress::Downloading(p.min(100)))
}

/// The latest progress in what the command has written so far: it rewrites
/// one line with `\r`.
pub fn last_progress(output: &str) -> Option<StoreProgress> {
    output.split(['\r', '\n']).rev().find_map(parse_progress)
}

/// The command's message: what it wrote besides its progress, without the
/// `gizlet: ` prefix.
pub fn message(output: &str) -> String {
    output
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|line| !line.is_empty() && parse_progress(line).is_none())
        .map(|line| line.strip_prefix("gizlet: ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Installs or updates the gizlet at a Store link (`github.com/<owner>/<repo>`)
/// on the channel the system follows for it (stable unless the player chose
/// dev in the Launcher). See [`store_command`].
pub fn store_install(repo: &str, log: &Path, progress: &mut dyn FnMut(StoreProgress)) -> Result<(), StoreFailure> {
    store_command(&program(), &["store", "install", repo], log, progress)
}

/// Installs the update the Store offers for `id`, which was installed from
/// the Store. See [`store_command`].
pub fn store_upgrade(id: &str, log: &Path, progress: &mut dyn FnMut(StoreProgress)) -> Result<(), StoreFailure> {
    store_command(&program(), &["store", "upgrade", id], log, progress)
}

/// Runs `program ARGS` and reports its progress until it ends. Its output
/// goes to the file `log`, read as it grows and removed at the end, rather
/// than a pipe: the command runs in a process group of its own, so an install
/// the player confirmed goes on if the center is closed meanwhile, and a
/// file still takes what it writes then.
pub fn store_command(
    program: &str,
    args: &[&str],
    log: &Path,
    progress: &mut dyn FnMut(StoreProgress),
) -> Result<(), StoreFailure> {
    let fail = |e: String| StoreFailure::Refused(e);
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir).map_err(|e| fail(format!("{}: {e}", dir.display())))?;
    }
    let out = std::fs::File::create(log).map_err(|e| fail(format!("{}: {e}", log.display())))?;
    let err = out.try_clone().map_err(|e| fail(e.to_string()))?;
    let mut command = Command::new(program);
    #[cfg(unix)]
    command.process_group(0);
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| fail(format!("cannot run {program}: {e}")))?;
    let read = || std::fs::read(log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut last = None;
    let status = loop {
        let status = child.try_wait().map_err(|e| fail(e.to_string()))?;
        let now = last_progress(&read());
        if let Some(p) = now.filter(|_| now != last) {
            last = now;
            progress(p);
        }
        if let Some(status) = status {
            break status;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let output = read();
    let _ = std::fs::remove_file(log);
    if status.success() {
        return Ok(());
    }
    if status.code() == Some(DEFERRED) {
        return Err(StoreFailure::Deferred);
    }
    let message = message(&output);
    Err(fail(if message.is_empty() { format!("gizlet exited with {status}") } else { message }))
}

/// `gizlet store updates` prints one line per update for what was installed
/// from the Store, on the channel the system follows for it: ID,
/// `INSTALLED -> VERSION` and name, separated by tabs. Returns each ID's
/// VERSION.
pub fn parse_updates(out: &str) -> HashMap<String, String> {
    out.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let id = fields.next()?.trim();
            let (_, version) = fields.next()?.split_once(" -> ")?;
            let version = version.trim();
            (!id.is_empty() && !version.is_empty() && version != "-").then(|| (id.to_string(), version.to_string()))
        })
        .collect()
}

pub fn store_updates() -> Result<HashMap<String, String>, String> {
    run(Command::new(program()).args(["store", "updates"])).map(|out| parse_updates(&out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_commands_output() {
        assert_eq!(
            parse_target("aarch64-unknown-linux-gnu lite\n"),
            Some(Target { target: "aarch64-unknown-linux-gnu".into(), tier: "lite".into() })
        );
        assert_eq!(parse_target(""), None);
        let list = parse_list("io.gizlet.retroarch\t1.22.2.1\tRetroArch\nio.gizlet.browser\t0.1.2\tBrowser\n\n");
        assert_eq!(list.get("io.gizlet.retroarch").map(String::as_str), Some("1.22.2.1"));
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn reads_store_progress_and_messages() {
        assert_eq!(last_progress(""), None);
        assert_eq!(last_progress("\rdownloading 5%   \rdownloading 42%  "), Some(StoreProgress::Downloading(42)));
        assert_eq!(last_progress("\rdownloading 100%\rinstalling          \n"), Some(StoreProgress::Installing));
        assert_eq!(
            last_progress("\rdownloading 7%\ninstalled io.gizlet.ppsspp 1.0\n"),
            Some(StoreProgress::Downloading(7))
        );
        let refused = "\rdownloading 10%      \ngizlet: store install is refused in kids mode\n";
        assert_eq!(message(refused), "store install is refused in kids mode");
        assert_eq!(message("\rinstalling\n"), "");
        let updates = "io.gizlet.retroarch\t1.0.0 -> 1.0.1\tRetroArch\nio.gizlet.ppsspp\t1.1-dev.2 -> 1.0\tPPSSPP\tback to stable\n";
        let updates = parse_updates(updates);
        assert_eq!(updates.get("io.gizlet.retroarch").map(String::as_str), Some("1.0.1"));
        assert_eq!(updates.get("io.gizlet.ppsspp").map(String::as_str), Some("1.0"));
        assert_eq!(updates.len(), 2);
        assert!(parse_updates("everything from the Store is up to date\n").is_empty());
    }

    /// A stand-in for `gizlet` that records its arguments and ends as told.
    #[cfg(unix)]
    #[test]
    fn runs_store_commands_and_reads_how_they_end() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("emulation-center-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let calls = dir.join("calls");
        let stub = |name: &str, body: &str| {
            let path = dir.join(name);
            let script = format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n{body}\n", calls.display());
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path.to_string_lossy().into_owned()
        };
        let log = dir.join("downloads").join("store.log");
        let mut seen = Vec::new();

        let ok =
            stub("ok", "printf '\\rdownloading 50%%' >&2\nsleep 1\nprintf '\\rinstalling   \\n' >&2\necho installed\n");
        let args = ["store", "install", "github.com/gizlet/retroarch"];
        assert_eq!(store_command(&ok, &args, &log, &mut |p| seen.push(p)), Ok(()));
        assert_eq!(seen, [StoreProgress::Downloading(50), StoreProgress::Installing]);
        assert!(!log.exists());

        let deferred =
            stub("deferred", "echo 'gizlet: the install waits for confirmation in the Launcher' >&2\nexit 75");
        let args = ["store", "upgrade", "io.gizlet.retroarch"];
        assert_eq!(store_command(&deferred, &args, &log, &mut |_| {}), Err(StoreFailure::Deferred));

        let refused = stub(
            "refused",
            "printf '\\rdownloading 3%%\\n' >&2\necho 'gizlet: store install is refused in kids mode' >&2\nexit 1",
        );
        let args = ["store", "install", "github.com/gizlet/ppsspp"];
        let refusal = StoreFailure::Refused("store install is refused in kids mode".into());
        assert_eq!(store_command(&refused, &args, &log, &mut |_| {}), Err(refusal));

        let silent = stub("silent", "exit 3");
        assert!(
            matches!(store_command(&silent, &args, &log, &mut |_| {}), Err(StoreFailure::Refused(e)) if e.contains('3'))
        );
        let missing = dir.join("missing").to_string_lossy().into_owned();
        assert!(
            matches!(store_command(&missing, &args, &log, &mut |_| {}), Err(StoreFailure::Refused(e)) if e.contains("cannot run"))
        );

        assert_eq!(
            std::fs::read_to_string(&calls).unwrap(),
            "store install github.com/gizlet/retroarch\nstore upgrade io.gizlet.retroarch\n\
             store install github.com/gizlet/ppsspp\nstore install github.com/gizlet/ppsspp\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_the_site_origin() {
        assert_eq!(parse_site("https://gizlet.cc\n").as_deref(), Some("https://gizlet.cc"));
        assert_eq!(parse_site("https://gizlet.io").as_deref(), Some("https://gizlet.io"));
        assert_eq!(parse_site("http://127.0.0.1:8080\n").as_deref(), Some("http://127.0.0.1:8080"));
        for bad in [
            "",
            "\n",
            "gizlet.cc",
            "https://",
            "https://gizlet.cc/",
            "https://gizlet.cc/api",
            "https://gizlet.cc?x",
            "https://user@gizlet.cc",
            "ftp://gizlet.cc",
            "https://gizlet.cc\nhttps://x",
        ] {
            assert_eq!(parse_site(bad), None, "{bad:?}");
        }
    }
}
