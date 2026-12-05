//! The `gizlet` command, through its documented subcommands: `target` for
//! the packages this device takes, `network site` for the Gizlet site it
//! uses, `list` for what is installed, `install` for a downloaded package.
//! `GIZLET_CLI` names another program (tests).

use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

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
