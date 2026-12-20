# Changelog

## 0.1.3 - 2026-12-21

- **Settings → General** holds the settings that belong to the whole suite rather than one part: colour theme, temperature unit and animations; start-up, tray and Discord Rich Presence; performance, recovery and logging; backup and restore; updates and versions. Settings → Monitor keeps only what is about the dashboard, sensors, alerts, the overlay and sharing.
- **The navigation groups fold.** Click Monitor, System, Network or Settings in the side panel to fold that group; a folded group still shows the page you are on. The suite remembers which groups are folded.
- **Backups cover every part.** Export now includes the System and Network settings as well as the Monitor settings, and importing a backup restores all three after a restart.
- Settings → General → Updates & about lists the versions of the Monitor, System and Network pages.

## 0.1.2 - 2026-12-21

- **Monitor settings look like the rest of the suite.** Switches are flat rows with the switch on the right, choices use the quiet accent style, and fields and buttons use the same raised fill as the System and Network settings. The text size stays fixed on the settings pages.
- The Dashboard header no longer has its own Fan Control button or Settings gear; both are in the side panel.

## 0.1.1 - 2026-12-21

- **Settings pages with header tabs.** Monitor, System and Network settings each have one heading and a row of tabs, one per category, and the suite remembers the tab you were on. Monitor settings no longer show the sensor cards.
- **One look across every page.** All pages share the same background, card fill, borders and header layout. The Network pages are no longer darker than the rest, and the Dashboard and Fan Control headers match the other pages.

## 0.1.0 - 2026-12-21

- **First version of SiR System Suite**: SiR System Monitor 2.0.11, SiR Task Manager 1.0.4 and SiR Latency Monitor 1.6.0 in one native Rust app, with one window, one tray icon, one settings area and one installer. Every feature of the three apps is kept.
- **Monitor:** the sensor dashboard and Summary, Fan Control, the on-screen overlay, sensor alerts, the Web Monitor, profiles and Discord Rich Presence.
- **System:** Processes, Performance, App history, Users, Details and Services, plus Network Control (per-app bandwidth limits and blocking). The Performance page shows the GPU power and clocks read by the sensor host.
- **Network:** live latency, targets, logging and alerts. Latency targets also appear as sensors on the dashboard's Ping card.
- One colour theme for every page. It installs alongside the three separate apps and keeps its own settings. On first launch it copies the settings of any of the three apps it finds.
