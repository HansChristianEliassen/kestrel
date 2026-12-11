# Kestrel roadmap: what to add and improve next (research, November 2026)

Done so far:
- 0.14 "Health and space": drive health, Windows.old and update cleanup, pause Windows Update, About this PC.
- 0.15 "Control": privacy settings, Get apps, skipping app updates.
- 0.16 "Proof": Measure a game, Play, Disk usage.
- 0.17 "Set up this PC for gaming": one-click setup, startup apps, Game Mode for your games, memory integrity opt-in.
- 0.18 "Find the bottleneck": bottleneck in Measure, setup-mistake checks, NVIDIA shader cache.
- 0.19 "Game settings": presets for Unreal Engine games and RDR2 (verified values only), guides for Overwatch and Call of Duty.
- 0.20 "Simpler layout": five sections (Home, Games, Windows, Clean up, Apps) plus Settings; one page per game; Services.
- 0.21 "Know more": guides for Valorant, Apex Legends and Minecraft, hard drive warning, update counts on Home, Copy diagnostics, opt-in Start with Windows, memory in use on Startup apps.
- 0.22 "Clean test": a temporary, reviewed clean boot to rule out other software, measured with Measure.
- 0.23 "Profiles and System analysis": Balanced / Competitive / Extreme profiles across settings, services and tasks; System analysis with a baseline; detection of other optimizers; service grouping; more diagnostic services.
- 0.24 "Resizable BAR and MPO": a Resizable BAR check for supported cards and NVIDIA's MPO fix as an opt-in setting.
- 0.25 "New layout": a flat HD OPTI-style sidebar with GPU, Network, Controller & input and Tools pages, a sidebar Game Mode switch, a status bar, and a network test (ping, jitter, loss to the router and the internet).
- 0.26 "NVIDIA per-game settings": Prefer maximum performance and Low latency mode per game, in the game's NVIDIA driver profile.
- 0.27 "Driver Optimizer": NVIDIA driver without the App, its services, overlay, recorder and telemetry, from NVIDIA's lookup or a file, read from NVIDIA's own manifests, installed silently and verified.
- 0.31 "For older graphics cards": graphics memory and heat warnings in Measure, DLSS Preset K on RTX 20/30 (0.31.1 removed the background frame cap, which drivers reject).
- 0.30 "Max FPS switches": forced Resizable BAR, Smooth Motion, DLSS Performance, maximum frame generation, texture filtering High performance and VSync off, each opt-in and shown only where supported; highest refresh rate in the gaming profile.
- 0.29 "G-SYNC setup": the NVIDIA gaming profile adds VSync plus a Reflex-style frame cap when G-SYNC is on for the main display.
- 0.28.1 "Safer driver installs": a visible install window, Kestrel closing itself first, and recovery from interrupted installs.
- 0.28 "One NVIDIA gaming profile": one global driver profile instead of per-game settings, the driver's own telemetry blocked in the hosts file with a live check, and rollback to the previous stripped driver.

