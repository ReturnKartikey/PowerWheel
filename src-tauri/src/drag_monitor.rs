use crate::jobs::JobRunner;
use crate::models::{
    ConversionMatrix, FileActionId, FileFormat, RadialAction, RadialItem, ToolID,
    WheelPresentationPayload,
};
use crate::operations::file_actions;
use crate::paths::{file_name, validate_source_file, MAX_BATCH_FILES, MAX_INPUT_BYTES};
use crate::settings::AppSettings;
use crate::updater;
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn read_or_recover<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|e| e.into_inner())
}

/// Orders `items` so keys in `pinned` appear first (in exact pinned order),
/// followed by all remaining items in their original order.
pub fn apply_wheel_order<T, F>(items: Vec<T>, pinned: &[String], key_fn: F) -> Vec<T>
where
    F: Fn(&T) -> &str,
{
    if pinned.is_empty() || items.len() <= 1 {
        return items;
    }
    let mut out = Vec::with_capacity(items.len());
    let mut rem_opts: Vec<Option<T>> = items.into_iter().map(Some).collect();
    for pin in pinned {
        for slot in rem_opts.iter_mut() {
            if let Some(item) = slot.as_ref() {
                if key_fn(item) == pin.as_str() {
                    if let Some(taken) = slot.take() {
                        out.push(taken);
                    }
                    break;
                }
            }
        }
    }
    for slot in rem_opts {
        if let Some(item) = slot {
            out.push(item);
        }
    }
    out
}

pub const DEFAULT_WHEEL_SIZE: f64 = 380.0;

pub fn wedge_index_at_size(dx: f64, dy: f64, count: usize, wheel_size: f64) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let ratio = (wheel_size / DEFAULT_WHEEL_SIZE).max(0.5);
    let inner_r = 64.0 * ratio;
    let outer_r = 150.0 * ratio;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < inner_r || dist > outer_r + 26.0 * ratio {
        return None;
    }
    let slice = 2.0 * PI / (count as f64);
    // Screen coordinates: +x right, +y down. Top (12 o'clock) is atan2(-1, 0) = -PI/2.
    let mut angle = dy.atan2(dx) + PI / 2.0 + slice / 2.0;
    while angle < 0.0 {
        angle += 2.0 * PI;
    }
    while angle >= 2.0 * PI {
        angle -= 2.0 * PI;
    }
    let idx = (angle / slice).floor() as usize;
    Some(idx.min(count - 1))
}

#[derive(Clone)]
pub struct WheelController {
    app: AppHandle,
    #[allow(dead_code)]
    settings: Arc<RwLock<AppSettings>>,
    runner: JobRunner,
    state: Arc<Mutex<WheelState>>,
}

struct WheelState {
    visible: bool,
    interactive: bool,
    advanced: bool,
    present_gen: u64,
    files: Vec<String>,
    items: Vec<RadialItem>,
    highlighted: Option<usize>,
    empty_message: String,
    empty_detail: String,
    center_x: f64,
    center_y: f64,
    window_phys_x: i32,
    window_phys_y: i32,
    window_scale: f64,
    wheel_size: f64,
    presented_at: Instant,
}

impl WheelController {
    pub fn new(app: AppHandle, settings: Arc<RwLock<AppSettings>>, runner: JobRunner) -> Self {
        Self {
            app,
            settings,
            runner,
            state: Arc::new(Mutex::new(WheelState {
                visible: false,
                interactive: false,
                advanced: false,
                present_gen: 0,
                files: vec![],
                items: vec![],
                highlighted: None,
                empty_message: "No conversions available".into(),
                empty_detail: String::new(),
                center_x: DEFAULT_WHEEL_SIZE * 0.5,
                center_y: DEFAULT_WHEEL_SIZE * 0.5,
                window_phys_x: 0,
                window_phys_y: 0,
                window_scale: 1.0,
                wheel_size: DEFAULT_WHEEL_SIZE,
                presented_at: Instant::now(),
            })),
        }
    }

    pub fn snapshot(&self) -> WheelPresentationPayload {
        let s = lock_or_recover(&self.state);
        let title = if let Some(idx) = s.highlighted {
            s.items
                .get(idx)
                .map(|i| i.label.clone())
                .unwrap_or_else(|| default_hub_title(&s))
        } else {
            default_hub_title(&s)
        };
        WheelPresentationPayload {
            visible: s.visible,
            interactive: s.interactive,
            advanced: s.advanced,
            files: s.files.clone(),
            items: s.items.clone(),
            highlighted: s.highlighted,
            title,
            empty_message: s.empty_message.clone(),
            empty_detail: s.empty_detail.clone(),
            center_x: s.center_x,
            center_y: s.center_y,
            wheel_size: s.wheel_size.round() as u32,
        }
    }

    fn emit(&self) {
        let snap = self.snapshot();
        let _ = self.app.emit_to("wheel", "wheel:update", &snap);
    }

    pub fn is_visible(&self) -> bool {
        lock_or_recover(&self.state).visible
    }

    pub fn is_interactive(&self) -> bool {
        lock_or_recover(&self.state).interactive
    }

    pub fn present_generation(&self) -> u64 {
        lock_or_recover(&self.state).present_gen
    }

