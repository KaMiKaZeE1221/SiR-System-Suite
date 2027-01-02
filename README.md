<p align="center"><img src="docs/icon.png" width="112" alt="SiR System Suite icon"></p>

# SiR System Suite

**One app that watches, explains and controls your Windows PC.** SiR System Suite brings SiR System Monitor, SiR Task Manager and SiR Latency Monitor together in a single native Windows app, written in Rust (eframe/egui). There is one window, one tray icon, one settings area, one log and one installer. Every feature of the three apps is kept.

![Dashboard](docs/screenshots/dashboard.png)

## What it is

Most people who care about their PC end up running three kinds of tool side by side:

- a **hardware monitor** for temperatures, clocks, power, fans and FPS,
- a **task manager** for what is running and what is using the CPU, memory, disk, GPU and network,
- a **network monitor** for whether the connection to the router, the internet and game servers is healthy.

SiR System Suite is all three in one place. The side panel has three groups, **Monitor**, **System** and **Network**, plus **Settings**. Each group is what one of the standalone SiR apps does, rebuilt so it shares the same window, theme, animations, logging, backups and updates. The pages also work together: latency targets appear as sensors on the dashboard, and the Performance page shows the GPU power and clocks read by the hardware monitor.

It is free, open source (GPLv3), has no accounts and sends no telemetry. It installs alongside the three standalone apps and keeps its own settings in `%APPDATA%\SiR System Suite`. On first launch it copies the settings of any of the three apps it finds.

## Prefer just one of them?

Not everyone wants the all-in-one. Each part is still available as its own app, and each keeps getting updates:

