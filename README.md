# Emulation Center

> **Deprecated, no longer maintained.** Superseded by the shared runtimes [runtime-retroarch](https://github.com/gizlet/runtime-retroarch), [runtime-ppsspp](https://github.com/gizlet/runtime-ppsspp), [runtime-flycast](https://github.com/gizlet/runtime-flycast) and [runtime-rag](https://github.com/gizlet/runtime-rag).

Install, update and open emulators on Gizlet handhelds such as the R36S. The center offers RetroArch and PPSSPP, and points them at the games already on the user's TF2 card. It is an ordinary Gizlet app (`io.gizlet.emulation-center`), and so are the emulators: [gizlet/retroarch](https://github.com/gizlet/retroarch) and [gizlet/ppsspp](https://github.com/gizlet/ppsspp). It contains no emulators, games, BIOS files or game artwork, and adds no ROM catalog: players open games they already have in the emulator's own file browser.

| Home | Choosing the games folder |
| --- | --- |
| ![Home](store/screenshots/home.png) | ![Folder picker](store/screenshots/picker.png) |

## What it does

| Row | A | X |
| --- | --- | --- |
| RetroArch, PPSSPP | Open the installed emulator, or install it | Update to the Store's newer release |
| Games | Choose a folder | Use the TF2 card again, after choosing another folder |

Y checks the Store again. B goes back in the folder picker. Press Fn on the center's home screen to return to the Launcher. Each emulator's row shows the installed version, whether the Store has a newer one, and the install's progress.

- **Installing and updating.** The center asks the Gizlet Store which release suits this device (`GET /v1/gizlets/github.com/gizlet/<emulator>/install`, with the target and tier from `gizlet target`) on the Gizlet site the handheld uses: `gizlet network site` names it, following the region and official mirror chosen in **Settings → Network → Gizlet services**, so a handheld in mainland China asks `https://gizlet.cc/api`. The Store links the package on the same site. On Gizlet OS before v0.4.47, which has no `gizlet network site`, the center asks `https://gizlet.io/api`. How it installs depends on whether it runs as root:
  - **As its own user**, on a Gizlet OS that runs every app as its own user, the center cannot install a package itself. It asks the system: `gizlet store install github.com/gizlet/<emulator>` installs an emulator, and updates one that an older center installed from a file. `gizlet store upgrade <id>` updates one installed from the Store, which `gizlet store updates` lists. Both follow the channel the system keeps for the emulator: stable, as the center's own Store request is, unless the player chose dev in the Launcher. So an installed emulator is offered the update `gizlet store updates` reports on that channel, or else a newer stable release, and the system says why when it has nothing to install. The system asks the player to confirm on screen first, then downloads, checks and installs the package; the row shows the download and install progress `gizlet` reports. When the system cannot ask over the running app, `gizlet` exits with status 75 and the row says the install waits for the player's confirmation on the Home screen, where the Launcher asks. A refusal, such as in kids mode, shows `gizlet`'s message. The command runs in a process group of its own and writes to a file in the save folder, so an install the player confirmed finishes even if the center is closed. Packages an older center left in its save folder are removed.
  - **As root**, on earlier Gizlet OS, it downloads the package with `curl` into its save folder on the card, resuming a partial download, and checks its size and SHA-256 against the Store's. Only then does `gizlet install` install it, and the download is removed. Before downloading, it checks that the card has room for the package and its unpacked copy.

  One install runs at a time; the others wait.
- **The TF2 card.** The center reads `/proc/self/mountinfo` and sysfs for a mounted filesystem on an MMC disk other than the one holding the root filesystem, preferring `/media/tf2`, where Gizlet OS mounts the card. When none is mounted, or the user wants another folder, the folder picker browses the TF2 card, `/home`, `/media` and `/mnt`. It shows where it is as a path from the place, how many files and folders each folder holds, counted in the background as the folder comes into view, and which folder is the current one; going up returns to the folder just left. The chosen folder is kept in `settings.ini` in the save folder; choosing the TF2 card itself follows the card wherever it is mounted.
- **Opening an emulator.** The center writes the emulator ID, games folder, and selected row to `open-request` in its save folder. The entry script, [`app/emulation-center.sh`](app/emulation-center.sh), runs `gizlet run <emulator> --games <folder>` in a session of its own. With Gizlet OS 0.4.38 or newer, press Fn inside the emulator to return to the center with that emulator selected. A second press returns to the Launcher. Earlier OS releases send Fn directly back to the Launcher. If the center receives a stop signal while the emulator runs, the script stops the emulator's session first.

The center only reads the user's card. The emulators keep their saves and settings in their own save folders.

## Layout

| Path | Holds |
| --- | --- |
| `src/main.rs`, `src/text.rs`, `src/input.rs` | The UI: raylib on the 640×480 panel, shared RayUI text rendering, controls through `gizlet-device-input` |
| `src/canvas.rs`, `src/icons.rs` | Drawing in the launcher's dark theme, and the vector icons for the emulators, the games folder and the picker's places |
| `src/jobs.rs` | The background worker: what is installed, what the Store offers, installing and updating |
| `src/store.rs`, `src/download.rs`, `src/cli.rs` | The Store API, verified downloads, the `gizlet` command |
| `src/games.rs`, `src/settings.rs` | Finding the TF2 card, the folder picker's places, the chosen folder |
| `src/catalog.rs`, `src/i18n.rs`, `src/version.rs` | The two emulators, English and Simplified Chinese, the Store's version order |
| `app/` | The package's entry: a static launcher (the Store requires an ELF entry) and the script it runs |
| `tests/`, `examples/flow.rs`, `examples/unprivileged.rs` | The end-to-end test, as root and as an app's own user |
| `examples/install.rs` | Installs or updates one emulator from the Store as the center does, without a display |

## Run on a computer

Requires Rust and CMake (raylib-sys builds a desktop raylib).

```sh
cargo run --release
```

Default keys (from [gizlet-device-input](https://github.com/gizlet/device-input)): arrows or WASD (D-pad), Space, Enter or K (A), Backspace or J (B), I (X), U (Y), Q and E (L1/R1, page in the folder picker); Escape, Tab and modifier keys stay with the system. `GIZLET_INPUT_CONFIG` loads a custom mapping file, and `GIZLET_SWAP_AB=1` swaps controller A and B when no mapping file is set. Without the `gizlet` command the center shows that it cannot read installed apps; `GIZLET_CLI` names another program. `GIZLET_STORE_API` chooses the Store API the center asks instead of the site `gizlet network site` names (or `https://gizlet.io/api` without it), `GIZLET_SAVE_DIR` the save folder (`./save`) and `GIZLET_LANG=zh-CN` Chinese. Installs through `gizlet store` always use the system's own site. `EMULATION_CENTER_WINDOW=640x480` sets the window, and `EMULATION_CENTER_CAPTURE=FILE.png` saves one frame once the Store has answered (`EMULATION_CENTER_SCENE=picker` or `picker:DIR`, `EMULATION_CENTER_FOCUS=N`). `EMULATION_CENTER_MOUNTINFO` and `EMULATION_CENTER_SYSFS` replace `/proc/self/mountinfo` and `/sys` for finding the TF2 card. The screenshots above were taken that way on Linux, under Xvfb, with a fixture Store and a mount table presenting `/media/tf2` as an MMC card.

## Build, test and package

Use `./scripts/dev.sh run` or `./scripts/dev.sh build` for the desktop UI, and `./scripts/dev.sh test` for headless unit tests. The Store package targets Gizlet OS only because installing and opening emulators requires its `gizlet` CLI and Linux mount information for the TF2 card.

On ARM64 Linux with Rust, a C compiler with static glibc, Python 3.11+, libclang and squashfs-tools:

```sh
./scripts/dev.sh package             # tests, builds and writes dist/io.gizlet.emulation-center-<version>-aarch64-unknown-linux-gnu-lite.gzl
cargo build --release --locked --no-default-features --example flow --example unprivileged
sudo tests/e2e.sh dist/io.gizlet.emulation-center-*.gzl target/release/examples/flow target/release/examples/unprivileged
```

`package.sh` runs the unit tests and links the UI against `libraylib.so.600` from Gizlet runtime 1, taken from the pinned Gizlet OS v0.3.1 release and checked by SHA-256. It also checks that the UI needs no newer glibc than the runtime has. `scripts/ci.sh` does all three steps on GitHub's ARM64 runner.

The end-to-end test uses the real `gizlet` command from the Gizlet OS v0.3.1 Launcher release. It installs the center's package and runs it with `gizlet run`, with [`examples/flow.rs`](examples/flow.rs) standing in for the UI and taking a player's steps through the same code. A wrapper around that command answers `gizlet network site` with the fixture Store's address, as a newer system does, so the center finds the Store from the system's site rather than `GIZLET_STORE_API`. It installs a RetroArch stand-in from that fixture Store, sees an update published and installs it, and refuses a PPSSPP stand-in whose download fails its checksum. It then chooses a folder on a FAT card image mounted as the user's card, which holds one synthetic file, and opens the emulator there. The test checks that the emulator was opened with that folder, found the file and was updated. The emulator packages in that test are small stand-ins; the real ones are tested in their repositories.

The end-to-end test then runs [`tests/unprivileged.sh`](tests/unprivileged.sh) as `nobody`, as a Gizlet OS that runs apps as their own users would. [`examples/unprivileged.rs`](examples/unprivileged.rs) takes the player's steps against a fixture Store and a stand-in `gizlet` that records each command and answers as the system does for an app. The first install request is deferred with status 75 and the second refused. The third installs RetroArch with `gizlet store install`, showing its download progress, and an update follows with `gizlet store upgrade`. A PPSSPP an older center installed from a file is updated with `gizlet store install`, and its leftover download is removed. With RetroArch on the dev channel, the center offers and installs the dev update the system reports, which the stable release does not show. The test checks that the center never installs a file. Run without root, `tests/unprivileged.sh` runs as the current user, on Linux or macOS: `cargo build --no-default-features --example unprivileged && tests/unprivileged.sh target/debug/examples/unprivileged`.

The center uses [RayUI v0.5.0](https://github.com/gizlet/rayui/tree/v0.5.0) to measure and draw text and [gizlet-device-input v2.0.0](https://github.com/gizlet/device-input/tree/v2.0.0) for keyboard, gamepad and Gizlet OS evdev controls. The Runtime runner sets `GIZLET_FONT_DIR` to its copy of Gizlet Sans Regular and Bold. Older Runtimes without the font pair use RayUI's embedded faces. To exercise both paths on a desktop, run at `640x480` once with `GIZLET_FONT_DIR` pointing to a released Runtime's `share/fonts` and once with it unset.

Run `cargo test --locked --bin emulation-center -- --ignored` in each environment to check dynamic glyph loading and truncation with a desktop raylib display (for example, under `xvfb-run` on Linux).

The handheld display, controls and real TF2 slot need an R36S to verify.

## Release

Every push to `main` publishes a GitHub pre-release and a Gizlet Store dev release at `v<version>-dev.<run number>`. To publish stable, tag a commit in `main` with `v<version>` matching the plain version in [`gizlet.toml`](gizlet.toml). Then raise the base version in a pull request. Gated pull-request builds run the ARM64 tests and produce packages. On both release channels CI attaches the NOTICE and source archive to the published tag.

## Licenses

Emulation Center, RayUI and `gizlet-device-input` are under the MIT License. RayUI embeds Inter and Space Grotesk (SIL Open Font License 1.1) and Droid Sans Fallback (Apache License 2.0). The package's `licenses/` includes their licenses. The icon and cover in `store/` were made for this app.