    pub fn can_auto_dismiss_on_blur(&self) -> bool {
        let s = lock_or_recover(&self.state);
        s.visible && s.interactive && s.presented_at.elapsed() >= Duration::from_millis(450)
    }

    pub fn present_drag(&self, files: Vec<String>, phys_x: i32, phys_y: i32, advanced: bool) {
        self.present_internal_physical(files, phys_x, phys_y, advanced, false);
    }

    pub fn present_picker(&self, files: Vec<String>, advanced: bool) {
        let (px, py) = cursor_physical_pos(&self.app);
        self.present_internal_physical(files, px, py, advanced, true);
    }

    fn present_internal_physical(
        &self,
        files: Vec<String>,
        phys_x: i32,
        phys_y: i32,
        advanced: bool,
        interactive: bool,
    ) {
        let cfg = read_or_recover(&self.settings).clone();
        let wheel_size = cfg.wheel_size.clamp(280, 560) as f64;
        let (wx, wy, scale) = clamp_wheel_origin_physical(&self.app, phys_x, phys_y, wheel_size);
        // Compute radial items outside the mutex so format detection never blocks hover/emit callers.
        let (items, empty_message, empty_detail) = compute_wheel_items(&files, advanced, &cfg);
        let empty = {
            let mut s = lock_or_recover(&self.state);
            s.present_gen = s.present_gen.wrapping_add(1);
            s.visible = true;
            s.interactive = interactive;
            s.advanced = advanced;
            s.files = files;
            s.highlighted = None;
            s.window_phys_x = wx;
            s.window_phys_y = wy;
            s.window_scale = scale;
            s.wheel_size = wheel_size;
            s.center_x = wheel_size * 0.5;
            s.center_y = wheel_size * 0.5;
            s.presented_at = Instant::now();
            s.items = items;
            s.empty_message = empty_message;
            s.empty_detail = empty_detail;
            if s.items.is_empty() && !s.files.is_empty() {
                s.visible = false;
                true
            } else {
                false
            }
        };

        if empty {
            if let Some(win) = self.app.get_webview_window("wheel") {
                let _ = win.hide();
            }
            self.emit();
            return;
        }

        self.runner.begin_watching();
        self.emit();
        if let Some(win) = self.app.get_webview_window("wheel") {
            let was_visible = win.is_visible().unwrap_or(false);
            let wheel_phys = (wheel_size * scale).round().max(1.0) as u32;
            let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(wx, wy)));
            let _ = win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(wheel_phys, wheel_phys)));
            #[cfg(windows)]
            configure_wheel_win32(&win, !interactive, scale, wheel_size);
            if !was_visible {
                std::thread::sleep(Duration::from_millis(12));
            }
            let _ = win.show();
            if interactive {
                let _ = win.set_focus();
            }
        }
    }

    pub fn update_modes(&self, advanced: bool) {
        let cfg = read_or_recover(&self.settings).clone();
        let files_opt = {
            let s = lock_or_recover(&self.state);
            if !s.visible || s.interactive || s.advanced == advanced {
                None
            } else {
                Some(s.files.clone())
            }
        };
        let Some(files) = files_opt else { return };
        let (items, empty_message, empty_detail) = compute_wheel_items(&files, advanced, &cfg);
        let (changed, should_hide) = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible || s.interactive || s.files != files {
                (false, false)
            } else {
                s.advanced = advanced;
                s.highlighted = None;
                s.items = items;
                s.empty_message = empty_message;
                s.empty_detail = empty_detail;
                let hide = s.items.is_empty() && !s.files.is_empty();
                if hide {
                    s.visible = false;
                }
                (true, hide)
            }
        };
        if should_hide {
            if let Some(win) = self.app.get_webview_window("wheel") {
                let _ = win.hide();
            }
        }
        if changed {
            self.emit();
        }
    }

    pub fn adopt_files(&self, paths: Vec<PathBuf>) {
        let clean: Vec<String> = paths
            .into_iter()
            .take(MAX_BATCH_FILES)
            .filter_map(|p| validate_source_file(&p, MAX_INPUT_BYTES).ok())
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        if clean.is_empty() {
            return;
        }
        let cfg = read_or_recover(&self.settings).clone();
        let mode_opt = {
            let s = lock_or_recover(&self.state);
            if !s.visible || s.files == clean {
                None
            } else {
                Some(s.advanced)
            }
        };
        let Some(advanced) = mode_opt else { return };
        let (items, empty_message, empty_detail) = compute_wheel_items(&clean, advanced, &cfg);
        let changed = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible || s.files == clean {
                false
            } else {
                s.files = clean;
                s.items = items;
                s.empty_message = empty_message;
                s.empty_detail = empty_detail;
                true
            }
        };
        if changed {
            self.emit();
        }
    }

    pub fn update_hover_screen_physical(&self, cur_x: i32, cur_y: i32) {
        let (changed, label, direction) = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible {
                return;
            }
            let half_phys = s.wheel_size * 0.5 * s.window_scale;
            let dx = (cur_x as f64 - (s.window_phys_x as f64 + half_phys)) / s.window_scale;
            let dy = (cur_y as f64 - (s.window_phys_y as f64 + half_phys)) / s.window_scale;
            apply_hover_delta(&mut s, dx, dy)
        };
        if changed {
            self.runner.watch_wheel(label.as_deref(), direction);
            self.emit();
        }
    }

    pub fn update_hover_local_pos(&self, local_x: f64, local_y: f64) {
        let (changed, label, direction) = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible {
                return;
            }
            let dx = local_x - s.center_x;
            let dy = local_y - s.center_y;
            apply_hover_delta(&mut s, dx, dy)
        };
        if changed {
            self.runner.watch_wheel(label.as_deref(), direction);
            self.emit();
        }
    }

    pub fn set_highlighted(&self, index: Option<usize>) {
        let (changed, label, direction) = {
            let mut s = lock_or_recover(&self.state);
            let valid = index.filter(|&i| i < s.items.len());
            if valid != s.highlighted {
                s.highlighted = valid;
                let lbl = valid.and_then(|i| s.items.get(i).map(|it| it.label.clone()));
                let dir = valid
                    .map(|i| ((i as f64) * 2.0 * PI / (s.items.len().max(1) as f64) - PI / 2.0).cos())
                    .unwrap_or(0.0);
                (true, lbl, dir)
            } else {
                (false, None, 0.0)
            }
        };
        if changed {
            self.runner.watch_wheel(label.as_deref(), direction);
            self.emit();
        }
    }

    pub fn trigger_drop(&self, paths: Vec<PathBuf>, local_x: f64, local_y: f64) {
        if !paths.is_empty() {
            self.adopt_files(paths);
        }
        self.update_hover_local_pos(local_x, local_y);
        let selected_idx = lock_or_recover(&self.state).highlighted;
        if let Some(idx) = selected_idx {
            self.select_index(idx);
        } else {
            self.hide();
        }
    }

    pub fn select_index(&self, idx: usize) {
        let (item, files) = {
            let s = lock_or_recover(&self.state);
            let Some(item) = s.items.get(idx).cloned() else {
                return;
            };
            (item, s.files.clone())
        };
        updater::log(&format!("wheel select {} on {} files", item.detail, files.len()));
        self.hide();
        self.dispatch_action(item.action, files);
    }

    pub fn dispatch_action(&self, action: RadialAction, files: Vec<String>) {
        match action {
            RadialAction::Convert { target } => {
                self.runner.convert_files(files, target);
            }
            RadialAction::Tool { tool } => {
                if tool == ToolID::MuteVideo {
                    let cfg = read_or_recover(&self.settings).clone();
                    for raw in files {
                        let src = PathBuf::from(&raw);
                        let ext = src
                            .extension()
                            .and_then(|e| e.to_str())
                            .filter(|e| !e.is_empty())
                            .unwrap_or("mp4");
                        let out_dir = cfg.output_location.resolve_dir(&src, &cfg.custom_output_dir);
                        let base = crate::paths::stripped_base_name(&file_name(&src));
                        let dest = crate::paths::unique_url(
                            &out_dir,
                            &base,
                            "muted",
                            ext,
                            &std::collections::HashSet::new(),
                        );
                        let detail = file_name(&src);
                        let ff = cfg.ffmpeg_path.clone();
                        self.runner.enqueue(
                            "Muting",
                            &detail,
                            "volume-x",
                            Box::new(move |cancel, on_prog| {
                                let staged = crate::paths::StagedOutput::new(&dest)?;
                                crate::operations::video_ops::mute_video(
                                    &src,
                                    &staged.stage_path,
                                    &ff,
                                    cancel,
                                    on_prog,
                                )?;
                                on_prog(1.0);
                                Ok(vec![staged.publish()?])
                            }),
                        );
                    }
                } else {
                    crate::open_tool_window(&self.app, tool, files);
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
                            Box::new(move |_, on_prog| {
                                let out = file_actions::duplicate_files(&paths)?;
                                on_prog(1.0);
                                Ok(out)
                            }),
                        );
                    }
                    FileActionId::Hash => {
                        let _ = self.app.emit("hash:loading", files.len());
                        self.runner.enqueue(
                            "SHA-256",
                            &format!("{} file(s)", paths.len()),
                            "hash",
                            Box::new(move |_, on_prog| {
                                let report = file_actions::hash_report(&paths)?;
                                file_actions::copy_text_to_clipboard(&report)?;
                                on_prog(1.0);
                                Ok(vec![])
                            }),
                        );
                    }
                    FileActionId::Extract => {
                        let cfg = read_or_recover(&self.settings).clone();
                        for src in paths {
                            let base = crate::paths::stripped_base_name(&file_name(&src));
                            let out_dir = cfg.output_location.resolve_dir(&src, &cfg.custom_output_dir);
                            let dest_dir = crate::paths::unique_directory(&out_dir, &base);
                            let detail = file_name(&src);
                            self.runner.enqueue(
                                "Extracting",
                                &detail,
                                "folder-open",
                                Box::new(move |_, on_prog| {
                                    let out = crate::engines::archive_engine::extract_archive(&src, &dest_dir)?;
                                    on_prog(1.0);
                                    Ok(vec![out])
                                }),
                            );
                        }
                    }
                    FileActionId::Zip => {
                        let cfg = read_or_recover(&self.settings).clone();
                        if let Some(first) = paths.first() {
                            let out_dir = cfg.output_location.resolve_dir(first, &cfg.custom_output_dir);
                            let base = if paths.len() == 1 {
                                crate::paths::stripped_base_name(&file_name(first))
                            } else {
                                "archive".into()
                            };
                            let dest = crate::paths::unique_url(
                                &out_dir,
                                &base,
                                if paths.len() == 1 { "" } else { "bundle" },
                                "zip",
                                &std::collections::HashSet::new(),
                            );
                            let detail = if paths.len() == 1 {
                                file_name(first)
                            } else {
                                format!("{} items", paths.len())
                            };
                            self.runner.enqueue(
                                "Zipping",
                                &detail,
                                "archive",
                                Box::new(move |_, on_prog| {
                                    let out = crate::engines::archive_engine::create_zip_from_paths(&paths, &dest)?;
                                    on_prog(1.0);
                                    Ok(vec![out])
                                }),
                            );
                        }
                    }
                    FileActionId::SevenZ | FileActionId::TarGz => {
                        let cfg = read_or_recover(&self.settings).clone();
                        let (ext, label) = if fa == FileActionId::SevenZ {
                            ("7z", "7Z")
                        } else {
                            ("tar.gz", "TAR.GZ")
                        };
                        if let Some(first) = paths.first() {
                            let out_dir = cfg.output_location.resolve_dir(first, &cfg.custom_output_dir);
                            let base = if paths.len() == 1 {
                                crate::paths::stripped_base_name(&file_name(first))
                            } else {
                                "archive".into()
                            };
                            let dest = crate::paths::unique_url(
                                &out_dir,
                                &base,
                                if paths.len() == 1 { "" } else { "bundle" },
                                ext,
                                &std::collections::HashSet::new(),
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
                                Box::new(move |_, on_prog| {
                                    let out = if fa == FileActionId::SevenZ {
                                        crate::engines::archive_engine::create_sevenz_from_paths(&paths, &dest)?
                                    } else {
                                        crate::engines::archive_engine::create_targz_from_paths(&paths, &dest)?
                                    };
                                    on_prog(1.0);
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

    pub fn commit_or_hide_after_release(&self, expected_gen: u64) {
        let (visible, interactive, highlighted) = {
            let s = lock_or_recover(&self.state);
            if s.present_gen != expected_gen {
                return;
            }
            (s.visible, s.interactive, s.highlighted)
        };
        if !visible || interactive {
            return;
        }
        if let Some(idx) = highlighted {
            self.select_index(idx);
        } else {
            self.hide();
        }
    }

    pub fn hide(&self) {
        {
            let mut s = lock_or_recover(&self.state);
            if !s.visible {
                return;
            }
            s.visible = false;
            s.interactive = false;
            s.highlighted = None;
            s.present_gen = s.present_gen.wrapping_add(1);
        }
        if let Some(win) = self.app.get_webview_window("wheel") {
            let _ = win.hide();
        }
        self.runner.end_watching();
        self.emit();
    }
}

fn apply_hover_delta(s: &mut WheelState, dx: f64, dy: f64) -> (bool, Option<String>, f64) {
    let next = wedge_index_at_size(dx, dy, s.items.len(), s.wheel_size);
    if next != s.highlighted {
        s.highlighted = next;
        let lbl = next.and_then(|i| s.items.get(i).map(|it| it.label.clone()));
        let dir = next
            .map(|i| {
                let count = s.items.len().max(1) as f64;
                ((i as f64) * 2.0 * PI / count - PI / 2.0).cos()
            })
            .unwrap_or(0.0);
        (true, lbl, dir)
    } else {
        (false, None, 0.0)
    }
}

fn default_hub_title(s: &WheelState) -> String {
    if s.items.len() == 1 {
        s.items[0].label.clone()
    } else if s.advanced {
        "TOOLS".into()
    } else {
        "CONVERT".into()
    }
}

fn item_pin_key(item: &RadialItem) -> &str {
    match &item.action {
        RadialAction::Convert { target } => target.key(),
        RadialAction::Tool { tool } => tool.key(),
        RadialAction::FileAction { action } => action.key(),
    }
}

fn compute_wheel_items(
    files: &[String],
    advanced: bool,
    cfg: &AppSettings,
) -> (Vec<RadialItem>, String, String) {
    let count = files.len();
    if count == 0 {
        let empty_msg = if advanced {
            "Drop here for tools"
        } else {
            "Drop here to convert"
        };
        return (
            Vec::new(),
            empty_msg.into(),
            "Move the files over the wheel".into(),
        );
    }
    let empty_detail = if count == 1 {
        file_name(std::path::Path::new(&files[0]))
    } else {
        format!("{count} files")
    };

    let all_archives = count > 0
        && files.iter().all(|p| {
            FileFormat::detect(std::path::Path::new(p))
                .map(|f| f.category() == crate::models::FormatCategory::Archive)
                .unwrap_or(false)
        });

    let formats: Vec<FileFormat> = files
        .iter()
        .filter_map(|p| FileFormat::detect(std::path::Path::new(p)))
        .collect();
    if formats.len() != count {
        // Fallback so unsupported/arbitrary files still get archive creation options.
        let fallback_items: Vec<RadialItem> = [
            FileActionId::Zip,
            FileActionId::SevenZ,
            FileActionId::TarGz,
        ]
        .into_iter()
        .map(RadialItem::from_file_action)
        .collect();
        return (fallback_items, "No conversions available".into(), empty_detail);
    }

    if advanced {
        let items: Vec<RadialItem> = ToolID::available_for(&formats)
            .into_iter()
            .filter(|t| !cfg.hidden_wheel_tools.iter().any(|h| h == t.key()))
            .map(RadialItem::from_tool)
            .collect();
        let ordered = apply_wheel_order(items, &cfg.pinned_wheel_tools, item_pin_key);
        return (ordered, "No tools enabled for this selection".into(), empty_detail);
    }

    let has_pdf = formats.iter().any(|f| *f == FileFormat::Pdf);
    let has_image = formats
        .iter()
        .any(|f| f.category() == crate::models::FormatCategory::Image);
    let only_images_and_pdfs = has_pdf
        && has_image
        && formats
            .iter()
            .all(|f| *f == FileFormat::Pdf || f.category() == crate::models::FormatCategory::Image);

    let mut items = Vec::new();
    if all_archives {
        items.push(RadialItem::from_file_action(FileActionId::Extract));
    }
    if formats.iter().all(|f| *f == FileFormat::Pdf) {
        for t in [ToolID::AnnotatePDF, ToolID::MergePDF, ToolID::OrganizePDF, ToolID::SplitPDF] {
            if t.applies_to(&formats) && !cfg.hidden_wheel_tools.iter().any(|h| h == t.key()) {
                items.push(RadialItem::from_tool(t));
            }
        }
    } else if only_images_and_pdfs
        && !cfg.hidden_wheel_tools.iter().any(|h| h == ToolID::MergePDF.key())
    {
        items.push(RadialItem::from_tool(ToolID::MergePDF));
    }
    for target in ConversionMatrix::common_targets(&formats) {
        if !cfg.hidden_wheel_formats.iter().any(|h| h == target.key()) {
            items.push(RadialItem::from_format(target));
        }
    }
    if items.is_empty() {
        // Mixed/no-shared-target selections still get archive creation options.
        for a in [FileActionId::Zip, FileActionId::SevenZ, FileActionId::TarGz] {
            items.push(RadialItem::from_file_action(a));
        }
    }
    let mut combined_pins = Vec::with_capacity(cfg.pinned_wheel_tools.len() + cfg.pinned_wheel_formats.len());
    combined_pins.extend(cfg.pinned_wheel_tools.iter().cloned());
    combined_pins.extend(cfg.pinned_wheel_formats.iter().cloned());
    let ordered = apply_wheel_order(items, &combined_pins, item_pin_key);
    let empty_msg = if count > 1 {
        "No shared conversion for these files"
    } else {
        "No conversions enabled or available"
    };
    (ordered, empty_msg.into(), empty_detail)
}

fn cursor_physical_pos(app: &AppHandle) -> (i32, i32) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            return (pt.x, pt.y);
        }
    }
    if let Ok(Some(mon)) = app.primary_monitor() {
        let pos = mon.position();
        let size = mon.size();
        return (pos.x + (size.width as i32) / 2, pos.y + (size.height as i32) / 2);
    }
    (400, 400)
}

fn clamp_wheel_origin_physical(app: &AppHandle, cx: i32, cy: i32, wheel_size: f64) -> (i32, i32, f64) {
    if let Ok(monitors) = app.available_monitors() {
        for mon in &monitors {
            let pos = mon.position();
            let size = mon.size();
            let max_x = pos.x + size.width as i32;
            let max_y = pos.y + size.height as i32;
            if cx >= pos.x && cy >= pos.y && cx < max_x && cy < max_y {
                let scale = mon.scale_factor().max(0.5);
                let wheel_phys = (wheel_size * scale).round() as i32;
                let pad = (8.0 * scale).round() as i32;
                let half = wheel_phys / 2;
                let bound_max_x = (max_x - wheel_phys - pad).max(pos.x + pad);
                let bound_max_y = (max_y - wheel_phys - pad).max(pos.y + pad);
                return (
                    (cx - half).clamp(pos.x + pad, bound_max_x),
                    (cy - half).clamp(pos.y + pad, bound_max_y),
                    scale,
                );
            }
        }
    }
    if let Some(win) = app.get_webview_window("wheel") {
        if let Ok(Some(mon)) = win.primary_monitor() {
            let scale = mon.scale_factor().max(0.5);
            let pos = mon.position();
            let size = mon.size();
            let wheel_phys = (wheel_size * scale).round() as i32;
            let pad = (8.0 * scale).round() as i32;
            let half = wheel_phys / 2;
            let max_x = (pos.x + size.width as i32 - wheel_phys - pad).max(pos.x + pad);
            let max_y = (pos.y + size.height as i32 - wheel_phys - pad).max(pos.y + pad);
            return (
                (cx - half).clamp(pos.x + pad, max_x),
                (cy - half).clamp(pos.y + pad, max_y),
                scale,
            );
        }
    }
    let half = (wheel_size * 0.5).round() as i32;
    (cx - half, cy - half, 1.0)
}

#[cfg(windows)]
fn configure_wheel_win32(win: &tauri::WebviewWindow, hollow_center: bool, scale: f64, wheel_size: f64) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateEllipticRgn, DeleteObject, SetWindowRgn, RGN_DIFF};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    let Ok(raw_hwnd) = win.hwnd() else { return };
    let hwnd = HWND(raw_hwnd.0);
    let ratio = (wheel_size / DEFAULT_WHEEL_SIZE).max(0.5);
    let w = (wheel_size * scale).round() as i32;
    let cx = w / 2;
    let outer_r = (188.0 * ratio * scale).round() as i32;
    let inner_r = (52.0 * ratio * scale).round() as i32;

    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_ex = if hollow_center {
            ex | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize)
        } else {
            (ex & !(WS_EX_NOACTIVATE.0 as isize)) | (WS_EX_TOOLWINDOW.0 as isize)
        };
        SetWindowRgn(hwnd, None, false);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);

        if hollow_center {
            let outer = CreateEllipticRgn(cx - outer_r, cx - outer_r, cx + outer_r, cx + outer_r);
            let inner = CreateEllipticRgn(cx - inner_r, cx - inner_r, cx + inner_r, cx + inner_r);
            let ring = CreateEllipticRgn(0, 0, 1, 1);
            CombineRgn(Some(ring), Some(outer), Some(inner), RGN_DIFF);
            let _ = DeleteObject(outer.into());
            let _ = DeleteObject(inner.into());
            SetWindowRgn(hwnd, Some(ring), true);
        } else {
            SetWindowRgn(hwnd, None, true);
        }
    }
}

