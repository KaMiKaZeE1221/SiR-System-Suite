# SiR All In One: plan

One native Rust (egui) app that does everything SiR System Monitor 2.0.11, SiR Task Manager 1.0.4 and SiR Latency Monitor 1.6.0 do today, in one window, with one tray icon, one settings screen and one installer. The three source folders are only read, never changed.

## 1. What each app does today (inventory)

### SiR System Monitor 2.0.11 (`J:\SiR_System_Monitor\rust-native`, ~21k lines of Rust + shared `rust-rewrite` modules)
- Sensor dashboard fed by the bundled SiR.SensorHost (LibreHardwareMonitor 0.9.6, PawnIO 2.2.0 driver), PresentMon 2.6.1 FPS for games, ping, WAN IP, App card.
- Layout presets, Custom layout with 8 px grid card resize and drag, Summary mode, card styles, per-sensor graphs (right-click > Show graph), sensor rename / order / hide.
- Sensor alerts (with master switch), On-screen overlay (transparent topmost window, per-group limits, colours, category order).
- Fan Control: hero card, controls, Curve Studio, saved curves, safety (min, hysteresis, emergency), return to BIOS, Fan Control Guide.
- Themes (light/dark/follow Windows, accents, custom colours, fonts, animations with speed and intensity presets).
- Web Monitor (Browser View) with its own layout, token, read-only, bind to any address.
- Discord Rich Presence, tray, global hotkeys, start with Windows, start minimized, startup delay, profiles, Import/Export (including Electron 1.4.x backups), diagnostics + support bundle, activity log + advanced logging, crash watchdog, headless mode on RDP disconnect, updater (latest.yml + SHA-512), hardware acceleration off = DX12 WARP.

### SiR Task Manager 1.0.4 (`J:\SiR_Task_Manager\rust-native`, ~14k lines)
- Processes: apps/background grouped, process trees, real icons, CPU/GPU/VRAM/memory/disk/network per app, heat map, sorting, search (Ctrl+K), column manager, end task / end tree, open file location, search online, properties, priority, affinity, saved processor scheduling rules.
- Performance: 60 s charts for CPU (overall / per core), memory breakdown, every disk, every network adapter, every GPU (per-engine graphs, VRAM, NVML clocks and power).
- Network Control: every TCP/UDP endpoint by app, close TCP connections, firewall block LAN/internet, QoS priority, download/upload caps via the WinDivert packet engine (`PulseNetworkEngine.exe`, scheduled task for no-prompt starts), queue profiles, engine telemetry.
- App history, Users, Details, Services (start/stop).
- Run new task (optionally as admin), replace Windows Task Manager (Ctrl+Shift+Esc), themes, text sizes, collapsible sidebar, refresh speed, pause while hidden, always on top, start with Windows, start minimized, tray, updater, migration from Pulse.
- Direct3D 11 renderer (vendored eframe 0.38.1) with OpenGL fallback.

### SiR Latency Monitor 1.6.0 (`J:\testtestest\NetPulseRust\native`, ~8.5k lines)
- ICMP and TCP probes with microsecond timing, high-resolution mode, per-target loops, auto gateway detection.
- Overview tiles, real-time chart (1m/5m/15m/1h, legend toggles, loss markers, hover), smooth graphs, target cards with sparkline / quality / jitter / loss and drag reorder.
- Targets page (add / edit / enable / remove, detected network), Logging (CSV/JSONL, all or failures, daily files, session export).
- Alerts as Windows notifications, read-only web dashboard (LAN-only by default, access key, WAN confirm), dark/light + custom palette, flat look, window options, keyboard shortcuts, updater, NetPulse migration.

## 2. How they come together

One process and one window. A single sidebar holds every page:

| Group | Pages |
|---|---|
| Monitor | Dashboard (sensor cards, Summary mode), Fan Control, Overlay |
| System | Processes, Performance, App history, Users, Details, Services |
| Network | Latency (overview chart + target cards), Targets, Network Control, Logging |
| Settings | One settings screen with every section from all three apps |

Shared, built once instead of three times:
- **Window and shell**: custom title bar, tray menu, single instance, start with Windows, start minimized / to tray, always on top, hotkeys, headless RDP mode, crash watchdog, one updater, one activity log.
- **Renderer**: Direct3D 11 by default (the vendored eframe the Task Manager and Latency Monitor use, about 85 MB less VRAM than OpenGL on your RX 6800 XT), OpenGL fallback, DX12 WARP when hardware acceleration is off. If the transparent overlay can't work under D3D11, the overlay viewport keeps OpenGL.
- **Theme**: System Monitor's theme engine (accents, custom colours, fonts, animations, card styles) drives every page; the Task Manager text-size options and the Latency Monitor flat look become theme options.
- **Settings, profiles and backups**: one settings folder (`%APPDATA%\SiR All In One`), one Import/Export file that holds all three apps' settings, and on first launch it copies settings from all three installed apps (and from their older Electron / Pulse / NetPulse folders).

## 3. Features that only exist because they are combined
- Latency targets become dashboard sensors: they can be cards, graphs, alerts, overlay lines and Web Monitor cards (this replaces the System Monitor's single ping host, which becomes the first latency target).
- The Performance page reads GPU power and clocks, fan speeds and temperatures from the sensor host for every GPU vendor, not only NVIDIA.
- Dashboard App card and FPS card link to the process in Processes; right-click a process to "Show FPS in overlay" or "Add to dashboard".
- Network Control right-click on a connection: "Monitor latency to this host" adds a latency target.
- One alert engine: sensor alerts, latency alerts and new "process uses more than X" alerts, shown as Windows notifications and in the overlay.
- One Web Monitor on one port, with pages for sensors, latency and a read-only process / network summary.
- Discord presence and the overlay can show latency and top process.

## 4. Build order
1. Scaffold: workspace in `J:\SiR_All_In_One` with the vendored eframe, the shell window, settings folder, build script. Bring the System Monitor in first (it is the largest and owns the sensor host), unchanged in behaviour.
2. Bring the Task Manager in as the System pages and Network Control, moving its code to the same windows-sys / ureq / sha2 versions.
3. Bring the Latency Monitor in as the Network pages (tokio runtime kept for probes and its web server, merged into one web server in step 4).
4. Merge the shared parts: shell, tray, updater, settings screen, theme, profiles and Import/Export, first-launch migration.
5. Add the combined features in section 3.
6. Installer (NSIS, Program Files, one UAC prompt): sensor host, PresentMon, PawnIO, network engine + WinDivert, scheduled task, Task Manager replacement option, uninstall cleanup, `latest.yml`.
7. Test every item in the inventory above against the original apps (parity checklist like the System Monitor's PARITY.md), then hand you the installer to try. Nothing is published to GitHub without your go-ahead.

## 5. Open questions
- App name and GitHub repo for updates (working name: **SiR All In One**).
- Should installing it remove the three separate apps, or install beside them (recommended until you are happy with it)?
