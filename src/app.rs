use crate::audio::AudioPlayer;
use crate::jobs::{IslandStatePayload, JobRunner, RunnerListener};
use crate::models::{FileActionId, RadialAction, ToolID};
use crate::operations::file_actions;
use crate::paths::{file_name, stripped_base_name, unique_directory, unique_url, MAX_BATCH_FILES};
use crate::platform::island_overlay::{IslandDispatch, IslandOverlay};
use crate::platform::wheel_overlay::{WheelController, WheelDispatch};
use crate::settings::AppSettings;
use crate::ui::batch::{render_batch_window, BatchUiState};
use crate::ui::settings::{render_settings_window, SettingsTab, SettingsUiState};
use crate::ui::theme::{apply_palette, install_fonts, Palette};
use crate::ui::tools::ToolWindowSession;
use crate::updater::UpdateCheckResult;
use egui::{ViewportBuilder, ViewportClass, ViewportCommand, ViewportId};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use uuid::Uuid;

pub enum AppCommand {
    OpenBatch(Vec<String>),
    AddBatchFiles(Vec<String>),
    OpenSettings(Option<String>),
    OpenTool { tool: ToolID, files: Vec<String> },
    PresentWheel { files: Vec<String>, advanced: bool },
    PickFilesForWheel { advanced: bool },
    OpenLogs,
    Quit,
}

pub struct AppCore {
    pub rt: tokio::runtime::Handle,
    pub settings: Arc<RwLock<AppSettings>>,
    pub runner: JobRunner,
    pub wheel: WheelController,
    pub island: IslandOverlay,
    pub audio: AudioPlayer,
    pub cached_update: Arc<Mutex<Option<UpdateCheckResult>>>,
    cmd_tx: Sender<AppCommand>,
    egui_ctx: Mutex<Option<egui::Context>>,
}

impl AppCore {
    pub fn new(
        rt: tokio::runtime::Handle,
        settings: Arc<RwLock<AppSettings>>,
        cmd_tx: Sender<AppCommand>,
    ) -> Arc<Self> {
        let runner = JobRunner::new(rt.clone(), settings.clone());
        let wheel = WheelController::new(settings.clone());
        let island = IslandOverlay::new();
        let audio = AudioPlayer::new();

        let core = Arc::new(Self {
            rt,
            settings,
            runner,
            wheel,
            island,
            audio,
            cached_update: Arc::new(Mutex::new(None)),
            cmd_tx,
            egui_ctx: Mutex::new(None),
        });

        core.runner.add_listener(Arc::new(core.island.clone()));
        core.runner.add_listener(core.clone());
        core.wheel.set_dispatch(core.clone());
        core.island.set_dispatch(core.clone());
        core
    }

    pub fn set_egui_ctx(&self, ctx: egui::Context) {
        *crate::lock_or_recover(&self.egui_ctx) = Some(ctx);
    }

    pub fn request_repaint(&self) {
        if let Some(ctx) = crate::lock_or_recover(&self.egui_ctx).as_ref() {
            ctx.request_repaint();
        }
    }

    pub fn send_cmd(&self, cmd: AppCommand) {
        let _ = self.cmd_tx.send(cmd);
        self.request_repaint();
    }

    pub fn save_settings(&self, mut next: AppSettings) -> Result<(), String> {
        next.normalize();
        let (prev_auto, prev_ctx) = {
            let r = crate::read_or_recover(&self.settings);
            (r.launch_at_login, r.explorer_context_menu)
        };
        if prev_auto != next.launch_at_login
            && let Err(err) = crate::platform::win32_util::set_autostart(next.launch_at_login) {
                crate::updater::log_warn("autostart", &err);
            }
        if prev_ctx != next.explorer_context_menu
            && let Err(err) = crate::settings::sync_explorer_context_menu(next.explorer_context_menu) {
                crate::updater::log_warn("registry", &err);
            }
        next.save()?;
        *crate::write_or_recover(&self.settings) = next.clone();
        if !next.show_progress_island {
            self.island.on_island_visibility(false);
        }
        self.runner.emit_update();
        self.request_repaint();
        Ok(())
    }

