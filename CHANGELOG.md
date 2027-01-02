# Changelog

## 0.2.8 - 2027-01-02

- **Smooth graphs.** Settings → General → Appearance has a new **Smooth Graphs** card. The graphs on Performance, Processes and Network latency can now slide continuously, like the packet engine graphs on Network Control, which can be switched off there too. Each page has its own switch. Only Network Control is on to begin with. Smooth graphs run slightly behind live, 1.5 seconds at one reading per second, and stop while the suite is minimized or in the tray.
- **GPU usage on Processes is right again.** The GPU card's graph kept dropping to zero and back. The GPU row on the Performance page also showed 0% while another device was selected; it now always shows the usage.
- **Performance: a device list you can resize.** Drag the gap between the list and the graphs to fit long names. Double-click it to go back to the normal width.
- **Performance: a grid behind individual cores.** A button beside **Run new task** shows or hides the grid, for the cores and for the overall CPU graph.
- **Performance: a smaller graph view button.** One icon, next to the grid button, now switches between the overall CPU graph and the individual cores.
- **Drop-down boxes:** the text in the GPU graph selectors, and in the other drop-downs on the System pages, sits in the middle of its box.

## 0.2.7 - 2027-01-02

- **Five ways to limit bandwidth.** Settings → Network → Network Control has a new **Bandwidth limiting** card. Besides FQ-CoDel you can now choose **FQ-PIE**, **Fair queueing**, **Token bucket** or **Policing**. The choice applies to the global limit and to every per-app limit, and takes effect right away.
- **Every setting of each type can be changed**, from the delay target and reaction time to the burst and queue size, sharing by remote address, and marking packets instead of dropping them (ECN). Point at a setting to see what it does, or use its **Learn more** link to open our own guide to it, written in plain language. Each limiting type also has an advanced document for those who want the details. Each type has three ready-made profiles and remembers its own values.
- **Graphs keep going on every page.** The packet engine graphs used to stop while another page was open. They now pause only while the suite is minimized, or closed to the tray.
- **Network Control is lighter.** In a benchmark with a stand-in for the driver, the packet engine used about 63% less processor time holding traffic to a 500 Mbps limit, and about 10% less when nothing had to wait. The app no longer starts PowerShell to check the driver, and only works the connection list out again when it changes.
- **Updated components.** The libraries the suite is built with are at their latest stable versions, apart from a few that other libraries hold back. The frame limiter no longer uses a pre-release library: it now uses MinHook.

## 0.2.6 - 2027-01-02

- **Global bandwidth limit.** System → Network Control has a new **Global bandwidth limit**: one download and one upload cap for everything on this PC, with its own on/off switch. It works together with per-app limits: an app with its own limit keeps it and shares the global limit with the rest. It can include your local network or leave it at full speed. Connections take turns, so a big download should not hold up a game or a call while the limit is reached.
- **Packet engine panel, easier to read.** Larger text that follows your text size, plain labels with an explanation when you point at them, and the values sorted into three groups.
- **60-second graphs** for speed, packets, waiting time and dropped packets. They slide continuously. Point at a graph to read any second of it.
- **Application traffic can be minimized.** Click its heading to fold the list away; the suite remembers it. When the packet engine panel is open too, the list now keeps a full height and the page scrolls, where it used to be squeezed into a small strip.
- **More exact limits.** Traffic just above a cap could run up to about 25% faster than the cap in tests. Limits now hold to within about 1%.
- **Packet engine fixes.** A limit could be refused with "did not respond" when Windows was slow to release the new rules file; the app now waits for it. The engine could fail to stop while packets were still waiting, and very low upload limits could drop the large blocks Windows sends. When a limit's queue is full, packets are now dropped from the connection using the most, not from whichever one sends next.

## 0.2.5 - 2026-12-30

- **Add and Edit target:** the text in the Label, Address and TCP port boxes sits in the middle of its box again instead of against the bottom edge. The number boxes in Settings → Network (latency threshold and web port) use the same fix.
- **Targets:** the small LAN or WAN tag after each target's name is gone, because the Category column already shows it.

## 0.2.4 - 2026-12-30