#[cfg(windows)]
pub fn configure_island_win32(win: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    if let Ok(raw) = win.hwnd() {
        let hwnd = HWND(raw.0);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                ex | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize),
            );
        }
    }
}

#[cfg(windows)]
pub fn is_excluded_exe(exe_path_lower: &str, excluded: &BTreeMap<String, String>) -> bool {
    let fname = std::path::Path::new(exe_path_lower)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    excluded.keys().any(|k| {
        let kl = k.to_lowercase();
        kl == exe_path_lower || kl == fname
    })
}

/// Starts the Win32 global drag/modifier monitor on Windows.
pub fn start_drag_monitor(_app: AppHandle, settings: Arc<RwLock<AppSettings>>, wheel: WheelController) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        crate::updater::log_info("drag", "started Explorer/Desktop drag monitor thread");
        use std::time::{Duration, Instant};
        use windows::Win32::Foundation::{HWND, MAX_PATH, POINT};
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_MENU, VK_RBUTTON, VK_SHIFT,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
            GetWindowThreadProcessId, SM_SWAPBUTTON,
        };

        let held = |vk: i32| -> bool { unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 } };

        let mut mouse_down = false;
        let mut handled = false;
        let mut press_in_explorer = false;
        let mut press_excluded = false;
        let mut press_hwnd: isize = 0;
        let mut press_is_desktop = false;
        let mut press_origin = POINT::default();
        let mut press_time = Instant::now();
        let mut cached_files: Option<Vec<String>> = None;
        let mut lookup_in_flight = false;
        let mut lookup_gen: u64 = 0;
        let mut prev_trigger_down = false;
        let mut latched_mode: Option<bool> = None;
        let mut pending_press_mode: Option<bool> = None;

        // Cached settings snapshots refreshed via non-blocking try_read so settings writes
        // can never stall the drag monitor polling loop.
        let mut cached_enabled = read_or_recover(&settings).enable_drag_wheels;
        let mut cached_trigger_mode = read_or_recover(&settings).drag_trigger_mode;
        let mut cached_hotkeys = read_or_recover(&settings).drag_hotkeys.clone();
        let mut cached_excluded = read_or_recover(&settings).excluded_applications.clone();

        let (sel_tx, sel_rx) = std::sync::mpsc::channel::<(u64, Vec<String>)>();

        loop {
            let sleep_ms = if wheel.is_visible() {
                8
            } else if mouse_down {
                16
            } else {
                33
            };
            std::thread::sleep(Duration::from_millis(sleep_ms));

            while let Ok((resp_gen, found)) = sel_rx.try_recv() {
                if resp_gen == lookup_gen {
                    lookup_in_flight = false;
                    cached_files = Some(found);
                }
            }

            if let Ok(cfg) = settings.try_read() {
                cached_enabled = cfg.enable_drag_wheels;
                cached_trigger_mode = cfg.drag_trigger_mode;
                cached_hotkeys = cfg.drag_hotkeys.clone();
                cached_excluded = cfg.excluded_applications.clone();
            }

            if !cached_enabled {
                if wheel.is_visible() && !wheel.is_interactive() {
                    wheel.hide();
                }
                mouse_down = false;
                continue;
            }

            let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
            let primary_btn = if swapped { VK_RBUTTON.0 as i32 } else { VK_LBUTTON.0 as i32 };
            let btn_pressed = held(primary_btn);

            if !btn_pressed {
                if mouse_down {
                    mouse_down = false;
                    handled = false;
                    cached_files = None;
                    lookup_in_flight = false;
                    prev_trigger_down = false;
                    latched_mode = None;
                    pending_press_mode = None;
                    lookup_gen = lookup_gen.wrapping_add(1);
                    if wheel.is_visible() && !wheel.is_interactive() {
                        let wheel_clone = wheel.clone();
                        let expected_gen = wheel.present_generation();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(140));
                            wheel_clone.commit_or_hide_after_release(expected_gen);
                        });
                    }
                }
                continue;
            }

            if !mouse_down {
                mouse_down = true;
                handled = false;
                cached_files = None;
                lookup_in_flight = false;
                prev_trigger_down = false;
                latched_mode = None;
                pending_press_mode = None;
                lookup_gen = lookup_gen.wrapping_add(1);
                press_time = Instant::now();
                unsafe {
                    let _ = GetCursorPos(&mut press_origin);
                }
                let fg = unsafe { GetForegroundWindow() };
                press_hwnd = fg.0 as isize;
                let mut cls_buf = [0u16; 256];
                let cls_len = unsafe { GetClassNameW(fg, &mut cls_buf) } as usize;
                let cls_name = String::from_utf16_lossy(&cls_buf[..cls_len]);
                use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
                let has_defview = unsafe {
                    FindWindowExW(Some(fg), None, windows::core::w!("SHELLDLL_DefView"), None)
                        .map(|h| !h.0.is_null())
                        .unwrap_or(false)
                };
                press_is_desktop = cls_name == "Progman" || (cls_name == "WorkerW" && has_defview);
                press_in_explorer =
                    press_is_desktop || matches!(cls_name.as_str(), "CabinetWClass" | "ExploreWClass");

                // Check excluded app using cached snapshot (lock-free)
                let mut pid = 0u32;
                unsafe {
                    GetWindowThreadProcessId(fg, Some(&mut pid));
                }
                press_excluded = false;
                if pid != 0 && !cached_excluded.is_empty() {
                    if let Ok(proc_handle) =
                        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
                    {
                        let mut exe_buf = [0u16; MAX_PATH as usize];
                        let mut len = exe_buf.len() as u32;
                        if unsafe {
                            QueryFullProcessImageNameW(
                                proc_handle,
                                PROCESS_NAME_WIN32,
                                windows::core::PWSTR(exe_buf.as_mut_ptr()),
                                &mut len,
                            )
                        }
                        .is_ok()
                        {
                            let exe_lower =
                                String::from_utf16_lossy(&exe_buf[..len as usize]).to_lowercase();
                            press_excluded = is_excluded_exe(&exe_lower, &cached_excluded);
                        }
                        let _ = unsafe { windows::Win32::Foundation::CloseHandle(proc_handle) };
                    }
                }
            }

            if press_excluded || handled {
                continue;
            }

            if held(VK_ESCAPE.0 as i32) {
                handled = true;
                pending_press_mode = None;
                if wheel.is_visible() && !wheel.is_interactive() {
                    wheel.hide();
                    latched_mode = None;
                }
                continue;
            }

            let shift = held(VK_SHIFT.0 as i32);
            let ctrl = held(VK_CONTROL.0 as i32);
            let alt = held(VK_MENU.0 as i32);

            let hotkeys = &cached_hotkeys;
            let score_binding = |b: &crate::settings::DragKeyBinding| -> Option<u8> {
                if !b.has_any_trigger() {
                    return None;
                }
                if b.ctrl && !ctrl {
                    return None;
                }
                if b.shift && !shift {
                    return None;
                }
                if b.alt && !alt {
                    return None;
                }
                if let Some(vk) = b.vk {
                    if !held(vk as i32) {
                        return None;
                    }
                }
                let exact_bonus = if b.ctrl == ctrl && b.shift == shift && b.alt == alt { 10 } else { 0 };
                Some(exact_bonus + b.specificity())
            };

            let mut matched_mode: Option<bool> = None; // false = convert, true = tools
            let mut best_score: u8 = 0;
            for (binding, adv) in [
                (&hotkeys.convert, false),
                (&hotkeys.tools, true),
            ] {
                if let Some(sc) = score_binding(binding) {
                    if sc > best_score {
                        best_score = sc;
                        matched_mode = Some(adv);
                    }
                }
            }

            let advanced_mode = matched_mode.unwrap_or(false);
            let any_trigger = matched_mode.is_some();

            let mut cur = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut cur);
            }
            let dist = (((cur.x - press_origin.x).pow(2) + (cur.y - press_origin.y).pow(2)) as f64).sqrt();

            if wheel.is_visible() && !wheel.is_interactive() {
                let was_down = prev_trigger_down;
                prev_trigger_down = any_trigger;
                match cached_trigger_mode {
                    crate::settings::DragTriggerMode::Hold => {
                        if !any_trigger {
                            wheel.hide();
                            latched_mode = None;
                            continue;
                        }
                        latched_mode = matched_mode;
                        wheel.update_modes(advanced_mode);
                        wheel.update_hover_screen_physical(cur.x, cur.y);
                    }
                    crate::settings::DragTriggerMode::Press => {
                        if any_trigger {
                            if !was_down && matched_mode == latched_mode {
                                // Fresh press of the active mode toggles the wheel closed.
                                wheel.hide();
                                latched_mode = None;
                                continue;
                            }
                            if matched_mode != latched_mode {
                                latched_mode = matched_mode;
                                wheel.update_modes(advanced_mode);
                            }
                        }
                        wheel.update_hover_screen_physical(cur.x, cur.y);
                    }
                }
                continue;
            }

            let wants_open = if cached_trigger_mode == crate::settings::DragTriggerMode::Press {
                if any_trigger {
                    pending_press_mode = matched_mode;
                }
                pending_press_mode
            } else {
                pending_press_mode = None;
                matched_mode
            };

            if press_in_explorer && wants_open.is_some() && dist >= 22.0 && press_time.elapsed() >= Duration::from_millis(160) {
                if cached_files.is_none() && !lookup_in_flight {
                    lookup_in_flight = true;
                    let tx = sel_tx.clone();
                    let hwnd_val = press_hwnd;
                    let is_desk = press_is_desktop;
                    let my_gen = lookup_gen;
                    std::thread::spawn(move || {
                        let paths = query_explorer_selection(HWND(hwnd_val as *mut _), is_desk);
                        let _ = tx.send((my_gen, paths));
                    });
                }

                if let Some(ref files) = cached_files {
                    if !files.is_empty() {
                        let open_mode = wants_open.unwrap_or(false);
                        latched_mode = Some(open_mode);
                        pending_press_mode = None;
                        wheel.present_drag(
                            files.clone(),
                            cur.x,
                            cur.y,
                            open_mode,
                        );
                    }
                }
            }
            prev_trigger_down = any_trigger;
        }
    });
}

