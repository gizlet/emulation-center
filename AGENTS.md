# Emulation Center

Emulation Center installs and opens RetroArch and PPSSPP through the Gizlet OS CLI. See [README.md](README.md) for the 640×480 controls, TF2 layout, build dependencies and end-to-end test.

- Run `./scripts/dev.sh test` for the headless Rust tests. Use `./scripts/dev.sh build` or `./scripts/dev.sh run` for the desktop UI.
- On ARM64 Linux, `./scripts/dev.sh package` builds the handheld package, notices and source archive. `./scripts/ci.sh` also exercises installation and emulator handoff with the real Gizlet CLI, and installing without root through `gizlet store` with a stand-in CLI (`tests/unprivileged.sh`, which also runs on its own without root).
- Without root (Gizlet OS that runs apps as their own users) install and update only through `gizlet store install|upgrade` and handle exit status 75; keep the root download-and-`gizlet install` path for older Gizlet OS.
- Keep the app ID, package target and tier, and save layout compatible. Read controller and keyboard input through `gizlet-device-input`, respect `GIZLET_LANG` and keep state under `GIZLET_SAVE_DIR`.
- Keep `gizlet.toml`'s version plain. Every push to `main` publishes `<version>-dev.<run number>`. A matching `v<version>` tag on a commit in `main` publishes stable. After a stable release, raise the base version in a pull request.
- Retain third-party notices in the package and release the corresponding source alongside it.
