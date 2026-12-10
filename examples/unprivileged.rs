//! Stands in for the center's UI on a Gizlet OS that runs apps as their own
//! users, in tests/unprivileged.sh. Without root the center installs through
//! the system: `gizlet store install LINK`, or `gizlet store upgrade ID` for
//! an emulator installed from the Store. The test's stand-in `gizlet` records
//! every command in `FLOW_STUB/calls` and ends a Store install as
//! `FLOW_STUB/answer` says: `defer` (exit status 75: the player confirms on
//! the Home screen), `refuse`, or `ok`. The fixture Store serves the folder
//! `FLOW_STORE`, where this publishes releases.
//!
//! 1. Asks for RetroArch; the system defers to the Home screen.
//! 2. Asks again; the system refuses, and the center shows why.
//! 3. Asks again; the system installs it, reporting its progress.
//! 4. Updates RetroArch, installed from the Store now, with `store upgrade`.
//! 5. Updates PPSSPP, which an older center installed from a file, with
//!    `store install`, and drops the download that center left behind.
//! 6. With RetroArch on the dev channel, which the player chose in the
//!    Launcher (`FLOW_STUB/dev-retroarch`), offers and installs the dev
//!    update the system reports, which the Store's stable release does not
//!    show.

use emulation_center::catalog::EMULATORS;
use emulation_center::jobs::{Center, Shared, StoreState, Task};
use emulation_center::{cli, save_dir};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SHA256: &str = "69ce797d651ddd3ad1969605890be8ebb49a701972688db7d7e16ea06644a47a";