#[cfg(windows)]
fn query_explorer_selection(
    hwnd: windows::Win32::Foundation::HWND,
    is_desktop: bool,
) -> Vec<String> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IServiceProvider, CLSCTX_LOCAL_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        IShellBrowser, IShellWindows, ShellWindows, SVGIO_SELECTION, SWC_DESKTOP, SWFO_NEEDDISPATCH,
    };

    // Simple safe fallback using Win32 Shell COM on an STA thread
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> Option<Vec<String>> {
            let sw: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
            if is_desktop {
                let mut hwnd_out = 0i32;
                let mut loc = windows::Win32::System::Variant::VARIANT::from(0i32);
                let mut root = windows::Win32::System::Variant::VARIANT::default();
                let disp = sw
                    .FindWindowSW(&mut loc, &mut root, SWC_DESKTOP, &mut hwnd_out, SWFO_NEEDDISPATCH)
                    .ok()?;
                let sp: IServiceProvider = windows::core::Interface::cast(&disp).ok()?;
                let browser: IShellBrowser = sp
                    .QueryService(&windows::Win32::UI::Shell::SID_STopLevelBrowser)
                    .ok()?;
                let view = browser.QueryActiveShellView().ok()?;
                let items: windows::Win32::UI::Shell::IShellItemArray = view.GetItemObject(SVGIO_SELECTION).ok()?;
                return extract_shell_item_array(&items);
            }

            let count = sw.Count().ok()?;
            let mut fallback_items: Option<Vec<String>> = None;
            for i in 0..count {
                let idx = windows::Win32::System::Variant::VARIANT::from(i);
                let Ok(disp) = sw.Item(&idx) else { continue };
                let Ok(sp): Result<IServiceProvider, _> = windows::core::Interface::cast(&disp) else { continue };
                let Ok(browser): Result<IShellBrowser, _> =
                    sp.QueryService(&windows::Win32::UI::Shell::SID_STopLevelBrowser) else { continue };
                let Ok(win_hwnd) = browser.GetWindow() else { continue };
                // Match top-level Explorer window or Windows 11 ShellTabWindowClass child tab
                let parent_match = win_hwnd == hwnd
                    || windows::Win32::UI::WindowsAndMessaging::GetAncestor(
                        win_hwnd,
                        windows::Win32::UI::WindowsAndMessaging::GA_ROOT,
                    ) == hwnd;
                if parent_match {
                    let Ok(view) = browser.QueryActiveShellView() else { continue };
                    let Ok(items): Result<windows::Win32::UI::Shell::IShellItemArray, _> =
                        view.GetItemObject(SVGIO_SELECTION) else { continue };
                    let extracted = extract_shell_item_array(&items);
                    let tab_visible = windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(win_hwnd).as_bool()
                        && view
                            .GetWindow()
                            .map(|vh| windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(vh).as_bool())
                            .unwrap_or(true);
                    if tab_visible {
                        return extracted;
                    }
                    if fallback_items.is_none() {
                        fallback_items = extracted;
                    }
                }
            }
            fallback_items
        })();
        CoUninitialize();
        result.unwrap_or_default()
    }
}

#[cfg(windows)]
unsafe fn extract_shell_item_array(items: &windows::Win32::UI::Shell::IShellItemArray) -> Option<Vec<String>> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::SIGDN_FILESYSPATH;
    unsafe {
        let count = items.GetCount().ok()?;
        let mut out = Vec::new();
        for i in 0..count.min(MAX_BATCH_FILES as u32) {
            let Ok(item) = items.GetItemAt(i) else { continue };
            let Ok(pwstr) = item.GetDisplayName(SIGDN_FILESYSPATH) else { continue };
            let path_str = pwstr.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pwstr.0 as _));
            let p = PathBuf::from(&path_str);
            if p.is_file() {
                out.push(path_str);
            }
        }
        Some(out)
    }
}
