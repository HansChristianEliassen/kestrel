# Kestrel

Native Windows 11 cleaner and gaming optimizer: Rust, egui (`eframe =0.31.1`), `windows =0.58`, `winreg`. A single portable exe; no services, no telemetry. Nothing changes until the user clicks; opening Home runs two read-only checks (junk scan, app updates through winget). The README covers features, and DESIGN.md covers the UI.

## Commands
Toolchain: `stable-x86_64-pc-windows-gnu` (no `dlltool`; `.cargo/config.toml` handles the missing `libshlwapi.a`).

- Build: `cargo build` (debug) / `cargo build --release`
- Before calling a change done, run the same gate as the release script: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
- Read-only pass over the real system (prints, changes nothing): `cargo test -- --ignored --nocapture`
- Screenshot every page (debug builds only): set `KESTREL_SHOTS=<folder>` and run `target\debug\kestrel.exe`
- Don't search `target/` (24 GB) or `dist/`.

## Layout
- `src/app/`: App state, background jobs, actions (`mod.rs` is the hub)
- `src/ui/`: `components.rs` holds every design token and widget. Screens never style things by hand.
- `src/optimizer/`: `tweaks.rs` (reversible settings), `gaming.rs`, `games.rs`, `health.rs`, `nvidia.rs` (NvAPI DRS), `measure.rs` (PresentMon), `profiles.rs`
- `src/cleaner/`, `src/startup/`, `src/uninstaller/`, `src/upgrade/` (winget, drivers, Windows Update pause), `src/gamemode/`, `src/nvdriver/`
- `src/update/`: signed self-update (ECDSA P-256, WinHTTP, CNG). `src/bin/kestrel-sign.rs` is the release signer and isn't shipped.
- `src/utils/backup.rs`: the original values of everything Kestrel changes, in `%LOCALAPPDATA%\Kestrel\backup.txt`

## Rules that must hold
- **Every change is reversible.** Save the original to the backup before the first change, and make sure Revert and Settings > Restore everything put it back. Use the existing backup helpers (atomic writes, one shared lock).
- **Never let users break Windows, games or anti-cheat.** The users only game: Xbox/Game Pass, Bluetooth, audio, camera, SSDP/UPnP, Search, Update, launchers, drivers, every anti-cheat service, Defender and CPU vulnerability protections are never offered for disabling or removal.
- **Destructive actions get a confirmation** that names exactly what changes. Deletion goes through the handle-based path in `cleaner/cleanup.rs`, which checks that the file still resolves inside the scanned folder, follows no links, and skips files in use.
- **Prefer native APIs** over spawning PowerShell, and spawn no shells with user-controlled strings. Validate ids such as winget package ids, and never elevate silently.
- **No new network access.** Kestrel goes online only when the user clicks for it (plus the winget app-update check when Home opens), and only to: github.com (the opt-in update check), Microsoft (Windows Update, `www.catalog.update.microsoft.com`, `*.download.windowsupdate.com` for Apps > Drivers), the GPU makers' official sites (nvidia.com for the Driver Optimizer), winget's sources, and the ICMP connection test. Anything else needs the user's OK first. Drivers come only from official sources signed by Microsoft's hardware program; never third-party driver packs.
- **UI:** follow DESIGN.md. That means lists not cards, one accent button per screen, Semibold never Bold, status as a dot and a word, 32 px controls, and no emoji.
- **Wording:** plain, short sentences for gamers, not jargon. Say what will happen.

## Releases
Bump `version` in Cargo.toml and add a CHANGELOG.md entry in the existing style: `## x.y.z: Title`, with bold lead-ins that explain why. Rerun `scripts\third-party-notices.ps1` after any dependency change. **Ask before releasing.** Then run `powershell -File scripts\release.ps1`, tag and push `v<version>`, and run `gh release create` with all three files from `dist\v<version>\`. The signing key lives in `%USERPROFILE%\.kestrel\` and never enters the repo.

## Environment gotcha
Claude's shells run inside the Claude MSIX package, so their `%LOCALAPPDATA%` is redirected to a sandbox copy. Kestrel launched from these shells writes its backups to the wrong place. Launch it for the user with `explorer.exe <path>\kestrel.exe`, and read the user's real data from outside the sandbox.
