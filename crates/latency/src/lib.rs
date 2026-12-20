//! SiR System Suite (formerly NetPulse): a native (egui) port of the Electron latency monitor.

/// Version of this part, shown in the suite's About section.
pub const PART_VERSION: &str = env!("CARGO_PKG_VERSION");
mod core;
mod logger;
mod model;
mod palette;
mod platform;
mod probe;
mod settings_model;
mod systeminfo;
mod ui;
mod updater;
mod web;
mod web_history;

use eframe::egui;
use platform::InstanceGuard;

pub use ui::View;

/// One latency target's live numbers, as the suite's dashboard shows them.
#[derive(Clone, Debug, Default)]
pub struct TargetReading {
    pub id: String,
    pub label: String,
    pub address: String,
    /// Last round trip in ms, `None` while waiting or after a lost probe.
    pub latency: Option<f64>,
    pub average: Option<f64>,
    pub jitter: Option<f64>,
    pub loss: Option<f64>,
    /// At least one probe was sent.
    pub probed: bool,
}

/// The Latency Monitor part inside SiR System Suite: its probe runtime and its UI.
pub struct LatencyPart {
    pub app: ui::App,
    runtime: Option<tokio::runtime::Runtime>,
}

impl LatencyPart {
    /// Starts probing with the settings in `data_dir` (the suite's latency folder).
    pub fn new(ctx: &egui::Context, data_dir: std::path::PathBuf) -> Self {
        core::set_user_data_dir(data_dir);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("sir-latency-worker")
            .enable_all()
            .build()
            .expect("tokio runtime");
        let core = core::Core::start(runtime.handle().clone());
        let app = ui::App::new(ctx, core, None, false, false, None);
        Self { app, runtime: Some(runtime) }
    }

    /// Live readings of every enabled target, for the suite's dashboard sensors.
    pub fn readings(&self) -> Vec<TargetReading> {
        let core = self.app.core();
        let settings = core.settings();
        let stats = core.stats.lock();
        settings
            .hosts
            .iter()
            .filter(|host| host.enabled)
            .map(|host| {
                let stat = stats.get(&host.id);
                TargetReading {
                    id: host.id.clone(),
                    label: host.label.clone(),
                    address: host.address.clone(),
                    latency: stat.filter(|stat| stat.last_ok).and_then(|stat| stat.last),
                    average: stat.and_then(model::host_average),
                    jitter: stat.and_then(model::host_jitter),
                    loss: stat.map(model::host_loss),
                    probed: stat.is_some_and(|stat| stat.sent > 0),
                }
            })
            .collect()
    }

    /// Adds a target (from the suite, such as Network Control's "Monitor latency").
    pub fn add_target(&self, label: &str, address: &str) -> Result<(), String> {
        let core = self.app.core();
        if core.settings().hosts.iter().any(|host| host.address.eq_ignore_ascii_case(address)) {
            return Err(format!("{address} is already a latency target."));
        }
        core.add_host(serde_json::json!({ "label": label, "address": address, "category": "wan", "mode": "icmp", "enabled": true }))
    }

    pub fn shutdown(&mut self) {
        self.app.shutdown();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(std::time::Duration::from_millis(500));
        }
    }
}

fn window_icon() -> Option<egui::IconData> {
    // Use the largest PNG frame inside the bundled .ico for the title bar and taskbar.
    let bytes: &[u8] = include_bytes!("../assets/icon.ico");
    if bytes.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let png = (0..count)
        .filter_map(|index| {
            let entry = 6 + index * 16;
            let size = u32::from_le_bytes(bytes.get(entry + 8..entry + 12)?.try_into().ok()?) as usize;
            let offset = u32::from_le_bytes(bytes.get(entry + 12..entry + 16)?.try_into().ok()?) as usize;
            bytes.get(offset..offset + size)
        })
        .filter(|image| image.starts_with(b"\x89PNG"))
        .max_by_key(|image| image.len());
    match png {
        Some(png) => eframe::icon_data::from_png_bytes(png).ok(),
        None => eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).ok(),
    }
}

pub fn standalone_main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);

    if has("--sir-latency-quit") || has("--netpulse-quit") {
        platform::signal_existing_quit();
        return Ok(());
    }

    // Isolated test runs (SIR_LATENCY_USER_DATA) skip the single-instance lock.
    let instance = if core::isolated() {
        InstanceGuard::none()
    } else {
        match InstanceGuard::acquire() {
            Some(guard) => guard,
            None => {
                platform::signal_existing_show();
                return Ok(());
            }
        }
    };

    core::migrate_legacy_data();
    platform::register_app_id();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("sir-latency-worker")
        .enable_all()
        .build()
        .expect("tokio runtime");
    let core = core::Core::start(runtime.handle().clone());
    let settings = core.settings();
    let start_minimized = settings.start_minimized;
    let start_hidden = start_minimized && settings.minimize_to_tray;
    let saved = ui::read_window_state();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(core::APP_NAME)
        .with_app_id(platform::APP_USER_MODEL_ID)
        .with_decorations(false)
        .with_inner_size([saved.map(|s| s.width).unwrap_or(1440.0), saved.map(|s| s.height).unwrap_or(940.0)])
        .with_min_inner_size([1080.0, 700.0])
        .with_maximized(saved.map(|s| s.maximized).unwrap_or(false))
        .with_visible(!start_hidden);
    if let Some((x, y)) = saved.and_then(|s| Some((s.x?, s.y?))) {
        viewport = viewport.with_position([x, y]);
    }
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let centered = saved.and_then(|s| s.x).is_none();
    let options = |renderer| eframe::NativeOptions {
        viewport: viewport.clone(),
        renderer,
        centered,
        ..Default::default()
    };
    // The app is created by whichever renderer starts first; if Direct3D 11 fails
    // before that, the parts it needs are still here for the OpenGL fallback.
    let parts = std::rc::Rc::new(std::cell::RefCell::new(Some((core, instance))));
    let creator = |parts: std::rc::Rc<std::cell::RefCell<Option<(core::Shared, InstanceGuard)>>>| -> eframe::AppCreator<'static> {
        Box::new(move |cc| {
            let (core, instance) = parts.borrow_mut().take().ok_or("app already created")?;
            Ok(Box::new(ui::App::new(&cc.egui_ctx, core, Some(instance), start_hidden, start_minimized && !start_hidden, saved)))
        })
    };
    // Direct3D 11 needs far less video memory than OpenGL (on AMD the OpenGL
    // driver alone takes about 85 MB). SIR_LATENCY_RENDERER=glow forces OpenGL.
    let renderer = match std::env::var("SIR_LATENCY_RENDERER").as_deref() {
        Ok("glow") | Ok("opengl") => eframe::Renderer::Glow,
        _ => eframe::Renderer::D3d11,
    };
    let mut result = eframe::run_native(core::APP_NAME, options(renderer), creator(parts.clone()));
    if result.is_err() && renderer == eframe::Renderer::D3d11 && parts.borrow().is_some() {
        eprintln!("Direct3D 11 renderer failed ({:?}); falling back to OpenGL", result.as_ref().err());
        result = eframe::run_native(core::APP_NAME, options(eframe::Renderer::Glow), creator(parts));
    }
    runtime.shutdown_timeout(std::time::Duration::from_millis(500));
    result
}