    pub fn dispatch_radial_action(&self, action: RadialAction, files: Vec<String>) {
        match action {
            RadialAction::Convert { target } => {
                self.runner.convert_files(files, target);
            }
            RadialAction::Tool { tool } => {
                if tool == ToolID::MuteVideo {
                    let cfg = crate::read_or_recover(&self.settings).clone();
                    crate::ui::tools::video_tools::run_mute_video(&Arc::new(self.clone_handle()), &cfg, &files);
                } else {
                    self.send_cmd(AppCommand::OpenTool { tool, files });
                }
            }
            RadialAction::FileAction { action: fa } => {
                let paths: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
                match fa {
                    FileActionId::Duplicate => {
                        self.runner.enqueue(
                            "Duplicate",
                            &format!("{} file(s)", paths.len()),
                            "file-plus",
                            Box::new(move |_, prog| {
                                let out = file_actions::duplicate_files(&paths)?;
                                prog(1.0);
                                Ok(out)
                            }),
                        );
                    }
                    FileActionId::Hash => {
                        self.runner.enqueue(
                            "SHA-256",
                            &format!("{} file(s)", paths.len()),
                            "hash",
                            Box::new(move |_, prog| {
                                let report = file_actions::hash_report(&paths)?;
                                let _ = file_actions::copy_text_to_clipboard(&report);
                                prog(1.0);
                                Ok(vec![])
                            }),
                        );
                    }
                    FileActionId::Extract => {
                        let cfg = crate::read_or_recover(&self.settings).clone();
                        for src in paths {
                            let base = stripped_base_name(&file_name(&src));
                            let out_dir = cfg.output_location.resolve_dir(&src, &cfg.custom_output_dir);
                            let dest_dir = unique_directory(&out_dir, &base);
                            let detail = file_name(&src);
                            self.runner.enqueue(
                                "Extracting",
                                &detail,
                                "folder-open",
                                Box::new(move |_, prog| {
                                    let out = crate::engines::archive_engine::extract_archive(&src, &dest_dir)?;
                                    prog(1.0);
                                    Ok(vec![out])
                                }),
                            );
                        }
                    }
                    FileActionId::Zip | FileActionId::SevenZ | FileActionId::TarGz => {
                        let cfg = crate::read_or_recover(&self.settings).clone();
                        if let Some(first) = paths.first() {
                            let out_dir = cfg.output_location.resolve_dir(first, &cfg.custom_output_dir);
                            let base = if paths.len() == 1 {
                                stripped_base_name(&file_name(first))
                            } else {
                                "archive".into()
                            };
                            let (ext, label) = match fa {
                                FileActionId::SevenZ => ("7z", "7Z"),
                                FileActionId::TarGz => ("tar.gz", "TAR.GZ"),
                                _ => ("zip", "ZIP"),
                            };
                            let dest = unique_url(
                                &out_dir,
                                &base,
                                if paths.len() == 1 { "" } else { "bundle" },
                                ext,
                                &HashSet::new(),
                            );
                            let detail = if paths.len() == 1 {
                                file_name(first)
                            } else {
                                format!("{} items", paths.len())
                            };
                            self.runner.enqueue(
                                &format!("Creating {label}"),
                                &detail,
                                "archive",
                                Box::new(move |_, prog| {
                                    let out = match fa {
                                        FileActionId::SevenZ => {
                                            crate::engines::archive_engine::create_sevenz_from_paths(&paths, &dest)?
                                        }
                                        FileActionId::TarGz => {
                                            crate::engines::archive_engine::create_targz_from_paths(&paths, &dest)?
                                        }
                                        _ => crate::engines::archive_engine::create_zip_from_paths(&paths, &dest)?,
                                    };
                                    prog(1.0);
                                    Ok(vec![out])
                                }),
                            );
                        }
                    }
                    _ => {
                        let _ = file_actions::run_file_action(fa, &paths);
                    }
                }
            }
        }
    }