- **No video memory while hidden.** One second after the suite is minimized, minimized to the tray or closed to the tray it lets go of the graphics card completely, and its VRAM drops to 0. Everything comes back when you open it. Monitoring, alerts, the frame cap and notifications keep running. If the on-screen overlay is on, only the small amount it needs stays in use (about 11 MB on a Radeon RX 6800 XT).
- **Less video memory while open.** The suite now draws with Direct3D 11 instead of OpenGL. On the same card, in a maximized 2560 x 1440 window, that takes about 40 MB; 0.2.3 took 136 MB.
- **Programs are no longer listed under Explorer.** In Processes, a program that was minimized to the tray appeared inside Explorer, because Explorer had started it. It is now listed under Background processes, like in Windows Task Manager. This affected any tray program, such as SiR RGB Commander and ShareX.

## 0.2.3 - 2026-12-28

- **Add to blacklist.** Every program under **Running now** in Settings → Monitor → Frame cap has a button that puts it on the never-cap list. It is uncapped straight away, without restarting it, and any per-game cap it had is removed. Take its name out of the Blacklist field to cap it again.
- **Remove buttons** in the per-game cap list no longer share one id, so with several games in the list a click always counts for its own row.

## 0.2.2 - 2026-12-28

- **Frame cap for games with an anti-cheat.** SiR's limiter still never loads into these games. They are now capped by the graphics driver's own frame limit instead, with the same global and per-game caps, and your own driver setting is put back afterwards. On AMD the driver has one limit for the whole card, lowered while such a game runs, and it works in full screen or a full-screen borderless window. A game that was already open when SiR started needs a restart. On NVIDIA it is set per game and applies from the game's next start. It was tested on a Radeon RX 6800 XT with DirectX 11 and 12 test programs; NVIDIA cards and Vulkan games have not been tried yet. A switch in Settings → Monitor → Frame cap turns this off.
- **More anti-cheats are recognised** and kept free of the limiter: EA anti-cheat, Vanguard, Ricochet, Counter-Strike 2 (VAC), Anti-Cheat Expert, nProtect GameGuard and XIGNCODE3, besides Easy Anti-Cheat and BattlEye. Other games can be added by name.

## 0.2.1 - 2026-12-28

- **Frame cap, SiR's own.** A new Settings → Monitor → Frame cap tab caps game frame rates with SiR's own limiter, without RivaTuner Statistics Server. Like RTSS it loads a small helper into the game and holds each frame back at the present call. It offers a global FPS limit (fractions such as 141.5 allowed), three limiter modes (async, front edge sync and back edge sync), scanline sync, per-game caps and a never-cap list. It works with DirectX 9, 10, 11 and 12, OpenGL and Vulkan games, 64-bit and 32-bit, and keeps working when RTSS is running too. Vulkan support has not been tried with a real game yet. Games protected by Easy Anti-Cheat or BattlEye are left alone. A **Running now** list shows each capped game, its graphics API and its current frame rate.
- **Windows notifications.** A new Settings → General → Notifications tab chooses what may notify you (app updates, sensor alerts, latency and packet-loss alerts, frame cap, problems with SiR itself), whether that is only while you are not using SiR, whether to hold back during full-screen games, and whether to play a sound. Critical sensor alerts still come through in a game; updates wait until it closes. Click a notification to open its page.
- **Update checks repeat every 6 hours** while SiR runs, not only at start-up, when automatic checks are on.
- **Suite colours.** Settings → General → Appearance has colour pickers for the accent, background, side menu, cards and panels, borders, text and secondary text. They change every page of the suite, Light and Dark keep their own set, and **Reset suite colours** puts the theme's colours back.
- **Animations everywhere.** Pages and settings tabs fade in when they open, the side menu slides open and shut, and menu groups fold and unfold smoothly with a turning arrow. The animation switches and speed in Settings → General → Appearance cover these too.
- **Network pages:** the LIVE tag is gone. The web dashboard and pause buttons now sit in each page's button row, in the same style as the other buttons.
- **Search boxes:** the placeholder text (such as "Search processes") now sits centred beside the magnifier and the Ctrl K badge in every search box.
- **Targets:** the LAN and WAN tags have a gap after the target's name and are centred on its line.
- **Latency:** the target names above the live latency chart no longer repeat each target's latency, which the target cards below already show.

## 0.2.0 - 2026-12-27

