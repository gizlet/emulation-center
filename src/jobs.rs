//! The center's background work, one job at a time on a worker thread so
//! the UI keeps drawing: reading what is installed and what the Store
//! offers, and installing or updating an emulator.
//!
//! Running as root (Gizlet OS that runs apps as root), the center downloads
//! and checks the package itself, then `gizlet install` installs the file.
//! Running as its own user, it asks the system with `gizlet store install`
//! or `gizlet store upgrade`, which installs once the player confirms.

use crate::catalog::EMULATORS;
use crate::cli::{self, StoreFailure, StoreProgress, Target};
use crate::download::{self, Progress, Stage};
use crate::store::{self, Lookup, Release};
use crate::version::is_newer;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum StoreState {
    #[default]
    Unknown,
    Checking,
    Ready(Release),
    NotReady,
    Missing,
    Offline(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Task {
    #[default]
    Idle,
    Waiting,
    /// Asked the system to install, which first asks the player on screen.
    Requesting,
    Downloading,
    Verifying,
    Installing,
    Failed(String),
    Installed(String),
    /// The system will ask the player on the Home screen (`gizlet` exited
    /// with [`cli::DEFERRED`]).
    Deferred,
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub installed: Option<String>,
    pub store: StoreState,
    pub task: Task,
    /// Without root: the version `gizlet store updates` offers for it, on the
    /// channel the system follows for it (dev, if the player chose it in the
    /// Launcher), which the center's own stable lookup does not see.
    pub system_update: Option<String>,
}

impl Entry {
    /// The Store's stable release to install: any release when none is
    /// installed, else a newer one.
    pub fn offer(&self) -> Option<&Release> {
        match (&self.store, &self.installed) {
            (StoreState::Ready(r), Some(v)) if !is_newer(&r.version, v) => None,
            (StoreState::Ready(r), _) => Some(r),
            _ => None,
        }
    }

    /// The version an update of the installed emulator brings: the one the
    /// system offers on its channel, else a newer stable release.
    pub fn update_version(&self) -> Option<&str> {
        let installed = self.installed.as_deref()?;
        let system = self.system_update.as_deref().filter(|v| *v != installed);
        system.or_else(|| self.offer().map(|r| r.version.as_str()))
    }

    pub fn working(&self) -> bool {
        matches!(self.task, Task::Waiting | Task::Requesting | Task::Downloading | Task::Verifying | Task::Installing)
    }
}

#[derive(Clone, Debug)]
pub struct Shared {
    pub entries: Vec<Entry>,
    pub target: Option<Target>,
    /// Why the installed apps could not be read.
    pub error: Option<String>,
    pub busy: bool,
}

enum Command {
    Refresh,
    Install(usize),
}

pub struct Center {
    shared: Arc<Mutex<Shared>>,
    pub progress: Arc<Progress>,
    quitting: Arc<AtomicBool>,
    tx: Sender<Command>,
}

impl Center {
    /// Starts the worker, which reads the installed versions and the Store
    /// at once. Packages are downloaded into `downloads`.
    pub fn start(downloads: PathBuf) -> Center {
        let shared = Arc::new(Mutex::new(Shared {
            entries: EMULATORS.iter().map(|_| Entry::default()).collect(),
            target: None,
            error: None,
            busy: true,
        }));
        let progress = Arc::new(Progress::default());
        let quitting = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let worker =
            Worker { shared: shared.clone(), progress: progress.clone(), quitting: quitting.clone(), downloads };
        std::thread::spawn(move || {
            for command in rx {
                worker.shared.lock().unwrap().busy = true;
                match command {
                    Command::Refresh => worker.refresh(),
                    Command::Install(i) => worker.install(i),
                }
                worker.shared.lock().unwrap().busy = false;
            }
        });
        let center = Center { shared, progress, quitting, tx };
        center.refresh();
        center
    }

    pub fn refresh(&self) {
        let _ = self.tx.send(Command::Refresh);
    }

    /// Queues installing or updating emulator `index`; false if it is
    /// already being worked on.
    pub fn install(&self, index: usize) -> bool {
        let mut shared = self.shared.lock().unwrap();
        let Some(entry) = shared.entries.get_mut(index) else { return false };
        if entry.working() {
            return false;
        }
        entry.task = Task::Waiting;
        let _ = self.tx.send(Command::Install(index));
        true
    }

    pub fn snapshot(&self) -> Shared {
        self.shared.lock().unwrap().clone()
    }

    /// Before the center exits: no new install starts, a download stops
    /// (it resumes next time), and an install already running finishes.
    pub fn shutdown(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        download::stop_active();
        let deadline = Instant::now() + Duration::from_secs(300);
        while Instant::now() < deadline && self.snapshot().entries.iter().any(|e| e.task == Task::Installing) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

struct Worker {
    shared: Arc<Mutex<Shared>>,
    progress: Arc<Progress>,
    quitting: Arc<AtomicBool>,
    downloads: PathBuf,
}

impl Worker {
    fn set_task(&self, i: usize, task: Task) {
        self.shared.lock().unwrap().entries[i].task = task;
    }

    fn target(&self) -> Result<Target, String> {
        if let Some(t) = self.shared.lock().unwrap().target.clone() {
            return Ok(t);
        }
        let t = cli::target()?;
        self.shared.lock().unwrap().target = Some(t.clone());
        Ok(t)
    }

    fn read_installed(&self) {
        let installed = cli::installed();
        let mut shared = self.shared.lock().unwrap();
        match installed {
            Ok(list) => {
                shared.error = None;
                for (entry, emulator) in shared.entries.iter_mut().zip(EMULATORS.iter()) {
                    entry.installed = list.get(emulator.id).cloned();
                }
            }
            Err(e) => shared.error = Some(e),
        }
    }

    /// Asks the Store at `api` (`store::api()`, resolved once per job so a
    /// change of site in Settings applies the next time the center checks).
    fn lookup(&self, api: &str, i: usize) -> StoreState {
        let target = match self.target() {
            Ok(t) => t,
            Err(e) => return StoreState::Offline(e),
        };
        match store::lookup(api, EMULATORS[i].repo, &target) {
            Lookup::Ready(r) => StoreState::Ready(r),
            Lookup::NotReady => StoreState::NotReady,
            Lookup::Missing => StoreState::Missing,
            Lookup::Error(e) => StoreState::Offline(e),
        }
    }

    fn refresh(&self) {
        {
            let mut shared = self.shared.lock().unwrap();
            for entry in shared.entries.iter_mut() {
                entry.store = StoreState::Checking;
            }
        }
        self.read_installed();
        let api = store::api();
        for i in 0..EMULATORS.len() {
            let state = self.lookup(&api, i);
            self.shared.lock().unwrap().entries[i].store = state;
        }
        if cli::unprivileged() {
            self.read_system_updates();
        }
    }

    /// Without root: the updates the system offers for what it installed
    /// from the Store, each on the channel it follows. None when it cannot
    /// say, which leaves the Store's stable releases.
    fn read_system_updates(&self) {
        let updates = cli::store_updates().unwrap_or_default();
        let mut shared = self.shared.lock().unwrap();
        for (entry, emulator) in shared.entries.iter_mut().zip(EMULATORS.iter()) {
            entry.system_update = updates.get(emulator.id).cloned();
        }
    }

    fn install(&self, i: usize) {
        let state = self.lookup(&store::api(), i);
        self.shared.lock().unwrap().entries[i].store = state.clone();
        if cli::unprivileged() {
            // The system finds the release on its own channel for it, and
            // says why when there is none.
            return self.install_through_system(i);
        }
        let StoreState::Ready(release) = state else {
            let why = match state {
                StoreState::Offline(e) => e,
                StoreState::NotReady => "the Store is still checking this release".into(),
                _ => "no release for this device yet".into(),
            };
            return self.set_task(i, Task::Failed(why));
        };
        // Older downloads are no longer needed; a partial one of this release
        // is resumed, so the bytes it holds count as already found.
        download::remove_others(&release, &self.downloads);
        if let Some(free) = download::free_space(self.downloads.parent().unwrap_or(&self.downloads)) {
            let needed = download::space_needed(&release) - download::partial_bytes(&release, &self.downloads);
            if free < needed {
                return self
                    .set_task(i, Task::Failed(format!("needs {} MB free on the card", needed.div_ceil(1 << 20))));
            }
        }
        self.progress.done.store(0, std::sync::atomic::Ordering::Relaxed);
        let stage = |s: Stage| {
            self.set_task(
                i,
                match s {
                    Stage::Downloading => Task::Downloading,
                    Stage::Verifying => Task::Verifying,
                },
            )
        };
        let file = match download::fetch(&release, &self.downloads, &self.progress, &stage) {
            Ok(file) => file,
            Err(e) => return self.set_task(i, Task::Failed(e)),
        };
        {
            // Checked under the lock the UI reads, so a quit either sees
            // Installing and waits for it, or stops it from starting.
            let mut shared = self.shared.lock().unwrap();
            if self.quitting.load(Ordering::SeqCst) {
                shared.entries[i].task = Task::Failed("stopped".into());
                return;
            }
            shared.entries[i].task = Task::Installing;
        }
        let result = cli::install(&file);
        let _ = std::fs::remove_file(&file);
        self.read_installed();
        match result {
            Ok(()) => self.set_task(i, Task::Installed(release.version)),
            Err(e) => self.set_task(i, Task::Failed(e)),
        }
    }

    /// Installs or updates emulator `i` through the system, without root.
    /// An emulator installed from the Store is updated with `gizlet store
    /// upgrade ID`. Anything else, including a copy an older center installed
    /// from a file, gets `gizlet store install LINK`, which replaces it and
    /// lets the Store update it from then on. The system asks the player
    /// first, so this can wait as long as the player takes.
    fn install_through_system(&self, i: usize) {
        let emulator = &EMULATORS[i];
        // Packages an older center downloaded while it ran as root.
        download::remove_packages(&self.downloads);
        let installed = {
            let mut shared = self.shared.lock().unwrap();
            if self.quitting.load(Ordering::SeqCst) {
                shared.entries[i].task = Task::Failed("stopped".into());
                return;
            }
            shared.entries[i].task = Task::Requesting;
            shared.entries[i].installed.is_some()
        };
        let upgrade = installed && cli::store_updates().is_ok_and(|updates| updates.contains_key(emulator.id));
        self.progress.done.store(0, Ordering::Relaxed);
        self.progress.total.store(100, Ordering::Relaxed);
        let mut progress = |p: StoreProgress| match p {
            StoreProgress::Downloading(percent) => {
                self.progress.done.store(percent.into(), Ordering::Relaxed);
                self.set_task(i, Task::Downloading);
            }
            StoreProgress::Installing => self.set_task(i, Task::Installing),
        };
        let log = self.downloads.join("store.log");
        let result = if upgrade {
            cli::store_upgrade(emulator.id, &log, &mut progress)
        } else {
            cli::store_install(emulator.repo, &log, &mut progress)
        };
        self.read_installed();
        let mut shared = self.shared.lock().unwrap();
        let entry = &mut shared.entries[i];
        entry.task = match result {
            Ok(()) => {
                // The channel the system follows for it decides the version.
                entry.system_update = None;
                Task::Installed(entry.installed.clone().unwrap_or_default())
            }
            Err(StoreFailure::Deferred) => Task::Deferred,
            Err(StoreFailure::Refused(e)) => Task::Failed(e),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> StoreState {
        StoreState::Ready(Release {
            version: version.into(),
            file: format!("io.gizlet.retroarch-{version}-aarch64-unknown-linux-gnu-lite.gzl"),
            size: 1,
            sha256: "0".repeat(64),
            url: "https://gizlet.io/x.gzl".into(),
        })
    }

    #[test]
    fn offers_the_update_on_the_channel_the_system_follows() {
        // On the dev channel: the stable release is older, the system offers the next dev release.
        let dev = Entry {
            installed: Some("1.1.0-dev.1".into()),
            store: release("1.0.0"),
            system_update: Some("1.1.0-dev.2".into()),
            ..Entry::default()
        };
        assert!(dev.offer().is_none());
        assert_eq!(dev.update_version(), Some("1.1.0-dev.2"));
        // Installed from a file, which the system does not update: a newer stable release.
        let file = Entry { installed: Some("0.9.0".into()), store: release("1.0.0"), ..Entry::default() };
        assert_eq!(file.update_version(), Some("1.0.0"));
        // Up to date, also with an update the system offered before it was installed.
        let current = Entry { system_update: Some("1.0.0".into()), ..file.clone() };
        let current = Entry { installed: Some("1.0.0".into()), ..current };
        assert_eq!(current.update_version(), None);
        // Nothing installed: an install, not an update.
        let absent = Entry { installed: None, ..dev };
        assert_eq!(absent.update_version(), None);
        assert_eq!(absent.offer().map(|r| r.version.as_str()), Some("1.0.0"));
    }
}