- 0.32 "End task and classic right-click menu", 0.33 "Desktop shortcut".
- 0.45 "Warnings that fit you": Clean up reminder size (250 MB to 5 GB, or off), Secure Boot and TPM warning on the game's page.
- 0.44 "Ready to play": known games list (right exe, Xbox app and standalone installs, automatic Game Mode for listed games), Secure Boot and TPM 2.0 check, on-battery notice.
- 0.40 "Drivers": Apps > Drivers, an SDIO-style device list with official drivers only (Windows Update incl. optional, Microsoft Update Catalog), Microsoft-signed, restore point, Revert per device through Windows' Roll Back Driver. Chipset and motherboard rows: the board and chipset from SMBIOS, AMD Chipset Software checked (AMD signature) and run from the file the user downloads (AMD forbids automated downloads), with every driver it changes recorded for Revert (a snapshot before, reconciled after it closes and after the next restart); Intel through the Catalog plus a link to Intel DSA; the board maker's support page.
- 0.38 "Crash log, Remove Kestrel and search": crash.txt from a panic hook (in Copy diagnostics, and copied for Report a problem), Remove Kestrel (refuses while any original is still saved, or a game-settings preset is on), a settings search in the top bar, and switches that need administrator rights shown locked with a Restart as administrator note.
- 0.37 "Your setup in a file": Export my setup and Import a setup (Settings), with a review list of only what differs on the new PC; sounds when Measure starts and stops recording. Not in the file: per-game switches and game-settings presets (tied to each game's install path).
- 0.36 "Which driver caused the hitch": a DPC/interrupt trace (system-logger ETW session) during Measure, matched to the 10 worst frames on the QPC clock, with advice per kind of driver. Learned: a system-logger session gets no kernel image rundown, so drivers are named through `EnumDeviceDrivers` (debug privilege on 24H2+). Limits: KMDF drivers' DPCs show as Wdf01000.sys (as in LatencyMon), and it hasn't yet been run during a real game.
- 0.35 "Input test": mouse polling rate (Raw Input) and controller report rate (XInput), each with how steady it is. Not yet: PlayStation and Switch controllers without Steam Input (they aren't XInput devices).
- 0.34 "Know your screen and shaders": HDR and colour, shader cache after driver changes (also in Measure and Driver Optimizer), Xbox mode. Not yet: limited RGB range (Windows doesn't report it; NVIDIA's NvAPI colour control could), and whether a game already has a shader cache (NVIDIA's cache files aren't named per game).

## Requested (7 December 2026)
- **Known games list (shipped in 0.44; process matching: yes, 11 December 2026):** a built-in list of common games and their .exe files (name, exe, launcher), so Kestrel picks the right exe instead of guessing from the install folder (`games.rs` `find_exes`), and also finds games outside the launchers it reads today, such as Game Pass and standalone installs. Read-only, no network: the list ships in the exe. Ask first whether to match running processes too (for automatic Game Mode without adding games by hand).

## Next releases (research, 29 November 2026)
What's still missing after 0.33, from the November 2026 tools and what changed in Windows and the GPU drivers this year. Same rules as always: opt-in, reversible, Windows' or the driver's own APIs, nothing that can break games or anti-cheat.

| # | Feature | What it does | Why | Effort |
|---|---|---|---|---|
| 1 | **AMD through ADLX** | Anti-Lag (and Anti-Lag levels), Radeon Chill off, Boost and AMD's shader cache, as one reversible AMD gaming profile like NVIDIA's | AMD is about 19% of the Steam survey and gets almost nothing from the GPU page. ADLX is AMD's supported API and ships with the driver; it documents that Anti-Lag turns Chill off and restores it afterwards. The older ADL calls don't stay in sync with Radeon Software, so ADLX only | L |
| 2 | **Xbox mode check** | On PCs with 8–16 GB where Measure or Memory in use shows pressure, point to Settings > Gaming > Full screen experience; a switch only if it's a plain per-user setting | Rolling out to desktops and laptops since April 2026 (24H2 26100.8328, 25H2 26200.8328). It skips the Explorer shell; Microsoft says it frees about 2 GB. Windows' own version of what boosters promise | S |
| 3 | **Shader stutter after driver updates** | After a driver install, say the shader cache was cleared and first launches will stutter; flag a Measure run made right after a driver change; per game, show whether a shader cache exists yet | The most-discussed stutter of 2026 (SCSKiller, NVIDIA's Auto Shader Compilation beta, Microsoft's Advanced Shader Delivery). Kestrel doesn't compile shaders itself: that needs per-engine parsing, and the Windows and NVIDIA versions are arriving | S–M |
| 4 | **Input test** | Mouse polling rate (Raw Input events per second while moving, and how steady they are) and controller packet rate (XInput) on Controller & input | The thinnest page; read-only, no driver. HD OPTI has a tester | M |
| 5 | **Stutter cause finder** (research first) | A kernel DPC/ISR trace (ETW) during Measure, matched to frame-time spikes: "your Wi-Fi driver ran 4 ms during your 3 worst hitches" | LatencyMon is the community default but is criticised for misleading totals; xperf/ETW is the recommended way. No gaming tool ties hitches to a driver. Needs admin | L |
| 6 | **HDR and colour checks** | HDR on without a calibration profile (link to Microsoft's Windows HDR Calibration app), 8-bit output on a 10-bit display, limited RGB range | Read-only, through DisplayConfig, next to the VRR and Auto HDR status. "HDR looks washed out" is a top complaint | S–M |
| 7 | **Export and import my setup** | Save which Kestrel settings and profiles are on; after a reinstall or on a new PC, reapply them through the usual review list | Winhance has it, and gamers reinstall often. Builds on backup.txt and the Set up this PC review | S–M |
| 8 | **More games** | Presets for Counter-Strike 2 and Cyberpunk 2077 (one calibration run each), RDR2 DLSS values once verified | Planned earlier; each game ships on its own | M each |

Proposed order:
- **0.34 "Know your screen and shaders":** 2, 3 and 6 (small, read-only or Windows' own switch).
- **AMD:** 1, on hold until there is an AMD card to test on.
- **0.36 "Input and stutter":** 4, then 5 once the ETW trace is researched.
- 7 shipped in 0.37; 8 when it fits. Handheld awareness was dropped (no handheld to test on, and not needed).

### App basics (29 November 2026)
Not optimizer features: what portable Windows utilities usually have and Kestrel doesn't yet.

| # | Feature | What it does | Why | Effort |
|---|---|---|---|---|
| 9 | **Crash log** | A panic hook writes the message, location and version to `%LOCALAPPDATA%\Kestrel\crash.txt`; Copy diagnostics and Report a problem include the latest one | Release builds use `panic = "abort"` with no hook, so a crash leaves nothing to report | S |
| 10 | **Remove Kestrel** (Settings) | Restore everything first, then delete `%LOCALAPPDATA%\Kestrel`, the desktop shortcut and the Start with Windows entry; the exe is left for the user to delete | Clean removal for a portable app, and the end of the "everything is reversible" promise. Must refuse if any restore fails, so no backup is lost | S |
| 11 | **Search settings** | A search box that finds any switch across all pages and opens it on its page | Ten pages of switches now; Windows Settings and WinUtil both have search. Every tweak is already in one list (`tweak_page`) | M |

Shipped together in 0.38, with the admin-rights locks.

Outside the code: **publish to winget** (open since 0.14). Code signing is on hold for now.

Needs your decision:
- **Per-game server ping** needs network access to game servers, against the "no new network access" rule.
- **Shader precompiling (SCSKiller-style):** suggested skip, see 3.

Sources: [ADLX Anti-Lag](https://gpuopen.com/manuals/adlx/adlx-sdk-references/adlx-interfaces/3d-graphics/iadlx3dantilag), [ADLX Anti-Lag levels](https://gpuopen.com/manuals/adlx/adlx-_d_o_x__i_a_d_l_x3_d_anti_lag1), [AMD on ADL vs ADLX](https://community.amd.com:443/t5/gpu-developer-tools/working-with-antilag-feature-via-adl/td-p/595098) · [Xbox mode on PCs (Windows blog)](https://blogs.windows.com/windowsexperience/2026/04/30/windows-11-pc-gamers-xbox-mode-rolls-out-and-rog-xbox-ally-updates-include-auto-sr-preview/) · [SCSKiller test (TechSpot)](https://www.techspot.com/review/3189-fix-shader-compilation-stutter/), [its limits (XenoSpectrum)](https://xenospectrum.com/en/scskiller-shader-stutter-precompile-limits/), [NVIDIA Auto Shader Compilation](https://www.nvidia.com/en-us/geforce/news/nvidia-app-dlss-4-5-dynamic-multi-frame-generation-available-now/), [Advanced Shader Delivery](https://techspot.com/news/112755-microsoft-rolls-out-shader-stutter-fix-xbox-app.html) · [LatencyMon vs xperf (mastercomfig)](https://www.github.com/mastercomfig/mastercomfig/issues/730), [LatencyMon technical notes](https://www.resplendence.com/latencymon_technical) · [HDR on Windows (Digital Trends)](https://www.digitaltrends.com/computing/why-hdr-looks-terrible-in-windows/) · [Winhance (Windows Central)](https://www.windowscentral.com/software-apps/i-tried-winhance-to-debloat-and-optimize-my-windows-11-pc) · [ROG Xbox Ally game profiles (Microsoft)](https://developer.microsoft.com/en-us/games/articles/2026/05/improving-default-game-profile-support/), [Armoury Crate SE (Tom's Hardware)](https://www.tomshardware.com/video-games/handheld-gaming/asus-adds-separate-e-core-and-p-core-power-management-to-the-z2-extreme-powered-rog-xbox-ally-x-major-armory-crate-se-update-released-for-all-of-its-gaming-handhelds) · [Steam survey July 2026 (PCGamesN)](https://www.pcgamesn.com/steam/hardware-survey-july-2026-gpus)

## Earlier plan (still open)
- Driver Optimizer follow-ups: laptop (notebook) packages tested on a laptop, Windows 10's older tar (falls back to 7-Zip when installed), and whether the NVIDIA Display Container can start on demand while the classic Control Panel keeps working (needs an administrator test).
- Skipped from HD OPTI: controller overclocking (hidusbf), forced MSI mode, NIC tuning, USB port check.

## Custom-OS parity plan (from the KernelOS/xOS teardown, November 2026)
Goal: reach what KernelOS, xOS and AtlasOS do on an official install, keeping only changes with a technical justification, each detected, reversible and honest about its cost.

**Audit: Kestrel against the custom builds**
| Area | Custom builds | Kestrel today | Verdict |
|---|---|---|---|
| Telemetry, location, maps, phone, retail demo, Insider, wallet, fax, link tracking, hotspot, printing | xOS, Atlas, Revi disable these | Services tab (safe list) | Done |
| Diagnostic hosts: `diagnosticshub.standardcollector.service`, `PcaSvc`, `WdiServiceHost`, `WdiSystemHost`, `DPS`, `wercplsupport`, `InventorySvc` | xOS, Revi (Atlas: `PcaSvc`) | Missing | Add to Services (0.23) |
| Service grouping (`SvcHostSplitThresholdInKB` above RAM / `SvcHostSplitDisable`) | Atlas, xOS | Missing | Add as an opt-in tweak, labeled as cosmetic: fewer processes, same work (0.23) |
| Before/after measurement of processes, threads, handles, svchost, RAM, CPU, services, tasks, security | None publish this | Missing | Add System analysis (0.23) |
| Detecting AtlasOS/xOS/ReviOS/KernelOS and manual changes | n/a | Missing | Add (0.23): Atlas `C:\Windows\AtlasDesktop`, xOS `HKLM\SOFTWARE\XOSToolkit`, plus state signals |
| Game Mode, Game DVR, GPU scheduling, Delivery Optimization, power mode, USB suspend, NVIDIA shader cache, startup apps | All | Done | Keep |
| Telemetry scheduled tasks | Atlas (5 tasks), xOS (`DisableScheduledTasks.ps1`) | Missing | 0.24, after reading xOS's script and checking each task exists on 24H2/25H2 |
| Profiles Balanced / Competitive / Extreme | Atlas, xOS options | Presets for Windows settings only | 0.24: one profile choice spanning settings, services and tasks, hardware-aware |
| Removing inbox apps, Copilot/Recall | KernelOS, xOS | Set up removes some preinstalled apps | 0.25 (Extreme): Store apps are reinstallable; Recall through its Windows feature |
| Defender, Windows Update, mitigations, VBS off | KernelOS, xOS | VBS opt-in only | 0.25 (Extreme), behind explicit confirmation with the anti-cheat consequences; needs your decision first |
| `Win32PrioritySeparation` 0x26 | Atlas, xOS | — | Skip: decodes to client Windows' default (short, variable, 3x boost) |
| `NetworkThrottlingIndex` 10, `SvcHostSplitThresholdInKB` 3670016 | Revi, xOS | — | Skip: both equal the Windows default |
| `SystemResponsiveness`, `DisablePagingExecutive`, `DisablePageCombining`, `QueuedPresentLimit` | xOS, Atlas | — | Skip: KernelOS reverted all four in v1.5.1 |
| Global timer resolution, `useplatformclock`, HPET device off, forced MSI, TCP tweaks | Various | — | Skip: per-process since Windows 10 2004 (Microsoft), or no evidence, or risk |
| Health check text "Kestrel never turns security features off" | — | Contradicts the memory integrity opt-in | Fix (0.23) |

**Stages**
All three stages shipped together in 0.23.0. Still open: inspecting KernelOS's unpublished timer and power-plan values in a VM, and per-game NVIDIA/AMD driver profiles.

Next:
- More games, each through documented sources or one calibration (Counter-Strike 2 and Cyberpunk 2077 need one calibration run each); RDR2 DLSS and Overwatch file values once verified.
- NVIDIA "Prefer maximum performance" per game (small measured effect; needs per-game driver profiles) and AMD driver settings (ADLX).
- From 0.15: warn when an app being updated is open; update counts on the Overview.

## Context
You asked which features to add or improve to make Kestrel a true all-in-one tool for Windows gaming, optimizing and management. I compared Kestrel 0.13 against the tools people combine today:
- **Maintenance:** Microsoft PC Manager, CCleaner, Advanced SystemCare.
- **Tweaks:** WinUtil (Chris Titus), O&O ShutUp10++ (privacy).
- **Apps:** UniGetUI (winget front end).
- **Gaming:** NVIDIA App, Razer Cortex, Process Lasso, Playnite (game library), Intel PresentMon (frame-time measurement).
- **Disks:** WizTree (disk usage), CrystalDiskInfo (drive health).

COMPETITORS.md (0.11) already covered the boosters. Most of the old ROADMAP.md is done (safe delete, per-game hub, GPU/overlay/storage checks, native Store API, bulk uninstall, updates).

**Where Kestrel stands:** the honest-optimizer part is strong and rare. A user still needs other tools for:
- disk health and what fills the disk;
- privacy settings;
- installing apps;
- pausing Windows Update before a match;
- proving whether a change helped.

Those gaps are what make other apps "all-in-one".

The guiding rules stay:
- every change is opt-in, previewed and reversible;
- nothing runs in the background unless you turn on Start with Windows;
- no FPS promises;
- Windows' own documented mechanisms only.

## New features (ranked)

| # | Feature | What it does | Fits Kestrel because | Effort |
|---|---|---|---|---|
| 1 | **Drive health** (Status check + Gaming health) | Per drive: health, temperature, SSD wear ("percentage used"), media errors, power-on hours. | Read-only, and fixes a real cause of stutter and data loss (CrystalDiskInfo is the usual separate install). Windows exposes it natively: the NVMe health log through `IOCTL_STORAGE_QUERY_PROPERTY` (protocol-specific) and `IOCTL_STORAGE_PREDICT_FAILURE` for SATA. No admin for most drives. | M |
| 2 | **Deep cleanup: Windows.old + component store** | Adds a "Previous Windows installation" category (often 10–30 GB after a feature update) and "Windows component store cleanup" through `DISM /StartComponentCleanup`, Microsoft's supported method. | The biggest space wins after a feature update. Both are supported methods (Disk Cleanup does the same). Admin, preview and confirm. | M |
| 3 | **Privacy settings** (new Gaming-page tab or a Settings-style page) | About 10 documented, reversible toggles: advertising ID, tailored experiences, diagnostic data to Required, activity history, Start/lock-screen suggestions, Bing results in Start search, Copilot, Recall snapshots. | ShutUp10++-style control is expected in an all-in-one tool. It reuses the existing Tweak + backup + Revert system exactly, and is labeled as privacy, never as performance. | M |
| 4 | **Measure a game (before/after)** | Click Measure, play 60 s, and get average FPS, 1% lows and frame-time stability. Compare runs before and after a change. | The honest answer to boosters' FPS claims: users see real numbers from their own PC. Built on Intel PresentMon (MIT licensed, the industry standard); Kestrel uses it as a tool, not its own capture. Open choice: install PresentMon via winget on first use (recommended, keeps one exe), or bundle it. | L |
| 5 | **App installer ("Get apps")** | Search the winget catalog and install. A curated "New PC" list (Steam, Discord, Epic, 7-Zip, browsers…) with tick-and-install-all. | WinUtil's most-used tab. Reuses 0.13's winget queue, confirmation and id validation. | M |
| 6 | **Pause Windows Update** | "Pause updates for 1 / 2 / 5 weeks" and "Resume", using the same values Settings > Windows Update writes, so the user can avoid a surprise restart or download before a tournament. Shows the active hours. | Documented and reversible, no service changes. Unlike WinUtil, Kestrel never disables or blocks updates. | S |
| 7 | **Play from Kestrel** | A Play button on each detected game (Gaming > Games): it turns on Game Mode with that game's profile, then starts the game through its launcher URI (`steam://rungameid/…`, Epic, etc.). | Kestrel already detects games and profiles. Playnite-style launching without a resident watcher. | S–M |
| 8 | **Disk usage map** (Cleanup > Large files) | "What's using space": the largest folders per drive (including game folders), drill-down, Show in folder. | WizTree-style insight. Read-only. A folder walk first; reading the NTFS MFT directly is the faster upgrade later. | M |
| 9 | **System summary** (Settings > About this PC, or the Overview) | CPU, GPU and driver, RAM and speed, drives, displays and refresh, Windows build, with Copy for support forums. | Kestrel reads all of this already; it just isn't shown together. Helps "can I run it" and troubleshooting. | S |

## Improvements to existing features
- **Updates page:**
  - **Skip this version / Ignore app**, as in UniGetUI.
  - When Kestrel runs as administrator, warn before updating apps that installers may refuse (the error you hit).
  - Warn when an app being updated is open ("Spotify is running and will close").
  - Show the last check's update counts on the Overview.
- **Optimize PC:** add the new findings as review-only items (drive health warnings, Windows.old size, a pending update restart).
- **Startup apps:** show each app's startup impact where Windows records it, and sort by impact.
- **Game Mode:** per-game profiles from the Play button (feature 7). Show "Game Mode on: <game>" in the tray tooltip.
- **Distribution (high value, outside the code):**
  - **Code-sign the exe** (Azure Trusted Signing, about $10/month) so SmartScreen stops warning. This is the biggest barrier to new users.
  - **Publish Kestrel to winget** (`winget install Kestrel`), a small manifest PR to winget-pkgs.

## Researched and rejected (consistent with COMPETITORS.md)
- **Third-party driver updaters and driver cleaners (DDU), including SDIO-style driver packs:** mismatched drivers, packs assembled by third parties, and a high risk if run wrongly. Kestrel's Apps > Drivers (0.40) does the SDIO-style job with official, Microsoft-signed drivers only.
- **Disabling Windows Update entirely, forcing Edge out, aggressive debloat or stopping services:** documented breakage, with security costs. (Removing Edge the supported way, where Microsoft allows it in the EEA, is in 0.41.0; WebView2 and Edge Update stay.)
- **GPU overclocking or undervolting (Afterburner):** a hardware risk, and the vendor apps do it.
- **CPU/GPU temperature monitoring:** needs a kernel driver (WinRing0 has known vulnerabilities). GPU temperatures could come later from NVAPI/ADL, but are out of scope now.
- **Turning off memory integrity (VBS) automatically:** keep the current status and explanation only. The gain is real in CPU-bound games, but it's a security trade-off the user must make in Windows Security.
- **Process Lasso-style resident ProBalance and scheduled background maintenance:** both need a background process. Game Mode's efficiency mode covers the gaming case.

## Proposed next release (0.14): "Health and space"
Features **1 drive health**, **2 deep cleanup**, **6 pause Windows Update** and **9 system summary**:
- all read-only or using Windows' own supported methods;
- each S–M effort;
- no new dependencies;
- together they fill the biggest "still need another app" gaps.

Then:
- **0.15 "Control":** 3 privacy, 5 get apps, Updates improvements.
- **0.16 "Proof":** 4 measure a game, 7 play from Kestrel, 8 disk usage map.

Code signing and the winget listing can happen anytime.

**Files for 0.14:**
- `src/optimizer/health.rs` (new `drive_health()` check, next to `storage()`);
- `src/cleaner/scanner.rs` + `cleanup.rs` (new `Kind::WindowsOld`, `Kind::ComponentStore` using `run_hidden("dism.exe", …)`);
- `src/optimizer/tweaks.rs`, or a small settings module, for pause/resume (registry values under `HKLM\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings`, admin);
- `src/ui/mod.rs` Settings > About this PC.

**Reuse:**
- `health::gpu_drivers()`, `memory_speed`, `storage()`'s drive enumeration;
- `system::run_hidden`, `is_admin`, `create_restore_point`;
- the existing Check / Confirm / Job patterns.

## Verification (for 0.14)
- **Unit tests:** the NVMe health-log parser (fixture bytes), DISM output parsing, pause-date math.
- **Live read-only:** drive health on this PC (NVMe + any SATA), the Windows.old/component store size estimate (`/AnalyzeComponentStore`).
- **Manual, with your OK:** pause and resume Windows Update, checked in Settings > Windows Update. Component cleanup only if you agree (it is irreversible: it removes superseded Windows component versions, so older updates can no longer be uninstalled).
- **Final:** debug screenshots of every page, then fmt, clippy, tests and the release build.

## Sources
- [Microsoft PC Manager overview (Data Doctors)](https://wtop.com/tech/2026/01/data-doctors-should-i-be-using-microsoft-pc-manager), [BetaNews](https://betanews.com/article/microsoft-pc-manager-feels-like-ccleaners-little-brother)
- [WinUtil in 2026](https://christitus.com/winutil-in-2026/), [WinUtil user guide](https://winutil.christitus.com/guides/)
- [UniGetUI](https://marticliment.com/wingetui/), [AlternativeTo](https://alternativeto.net/software/wingetui/about)
- [O&O ShutUp10++ 2.2.1024](https://blog.oo-software.com/en/?p=10855), [2.0.1009](https://blog.oo-software.com/en/?p=10629)
- [PresentMon releases](https://github.com/GameTechDev/PresentMon/releases), [PresentMon 2.0 (Neowin)](https://www.neowin.net/news/intel-presentmon-gets-updated-to-version-200-brings-new-features-and-optimizations/)
- [NVIDIA App features](https://www.nvidia.com/en-us//geforce/news/nvidia-app-download-and-features), [NVIDIA overlay CPU stats (TechSpot)](https://www.techspot.com/news/113811-nvidia-app-adds-cpu-temperature-power-monitoring-overlay.html)
- [Process Lasso gaming docs](https://bitsum.com/docs/pl/gaming/)
- [Playnite](https://playnite.link), [comparison](https://api.playnite.link/docs/manual/gettingStarted/comparisonWithOtherSoftware.html)
- [WizTree](https://diskanalyzer.com/about)
- [CrystalDiskInfo / SSD health (TweakTown)](https://www.tweaktown.com/guides/11407/your-ssd-is-telling-you-its-about-to-die-heres-how-to-listen/index.html)
- [Game boosters roundup (iTechGuides)](https://www.itechguides.com/10-best-game-boosters-and-optimizers-for-windows-pc-in-2026/), [Tier1Settings tools comparison](https://tier1settings.com/best-pc-optimization-tools-for-gaming/)
- [Windows 11 gaming settings (Memento Mori Gaming)](https://mementomorigaming.com/guides/pc/windows-11-gaming-optimization), [WindowsForum tuning guide](https://windowsforum.com/news/windows-11-gaming-tuning-guide-2026-safe-consistent-performance.401517/)
