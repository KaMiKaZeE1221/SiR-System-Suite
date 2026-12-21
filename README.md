# SiR System Suite

SiR System Monitor, SiR Task Manager and SiR Latency Monitor in one native Windows app, written in Rust (eframe/egui). One window, one tray icon, one settings area and one installer, with every feature of the three apps.

![Dashboard](docs/screenshots/dashboard.png)

- **Monitor:** live sensor dashboard and Summary, Fan Control with saved curves, on-screen overlay, sensor alerts, Web Monitor, profiles and Discord Rich Presence.
- **System:** Processes, Performance, App history, Users, Details and Services, plus Network Control (per-app bandwidth limits and blocking).
- **Network:** live latency to your targets, history, logging and alerts.
- **Settings:** General (theme, start-up and tray, performance, logs and cache, backup, updates) plus Monitor, System and Network settings.

## Prefer just one of them?

Not everyone wants the all-in-one. Each part is still available as its own app, and they keep getting updates:

| App | What it does |
| --- | --- |
| [SiR System Monitor](https://github.com/KaMiKaZeE1221/SiR-System-Monitor) | Hardware sensors, dashboard, overlay, fan control and Web Monitor |
| [SiR Task Manager](https://github.com/KaMiKaZeE1221/SiR-Task-Manager) | Processes, performance, services and per-app bandwidth control |
| [SiR Latency Monitor](https://github.com/KaMiKaZeE1221/SiR-Latency-Monitor) | Latency, jitter and packet loss to the targets you choose |

It installs alongside the three separate apps and keeps its own settings in `%APPDATA%\SiR System Suite`. On first launch it copies the settings of any of the three apps it finds.

## Screenshots

**Summary mode:** minimum, average and maximum for every sensor since you started watching.
![Summary mode](docs/screenshots/summary.png)

**Fan Control:** per-channel control, a global curve and saved curves.
![Fan Control](docs/screenshots/fan.png)

**Processes:** apps and background processes grouped like Windows Task Manager, with GPU, VRAM, network and disk per process.
![Processes](docs/screenshots/processes.png)

**Performance:** CPU, memory, disks, GPU and network graphs.
![Performance](docs/screenshots/performance.png)

**Network Control:** per-app bandwidth limits, priorities and blocking through the packet engine.
![Network Control](docs/screenshots/netcontrol.png)

**Latency:** live latency, jitter and loss for every target.
![Latency](docs/screenshots/latency.png)

**Targets:** local devices and internet endpoints side by side.
![Targets](docs/screenshots/targets.png)

**Settings:** one settings area for the whole suite.
![Settings](docs/screenshots/set-general.png)

## Install

Download `SiR-System-Suite-Setup-<version>.exe` from the [latest release](https://github.com/KaMiKaZeE1221/SiR-System-Suite/releases/latest). The app checks for new releases itself (Settings → General → Updates & about).

## Build

Requires Rust (stable, MSVC) and NSIS 3 for the installer. The sensor host (`sensor-host\bin`) and the network engine with the signed WinDivert 2.2.2 driver (`native\network-engine\build\x64\Release`) are included prebuilt.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build.ps1             # release build in target\release
powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1   # V<version>\ installer and latest.yml
powershell -ExecutionPolicy Bypass -File scripts\publish-release.ps1   # GitHub release with notes from CHANGELOG.md
```

See [CHANGELOG.md](CHANGELOG.md) for what changed in each version, and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for bundled components.