| App | What it does |
| --- | --- |
| [SiR System Monitor](https://github.com/KaMiKaZeE1221/SiR-System-Monitor) | Hardware sensors, dashboard, overlay, fan control and Web Monitor |
| [SiR Task Manager](https://github.com/KaMiKaZeE1221/SiR-Task-Manager) | Processes, performance, services and per-app bandwidth control |
| [SiR Latency Monitor](https://github.com/KaMiKaZeE1221/SiR-Latency-Monitor) | Latency, jitter and packet loss to the targets you choose |

## Monitor: your hardware, live

The Monitor pages come from **SiR System Monitor**. A bundled sensor host built on LibreHardwareMonitor reads the processor, graphics card, memory, motherboard fans, drives, network and supported power supplies. PresentMon adds FPS and frame times while a game runs.

- **Dashboard:** sensor cards for CPU, GPU, memory, PSU, fans, drives, network, ping and the app itself. Cards can be resized, reordered and styled (Classic, Neon, Minimal, Terminal, Accent Rail, Soft Glass, Split Header and Status Tags). Every sensor can be hidden, renamed or reordered from Sensor Selection.
- **Summary mode:** the minimum, average and maximum of every sensor since you last reset the stats. It is handy after a gaming session or a stress test.
- **Fan Control (experimental):** guarded software control of supported fan channels. Each fan can use firmware control, a manual speed, its own curve or the global curve, with an offset per fan. **Saved curves** switch every fan on the global curve to a different profile in one click. **Return All Fans to BIOS** is always one click away, and an external watchdog hands the fans back to the BIOS if the app ever stops unexpectedly.
- **On-screen overlay:** a compact always-on-top readout for games, with position, monitor, size, opacity and alert highlighting.
- **Frame cap:** SiR's own frame rate limiter for DirectX 9 to 12, OpenGL and Vulkan games, with a global limit, per-game caps, three limiter modes and scanline sync. It does not need RivaTuner. Nothing is loaded into games with an anti-cheat: those are capped by the NVIDIA or AMD driver's own frame limit.
- **Sensor alerts:** thresholds with severity and cooldown, shown in the app and as Windows notifications.
- **Web Monitor:** an optional read-only dashboard page for your phone or another computer. It is local-only by default.
- **Profiles and Discord Rich Presence.**

![Summary mode](docs/screenshots/summary.png)
![Fan Control](docs/screenshots/fan.png)

Enhanced sensors (motherboard fans, voltages, more temperatures) need administrator rights and the bundled PawnIO driver. Without them the suite still shows the built-in Windows sensors.

## System: what your PC is doing

The System pages come from **SiR Task Manager**, a faster and more detailed take on Windows Task Manager.

- **Processes:** apps and background processes grouped like Windows Task Manager, with real icons and expandable process trees. Each app shows CPU, GPU, VRAM, memory, disk and network, with sorting, search (`Ctrl+K`) and a column manager. You can end a task or a whole process tree, change priority and CPU affinity, and save **processor scheduling** rules that are applied again whenever the app starts.
- **Performance:** live charts for the CPU (overall or per core), memory, every disk, every network adapter and every GPU, with per-engine GPU graphs, VRAM, and GPU power and clocks.
- **App history, Users, Details and Services:** totals per app while the suite is open, the signed-in Windows accounts, every process with technical columns, and every Windows service, which you can start or stop.
- **Network Control (optional, off by default):** every TCP and UDP connection grouped by app, with live download and upload. Per-app rules can block LAN or internet access (Windows Firewall), set traffic priority (Windows QoS), or cap download and upload speed through the bundled WinDivert packet engine. A global bandwidth limit caps everything together, next to the per-app caps, and 60-second graphs show what the engine is doing. Five limiting types (FQ-CoDel, FQ-PIE, fair queueing, token bucket and policing) can be tuned in Settings → Network → Network Control, each setting with an explanation and a [guide](docs/guides/README.md) to read more. The standard one takes turns between connections, so one big download can't starve a game or a call.
- **Run new task** (optionally as administrator), and an option to **replace Windows Task Manager** so `Ctrl+Shift+Esc` opens the suite instead.

![Processes](docs/screenshots/processes.png)
![Performance](docs/screenshots/performance.png)
![Network Control](docs/screenshots/netcontrol.png)

## Network: is the connection healthy?

The Network pages come from **SiR Latency Monitor**. They probe the devices and servers you choose, every second if you like, and show how fast and how steady each one is.

- **Latency:** a live chart with 1m, 5m, 15m and 1h windows, plus a card per target with latency, a quality rating, a sparkline, average, jitter and packet loss.
- **Targets:** your router, other local devices and internet endpoints in one list, probed with ICMP or TCP connect time. Round trips are timed in microseconds, so fast LAN links show values like `0.42 ms`. The suite detects your gateway automatically.
- **Alerts:** high latency and repeated losses, as in-app notices and Windows notifications.
- **Logging:** optional CSV or JSONL files with every probe or only the failures, one file per day, and **Export session** for the history in memory.
- **Web access:** an optional read-only latency page for other devices, LAN-only by default and protected by a private access key.

![Latency](docs/screenshots/latency.png)
![Targets](docs/screenshots/targets.png)

## Settings: one place for everything

- **General** covers the whole suite: colour theme with your own colours, temperature unit, animations, start-up and tray, Discord, Windows notifications, performance, logs and cache, backup and restore, and updates.
- **Monitor**, **System** and **Network** hold each part's own settings, split into tabs down the left. Network Control is set up under **Settings → Network → Network Control**, next to the other network settings.
- One **backup** file holds the settings of all three parts. One **log** records sensor, system and network activity. The suite **updates itself** from GitHub releases, checking each installer's SHA-512 before running it.

![Settings](docs/screenshots/set-general.png)

## Install

Download `SiR-System-Suite-Setup-<version>.exe` from the [latest release](https://github.com/KaMiKaZeE1221/SiR-System-Suite/releases/latest). It needs Windows 10 or 11, 64-bit. The installer is not code-signed, so SmartScreen may say "Windows protected your PC" the first time; choose **More info > Run anyway**. After that, new versions install from Settings → General → Updates & about.

## Build

Requires Rust (stable, MSVC) and NSIS 3 for the installer. The sensor host (`sensor-host\bin`) and the network engine with the signed WinDivert 2.2.2 driver (`native\network-engine\build\x64\Release`) are included prebuilt.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build.ps1             # release build in target\release
powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1   # V<version>\ installer and latest.yml
powershell -ExecutionPolicy Bypass -File scripts\publish-release.ps1   # GitHub release with notes from CHANGELOG.md
```

See [CHANGELOG.md](CHANGELOG.md) for what changed in each version, and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for bundled components. SiR System Suite is free software under the [GNU General Public License version 3](LICENSE.txt).