    fn clone_handle(&self) -> Self {
        Self {
            rt: self.rt.clone(),
            settings: self.settings.clone(),
            runner: self.runner.clone(),
            wheel: self.wheel.clone(),
            island: self.island.clone(),
            audio: self.audio.clone(),
            cached_update: self.cached_update.clone(),
            cmd_tx: self.cmd_tx.clone(),
            egui_ctx: Mutex::new(crate::lock_or_recover(&self.egui_ctx).clone()),
        }
    }
}

impl RunnerListener for AppCore {
    fn on_island_update(&self, _state: &IslandStatePayload) {
        self.request_repaint();
    }
    fn on_island_visibility(&self, _visible: bool) {}
}

impl WheelDispatch for AppCore {
    fn dispatch_action(&self, action: RadialAction, files: Vec<String>) {
        self.dispatch_radial_action(action, files);
    }
    fn on_hover_change(&self, label: Option<&str>, direction: f64) {
        self.runner.watch_wheel(label, direction);
    }
    fn on_begin_watching(&self) {
        self.runner.begin_watching();
    }
    fn on_end_watching(&self) {
        self.runner.end_watching();
    }
    fn play_hover_sound(&self) {
        self.audio.play_hover_tick();
    }
}

impl IslandDispatch for AppCore {
    fn open_file(&self, path: String) {
        let _ = open::that(path);
    }
    fn reveal_files(&self, paths: Vec<String>) {
        let pbs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let _ = file_actions::reveal_in_explorer(&pbs);
    }
    fn cancel_job(&self, id: String) {
        self.runner.cancel_job(&id);
    }
    fn set_hover(&self, hovering: bool) {
        self.runner.set_hover_results(hovering);
    }
    fn get_accent_hex(&self) -> String {
        let cfg = crate::read_or_recover(&self.settings);
        Palette::from_settings(&cfg).accent_hex_str().to_string()
    }
}

// ---------------- System Tray ----------------