- **New settings layout.** Every settings page (General, Monitor, System and Network) now lists its categories down the left, each with an icon, a title and a short description, and shows the chosen category's settings beside it. This replaces the row of tabs along the top.
- **Settings resize with the window.** The settings beside the list are no longer held to a fixed width: they fill the space, and the General and Monitor cards use one, two or three columns as room allows.
- **Network Control moved to Settings → Network**, next to the other network settings. It is no longer under Settings → System.

## 0.1.9 - 2026-12-27

- **Discord Rich Presence connects on its own.** If the suite starts before Discord, it now keeps trying every 15 seconds and shows your status as soon as Discord is running, without turning the setting off and on. It also reconnects by itself when Discord is restarted.
- **The Setup Guide points to the right places.** Every step now names where its settings are in the suite (for example Settings → Monitor → Sensors → Sensor Sources, or Settings → General → Updates & about).
- **Shortcut buttons in the Setup Guide.** A row of **Go to** buttons at the top, and an **Open …** button in each step, take you straight to that settings tab.
- The overlay settings note now points to Sensor Selection in its new place.

## 0.1.8 - 2026-12-26

- **The GPU row in the Performance sidebar shows live core usage** (for example 77%) like the CPU, memory and disk rows, instead of the word "Ready". It shows a dash until the first reading arrives.

## 0.1.7 - 2026-12-25

- **A new, simpler icon.** The busy "System Monitoring" badge is replaced by an orange **SiR** on a dark disc, in the same colours. Each size from 16 to 256 px is drawn on its own, so it stays sharp in the taskbar, the tray, the title bar and the installer. The tray now asks Windows for its own small size instead of shrinking the 32 px picture into a blur. Notifications and the web views use the new icon too.
- **Tidier spacing across the settings pages.** Every card has the same gap above and below the line under its title, so controls no longer sit against it (Color Theme, Temperature Unit, Discord Rich Presence, Backup / Restore, Versions and the Network cards). Buttons after a row of switches (App Updates) get normal space again, the first card lines up with the tab bar, and the overlay status switch no longer draws a stray line.
- Sensor Selection rows are more compact, and the collapse arrow, rename and reset buttons sit centred on their rows.
- Buttons keep the same gap between their icon and label (the trash icon on **Clear All Cache** touched the text).
- **Page titles line up on every page.** Dashboard, Fan Control and the Network pages now put their small heading and title on the same lines as the System and Settings pages, and the Network pages have that small heading too.

## 0.1.6 - 2026-12-21

- **Discord shows SiR System Suite.** Rich Presence now reads "Playing SiR System Suite" instead of SiR System Monitor, the second line shows the suite's name and version, and the button links to the suite's GitHub page.
- The README explains what the suite is and what each part does, with screenshots and links to the standalone apps.

## 0.1.5 - 2026-12-21

- **In-app updates.** SiR System Suite now checks its own GitHub releases, the same way SiR System Monitor, SiR Task Manager and SiR Latency Monitor do. Each release carries a `latest.yml` that names the installer, its size and its SHA-512. Settings → General → Updates & about shows the newest version and its release notes, downloads the installer, checks it against that hash and runs it. **Check for updates on start-up** works again, now that the suite has its own release channel.
- Releases are published from `scripts/publish-release.ps1`, which builds the installer and `latest.yml` and uses this changelog for the release notes.

## 0.1.4 - 2026-12-21

- **Animations cover the whole suite.** The animation switches and speed now drive the System and Network pages too: hovers, switches, page and tab transitions, menus, dialogs and notices. Turning animations off stops them everywhere. "Dashboard & Summary" is now called **Page transitions**.
- **One log for the whole suite.** The readable log now records System activity (ending tasks, priority and CPU changes, services, running new tasks, Network Control rules and the packet driver, and every notice) and Network activity (targets added or removed, a target that stops responding or comes back, latency alerts, pausing). With **Advanced logging** on it also records page changes and Network settings changes.
- **Sensor Selection groups start closed** and the suite remembers which ones you open.
- **Cache that means something.** The old app-cache folder is no longer used, which is why its size was always 0. Settings → General → Performance & logs now lists every cache with its size and its own **Clear** button: process icons for the System pages, the saved sensor list that lets the dashboard fill in at start-up, and leftovers from the older Electron apps (browser cache and stale administrator scripts). **Clear All Cache** clears them all. First launch no longer copies the Electron leftovers from SiR Latency Monitor.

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
