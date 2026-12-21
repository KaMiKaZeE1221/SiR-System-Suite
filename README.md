# SiR System Suite

SiR System Monitor, SiR Task Manager and SiR Latency Monitor in one native Windows app, written in Rust (eframe/egui). One window, one tray icon, one settings area and one installer, with every feature of the three apps.

- **Monitor:** live sensor dashboard and Summary, Fan Control with saved curves, on-screen overlay, sensor alerts, Web Monitor, profiles and Discord Rich Presence.
- **System:** Processes, Performance, App history, Users, Details and Services, plus Network Control (per-app bandwidth limits and blocking).
- **Network:** live latency to your targets, history, logging and alerts.
- **Settings:** General (theme, start-up and tray, performance, logs and cache, backup, updates) plus Monitor, System and Network settings.

It installs alongside the three separate apps and keeps its own settings in `%APPDATA%\SiR System Suite`. On first launch it copies the settings of any of the three apps it finds.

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