fn build_system_tray(core: &Arc<AppCore>) -> Option<TrayIcon> {
    let menu = Menu::new();
    let m_convert = MenuItem::with_id("convert", "Convert Files…", true, None);
    let m_tools = MenuItem::with_id("tools", "Open Tool for Files…", true, None);
    let m_batch = MenuItem::with_id("batch", "Open Batch Drop Window…", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let m_settings = MenuItem::with_id("settings", "Settings…", true, None);
    let m_about = MenuItem::with_id("about", "About PowerWheel RS", true, None);
    let m_logs = MenuItem::with_id("logs", "Show Logs & Diagnostics", true, None);
    let sep2 = PredefinedMenuItem::separator();
    let m_quit = MenuItem::with_id("quit", "Quit PowerWheel RS", true, None);

    let _ = menu.append_items(&[
        &m_convert, &m_tools, &m_batch, &sep1, &m_settings, &m_about, &m_logs, &sep2, &m_quit,
    ]);

    let icon_bytes = include_bytes!("../assets/tray.png");
    let img = image::load_from_memory(icon_bytes).ok()?.to_rgba8();
    let icon = tray_icon::Icon::from_rgba(img.to_vec(), img.width(), img.height()).ok()?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("PowerWheel RS — hold Shift while dragging files")
        .with_icon(icon)
        .build()
        .ok()?;

    let core_m = core.clone();
    std::thread::Builder::new()
        .name("powerwheel-tray-events".into())
        .spawn(move || {
            let menu_rx = MenuEvent::receiver();
            let tray_rx = TrayIconEvent::receiver();
            loop {
                while let Ok(ev) = menu_rx.try_recv() {
                    match ev.id.0.as_str() {
                        "convert" => core_m.send_cmd(AppCommand::PickFilesForWheel { advanced: false }),
                        "tools" => core_m.send_cmd(AppCommand::PickFilesForWheel { advanced: true }),
                        "batch" => core_m.send_cmd(AppCommand::OpenBatch(vec![])),
                        "settings" => core_m.send_cmd(AppCommand::OpenSettings(None)),
                        "about" => core_m.send_cmd(AppCommand::OpenSettings(Some("about".into()))),
                        "logs" => core_m.send_cmd(AppCommand::OpenLogs),
                        "quit" => core_m.send_cmd(AppCommand::Quit),
                        _ => {}
                    }
                }
                while let Ok(ev) = tray_rx.try_recv() {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        core_m.send_cmd(AppCommand::OpenBatch(vec![]));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        })
        .ok();

    Some(tray)
}

// ---------------- Main eframe Multi-Viewport Application ----------------

pub struct PowerWheelApp {
    core: Arc<AppCore>,
    cmd_rx: Receiver<AppCommand>,
    ipc_rx: Receiver<Vec<String>>,
    _tray: Option<TrayIcon>,
    batch_state: BatchUiState,
    settings_open: bool,
    settings_warmup_frames: u8,
    settings_state: SettingsUiState,
    tool_sessions: HashMap<String, ToolWindowSession>,
    root_hidden: bool,
    exiting: bool,
}

impl PowerWheelApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        rt: tokio::runtime::Handle,
        settings: Arc<RwLock<AppSettings>>,
        startup_args: Vec<String>,
        ipc_rx: Receiver<Vec<String>>,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        let pal = Palette::from_settings(&crate::read_or_recover(&settings));
        apply_palette(&cc.egui_ctx, &pal);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let core = AppCore::new(rt.clone(), settings.clone(), cmd_tx);
        core.set_egui_ctx(cc.egui_ctx.clone());

        let tray = build_system_tray(&core);
        crate::platform::drag_monitor::start_drag_monitor(settings.clone(), core.wheel.clone());
        crate::jump_list::register_jump_list();
        crate::platform::win32_util::apply_native_window_icon_by_title("PowerWheel RS");

        if crate::read_or_recover(&settings).auto_check_updates {
            let core_u = core.clone();
            let ch = crate::read_or_recover(&settings).update_channel;
            rt.spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let res = crate::updater::check_updates(env!("CARGO_PKG_VERSION"), ch).await;
                *crate::lock_or_recover(&core_u.cached_update) = Some(res);
                core_u.request_repaint();
            });
        }

        let mut app = Self {
            core,
            cmd_rx,
            ipc_rx,
            _tray: tray,
            batch_state: BatchUiState::default(),
            settings_open: false,
            settings_warmup_frames: 0,
            settings_state: SettingsUiState::default(),
            tool_sessions: HashMap::new(),
            root_hidden: false,
            exiting: false,
        };

        let start_bg = startup_args.iter().any(|a| a == "--background" || a == "--headless")
            || crate::read_or_recover(&settings).start_minimized_to_tray;
        if start_bg && startup_args.len() <= 1 {
            app.root_hidden = true;
            cc.egui_ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        app.handle_cli_args(startup_args);
        app
    }

    fn handle_cli_args(&mut self, argv: Vec<String>) {
        let wheel_tools = argv.iter().any(|a| a == "--wheel-tools");
        let wheel_convert = argv.iter().any(|a| a == "--wheel-convert");
        let batch_flag = argv.iter().any(|a| a == "--batch");
        let settings_flag = argv.iter().any(|a| a == "--settings");
        let tab_arg = argv.windows(2).find(|w| w[0] == "--tab").map(|w| w[1].clone());
        let raw_paths: Vec<PathBuf> = argv
            .iter()
            .skip(1)
            .filter(|a| !a.starts_with("--") && Some(*a) != tab_arg.as_ref())
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .collect();
        let files = crate::paths::expand_dropped_paths(&raw_paths, MAX_BATCH_FILES);

        if settings_flag {
            self.settings_state.tab = SettingsTab::from_str_opt(tab_arg.as_deref());
            if !self.settings_open {
                crate::platform::win32_util::apply_native_window_icon_by_title("PowerWheel Settings");
            }
            self.settings_open = true;
        } else if !files.is_empty() {
            if batch_flag || (!wheel_tools && !wheel_convert && raw_paths.iter().any(|p| p.is_dir())) {
                self.batch_state.add_files(files);
                self.show_batch_window();
            } else {
                self.core.wheel.present_picker(files, wheel_tools);
            }
        } else if argv.iter().any(|a| a == "--batch") {
            self.show_batch_window();
        }
    }

    fn show_batch_window(&mut self) {
        self.root_hidden = false;
        self.core.request_repaint();
    }

    fn process_commands(&mut self, ctx: &egui::Context) {
        while let Ok(args) = self.ipc_rx.try_recv() {
            self.handle_cli_args(args);
        }

        let mut cmds = Vec::new();
        while let Ok(c) = self.cmd_rx.try_recv() {
            cmds.push(c);
        }
        for cmd in cmds {
            match cmd {
                AppCommand::OpenBatch(files) => {
                    if !files.is_empty() {
                        self.batch_state.add_files(files);
                    }
                    self.root_hidden = false;
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
                }
                AppCommand::AddBatchFiles(files) => {
                    self.batch_state.add_files(files);
                }
                AppCommand::OpenSettings(tab) => {
                    if let Some(t) = tab {
                        self.settings_state.tab = SettingsTab::from_str_opt(Some(&t));
                    }
                    if !self.settings_open {
                        crate::platform::win32_util::apply_native_window_icon_by_title("PowerWheel Settings");
                    }
                    self.settings_open = true;
                    ctx.send_viewport_cmd_to(
                        ViewportId::from_hash_of("settings"),
                        ViewportCommand::Focus,
                    );
                }
                AppCommand::OpenTool { tool, files } => {
                    if tool == ToolID::MuteVideo {
                        let cfg = crate::read_or_recover(&self.core.settings).clone();
                        crate::ui::tools::video_tools::run_mute_video(&self.core, &cfg, &files);
                    } else if !files.is_empty() {
                        let id = Uuid::new_v4().to_string();
                        let title = format!("{} — PowerWheel RS", tool.title());
                        let session = ToolWindowSession::new(id.clone(), tool, files, &self.core);
                        self.tool_sessions.insert(id, session);
                        crate::platform::win32_util::apply_native_window_icon_by_title(&title);
                    }
                }
                AppCommand::PresentWheel { files, advanced } => {
                    self.core.wheel.present_picker(files, advanced);
                }
                AppCommand::PickFilesForWheel { advanced } => {
                    let core_c = self.core.clone();
                    std::thread::spawn(move || {
                        if let Some(picked) = rfd::FileDialog::new()
                            .set_title("Choose files for PowerWheel")
                            .pick_files()
                        {
                            let list: Vec<String> = picked
                                .into_iter()
                                .map(|p| p.to_string_lossy().to_string())
                                .collect();
                            core_c.send_cmd(AppCommand::PresentWheel {
                                files: list,
                                advanced,
                            });
                        }
                    });
                }
                AppCommand::OpenLogs => {
                    let cfg = crate::read_or_recover(&self.core.settings).clone();
                    let upd = self.core.cached_update.lock().ok().and_then(|g| g.clone());
                    let rep = crate::updater::write_diagnostic_report(
                        env!("CARGO_PKG_VERSION"),
                        &cfg,
                        upd.as_ref(),
                    );
                    let _ = file_actions::reveal_in_explorer(&[rep]);
                }
                AppCommand::Quit => {
                    self.core.runner.cancel_all();
                    self.exiting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for PowerWheelApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let pal = Palette::from_settings(&crate::read_or_recover(&self.core.settings));
        pal.bg.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.process_commands(&ctx);

        let pal = Palette::from_settings(&crate::read_or_recover(&self.core.settings));
        apply_palette(&ctx, &pal);
        crate::ui::theme::boost_scroll_wheel(&ctx);

        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting {
            let min_to_tray = crate::read_or_recover(&self.core.settings).minimize_to_tray_on_close;
            if min_to_tray {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                self.root_hidden = true;
            }
        }

        // Root viewport: Batch & Tools Workspace
        if !self.root_hidden {
            let close_btn = render_batch_window(ui, &self.core, &mut self.batch_state, &pal);
            if close_btn {
                let min_to_tray = crate::read_or_recover(&self.core.settings).minimize_to_tray_on_close;
                if min_to_tray {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                    self.root_hidden = true;
                } else {
                    self.core.runner.cancel_all();
                    self.exiting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }

        // Secondary viewport: Settings Window (warmed up 2 frames hidden to prevent Win32 white flash)
        if self.settings_open {
            let mut close_settings = false;
            let reveal_now = self.settings_warmup_frames >= 2;
            if !reveal_now {
                self.settings_warmup_frames = self.settings_warmup_frames.saturating_add(1);
                ctx.request_repaint();
            }
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("settings"),
                ViewportBuilder::default()
                    .with_title("PowerWheel Settings")
                    .with_inner_size([1080.0, 700.0])
                    .with_min_inner_size([680.0, 480.0])
                    .with_decorations(false)
                    .with_resizable(true)
                    .with_visible(reveal_now),
                |ui, class| {
                    if class == ViewportClass::EmbeddedWindow {
                        return;
                    }
                    let vctx = ui.ctx().clone();
                    apply_palette(&vctx, &pal);
                    crate::ui::theme::boost_scroll_wheel(&vctx);
                    if reveal_now && self.settings_warmup_frames == 2 {
                        self.settings_warmup_frames = 3;
                        vctx.send_viewport_cmd(ViewportCommand::Visible(true));
                        vctx.send_viewport_cmd(ViewportCommand::Focus);
                        crate::platform::win32_util::apply_native_window_icon_by_title("PowerWheel Settings");
                    }
                    if vctx.input(|i| i.viewport().close_requested()) {
                        close_settings = true;
                    }
                    if render_settings_window(ui, &self.core, &mut self.settings_state, &pal) {
                        close_settings = true;
                    }
                },
            );
            if close_settings {
                self.settings_open = false;
                self.settings_warmup_frames = 0;
            }
        }

        // Independent tool viewports for all 31 interactive tools
        let mut closed_tools = Vec::new();
        for (sid, session) in self.tool_sessions.iter_mut() {
            let vid = ViewportId::from_hash_of(format!("tool-{sid}"));
            let title = format!("{} — PowerWheel RS", session.tool.title());
            let size = ToolWindowSession::initial_size(session.tool);
            let mut close_this = false;
            ctx.show_viewport_immediate(
                vid,
                ViewportBuilder::default()
                    .with_title(title)
                    .with_inner_size(size)
                    .with_min_inner_size([560.0, 420.0])
                    .with_decorations(false)
                    .with_resizable(true),
                |ui, class| {
                    if class == ViewportClass::EmbeddedWindow {
                        return;
                    }
                    let vctx = ui.ctx().clone();
                    apply_palette(&vctx, &pal);
                    if vctx.input(|i| i.viewport().close_requested()) {
                        close_this = true;
                    }
                    if session.render(ui, &self.core, &pal) {
                        close_this = true;
                    }
                },
            );
            if close_this {
                closed_tools.push(sid.clone());
            }
        }
        for sid in closed_tools {
            self.tool_sessions.remove(&sid);
        }

        // Gentle poll cadence so tray/IPC events and background tasks wake promptly even when idle
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
}