/// Waits for the center to finish its job, passing each state seen meanwhile to `seen`.
fn settle_watching(center: &Center, seen: &mut dyn FnMut(&Shared)) -> Shared {
    let deadline = Instant::now() + Duration::from_secs(60);
    std::thread::sleep(Duration::from_millis(50));
    loop {
        let s = center.snapshot();
        seen(&s);
        if !s.busy && !s.entries.iter().any(|e| e.working()) {
            return s;
        }
        assert!(Instant::now() < deadline, "the center did not settle: {s:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn settle(center: &Center) -> Shared {
    settle_watching(center, &mut |_| {})
}

/// The Store's answer for a release of `github.com/gizlet/<name>`.
fn publish(store: &Path, name: &str, version: &str) {
    let file = format!("io.gizlet.{name}-{version}-aarch64-unknown-linux-gnu-lite.gzl");
    let body = serde_json::json!({
        "repo": format!("github.com/gizlet/{name}"), "id": format!("io.gizlet.{name}"),
        "version": version, "tag": format!("v{version}"),
        "package": {"file": file, "target": "aarch64-unknown-linux-gnu", "tier": "lite", "entry": "bin/launch",
                    "size": 1, "sha256": SHA256, "url": "http://127.0.0.1:9/never-fetched.gzl"},
    });
    let path = store.join(format!("gizlet__{name}.json"));
    std::fs::write(path.with_extension("new"), body.to_string()).unwrap();
    std::fs::rename(path.with_extension("new"), path).unwrap();
}

fn step(n: u32, what: &str) {
    println!("unprivileged {n}: {what}");
}

fn main() {
    assert!(cli::unprivileged(), "run this without root");
    let store = PathBuf::from(std::env::var("FLOW_STORE").expect("FLOW_STORE"));
    let stub = PathBuf::from(std::env::var("FLOW_STUB").expect("FLOW_STUB"));
    let answer = |a: &str| std::fs::write(stub.join("answer"), a).unwrap();
    let store_calls = || -> Vec<String> {
        let calls = std::fs::read_to_string(stub.join("calls")).unwrap_or_default();
        calls
            .lines()
            .filter(|l| l.starts_with("store install") || l.starts_with("store upgrade"))
            .map(Into::into)
            .collect()
    };
    let (retroarch, ppsspp) = (0, 1);
    assert_eq!(EMULATORS[retroarch].id, "io.gizlet.retroarch");
    assert_eq!(EMULATORS[ppsspp].id, "io.gizlet.ppsspp");

    publish(&store, "retroarch", "1.0.0");
    publish(&store, "ppsspp", "1.0.0");
    // An older center, running as root, installed PPSSPP 0.9.0 from a file
    // and left a partial download in its save folder.
    std::fs::write(stub.join("installed"), "io.gizlet.ppsspp\t0.9.0\tPPSSPP\n").unwrap();
    let downloads = save_dir().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let leftover = downloads.join("io.gizlet.ppsspp-1.0.0-aarch64-unknown-linux-gnu-lite.gzl.part");
    std::fs::write(&leftover, b"partial").unwrap();

    let center = Center::start(downloads);
    let s = settle(&center);
    assert_eq!(s.error, None, "{s:?}");
    assert_eq!(s.entries[retroarch].offer().map(|r| r.version.as_str()), Some("1.0.0"), "{s:?}");
    assert_eq!(s.entries[ppsspp].installed.as_deref(), Some("0.9.0"));
    assert_eq!(s.entries[ppsspp].offer().map(|r| r.version.as_str()), Some("1.0.0"), "{s:?}");

    step(1, "installing RetroArch; the system defers to the Home screen");
    answer("defer");
    assert!(center.install(retroarch));
    let s = settle(&center);
    assert_eq!(s.entries[retroarch].task, Task::Deferred, "{s:?}");
    assert_eq!(s.entries[retroarch].installed, None);
    assert!(!leftover.exists(), "the old download was left");

    step(2, "installing RetroArch; the system refuses");
    answer("refuse");
    assert!(center.install(retroarch));
    let s = settle(&center);
    assert_eq!(s.entries[retroarch].task, Task::Failed("store install is not allowed in kids mode".into()), "{s:?}");
    assert_eq!(s.entries[retroarch].installed, None);

    step(3, "installing RetroArch; the system installs it");
    answer("ok");
    assert!(center.install(retroarch));
    let mut halfway = false;
    let s = settle_watching(&center, &mut |s| {
        halfway |= s.entries[0].task == Task::Downloading && (center.progress.fraction() - 0.5).abs() < 0.01;
    });
    assert!(halfway, "the download's progress was not shown");
    assert_eq!(s.entries[retroarch].task, Task::Installed("1.0.0".into()), "{s:?}");
    assert_eq!(s.entries[retroarch].installed.as_deref(), Some("1.0.0"));

    step(4, "RetroArch 1.0.1 is published; updating it with store upgrade");
    publish(&store, "retroarch", "1.0.1");
    center.refresh();
    let s = settle(&center);
    assert_eq!(s.entries[retroarch].offer().map(|r| r.version.as_str()), Some("1.0.1"), "{s:?}");
    assert!(center.install(retroarch));
    let s = settle(&center);
    assert_eq!(s.entries[retroarch].task, Task::Installed("1.0.1".into()), "{s:?}");
    assert!(s.entries[retroarch].offer().is_none());

    step(5, "updating PPSSPP, installed from a file, with store install");
    assert!(matches!(s.entries[ppsspp].store, StoreState::Ready(_)), "{s:?}");
    assert!(center.install(ppsspp));
    let s = settle(&center);
    assert_eq!(s.entries[ppsspp].task, Task::Installed("1.0.0".into()), "{s:?}");
    assert_eq!(s.entries[ppsspp].installed.as_deref(), Some("1.0.0"));

    step(6, "RetroArch follows the dev channel; updating to the system's 1.0.2-dev.1");
    std::fs::write(stub.join("dev-retroarch"), "1.0.2-dev.1\n").unwrap();
    center.refresh();
    let s = settle(&center);
    assert!(s.entries[retroarch].offer().is_none(), "{s:?}");
    assert_eq!(s.entries[retroarch].update_version(), Some("1.0.2-dev.1"), "{s:?}");
    assert_eq!(s.entries[ppsspp].update_version(), None, "{s:?}");
    assert!(center.install(retroarch));
    let s = settle(&center);
    assert_eq!(s.entries[retroarch].task, Task::Installed("1.0.2-dev.1".into()), "{s:?}");
    assert_eq!(s.entries[retroarch].update_version(), None, "{s:?}");

    assert_eq!(
        store_calls(),
        [
            "store install github.com/gizlet/retroarch",
            "store install github.com/gizlet/retroarch",
            "store install github.com/gizlet/retroarch",
            "store upgrade io.gizlet.retroarch",
            "store install github.com/gizlet/ppsspp",
            "store upgrade io.gizlet.retroarch",
        ]
    );
    let calls = std::fs::read_to_string(stub.join("calls")).unwrap();
    assert!(!calls.lines().any(|l| l.starts_with("install ")), "a file was installed:\n{calls}");
    println!(
        "unprivileged: deferred, refused, installed and updated through the system on its channel, never from a file"
    );
}
