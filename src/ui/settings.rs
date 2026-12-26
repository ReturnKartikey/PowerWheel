use crate::app::AppCore;
use crate::engines::ffmpeg::{self, FFmpegHealth};
use crate::models::{FileFormat, RadialItem, ToolID};
use crate::platform::wheel_overlay::{
    apply_wheel_order, render_wheel_preview_rgba, wedge_index_at_size,
};
use crate::settings::{
    AppearanceMode, CompressionPreset, DragHotkeys, DragKeyBinding, DragTriggerMode,
    HardwareAccel, NotchSurface, OutputLocation, ProgressStyle, UpdateChannel, WheelStyle,
};
use crate::ui::icons::{paint_brand_hero_tile, paint_brand_mark, paint_icon, paint_kartikey_heart};
use crate::ui::theme::{font_medium, font_semibold, Palette};
use crate::ui::widgets::{
    accent_button, accent_button_icon, accent_segmented_tabs, badge_pill, card_frame,
    clickable_link, compact_button, custom_select, ease_out_cubic, ease_out_quint,
    rgba_to_texture, search_input, secondary_button, secondary_button_icon, segmented_toggle,
    titlebar, toggle_switch_labeled,
};
use egui::{
    Align, Align2, FontId, Layout, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, Ui, Vec2,
};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Appearance,
    Conversion,
    About,
}

impl SettingsTab {
    pub fn from_str_opt(s: Option<&str>) -> Self {
        match s.unwrap_or("general").to_lowercase().as_str() {
            "appearance" => Self::Appearance,
            "conversion" | "formats" => Self::Conversion,
            "about" => Self::About,
            _ => Self::General,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeySlot {
    Convert,
    Tools,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    Welcome,
    WhatsNew,
    Changelog,
    Feedback,
    Privacy,
    Licenses,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProgressIndicatorOption {
    Off,
    Card,
    Pill,
}

pub struct SettingsUiState {
    pub tab: SettingsTab,
    pub search: String,
    pub ffmpeg_health: Option<FFmpegHealth>,
    pub ffmpeg_downloading: Arc<Mutex<Option<(f64, String)>>>,
    pub ffmpeg_error: Arc<Mutex<Option<String>>>,
    pub update_checking: Arc<Mutex<bool>>,
    pub recording_hotkey: Option<HotkeySlot>,
    pub hotkey_error: Option<String>,
    pub running_apps: Vec<(String, String)>,
    pub show_running_picker: bool,
    pub custom_exe_input: String,
    pub wheel_preview_tex: Option<(String, TextureHandle)>,
    pub wheel_preview_hovered: Option<usize>,
    pub wheel_preview_cache: std::collections::HashMap<String, TextureHandle>,
    pub wheel_customize_formats: bool,
    pub modal: Option<ModalKind>,
    pub modal_opened_at: Option<std::time::Instant>,
    pub tab_changed_at: Option<std::time::Instant>,
    pub feedback_kind: u8,
    pub feedback_subject: String,
    pub feedback_body: String,
    pub feedback_include_meta: bool,
    pub feedback_copied: Option<std::time::Instant>,
    pub copied_debug: Option<std::time::Instant>,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            tab: SettingsTab::General,
            search: String::new(),
            ffmpeg_health: None,
            ffmpeg_downloading: Arc::new(Mutex::new(None)),
            ffmpeg_error: Arc::new(Mutex::new(None)),
            update_checking: Arc::new(Mutex::new(false)),
            recording_hotkey: None,
            hotkey_error: None,
            running_apps: vec![],
            show_running_picker: false,
            custom_exe_input: String::new(),
            wheel_preview_tex: None,
            wheel_preview_hovered: None,
            wheel_preview_cache: std::collections::HashMap::new(),
            wheel_customize_formats: true,
            modal: None,
            modal_opened_at: None,
            tab_changed_at: None,
            feedback_kind: 0,
            feedback_subject: String::new(),
            feedback_body: String::new(),
            feedback_include_meta: true,
            feedback_copied: None,
            copied_debug: None,
        }
    }
}

fn format_binding(b: &DragKeyBinding) -> String {
    let mut parts = Vec::new();
    if b.ctrl {
        parts.push("Ctrl");
    }
    if b.alt {
        parts.push("Alt");
    }
    if b.shift {
        parts.push("Shift");
    }
    if let Some(ref k) = b.key
        && !k.is_empty() {
            parts.push(k.as_str());
        }
    if parts.is_empty() {
        "Unassigned".into()
    } else {
        parts.join(" + ")
    }
}

pub fn render_settings_window(
    ui: &mut egui::Ui,
    core: &Arc<AppCore>,
    state: &mut SettingsUiState,
    p: &Palette,
) -> bool {
    let ctx = ui.ctx().clone();
    if state.ffmpeg_health.is_none() {
        let ff_path = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
        state.ffmpeg_health = Some(ffmpeg::check_health(&ff_path));
    }

    // Handle active hotkey recording (supports modifiers alone via Enter or modifier + key)
    if let Some(slot) = state.recording_hotkey {
        let captured = ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                return Some(None);
            }
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;
            if i.key_pressed(egui::Key::Enter) && (ctrl || shift || alt) {
                return Some(Some(DragKeyBinding {
                    ctrl,
                    shift,
                    alt,
                    key: None,
                    vk: None,
                }));
            }
            if ctrl || shift || alt {
                for key in [
                    egui::Key::Space, egui::Key::A, egui::Key::B, egui::Key::C, egui::Key::D,
                    egui::Key::E, egui::Key::F, egui::Key::G, egui::Key::H, egui::Key::I,
                    egui::Key::J, egui::Key::K, egui::Key::L, egui::Key::M, egui::Key::N,
                    egui::Key::O, egui::Key::P, egui::Key::Q, egui::Key::R, egui::Key::S,
                    egui::Key::T, egui::Key::U, egui::Key::V, egui::Key::W, egui::Key::X,
                    egui::Key::Y, egui::Key::Z, egui::Key::F1, egui::Key::F2, egui::Key::F3,
                    egui::Key::F4, egui::Key::F5, egui::Key::F6, egui::Key::F7, egui::Key::F8,
                    egui::Key::F9, egui::Key::F10, egui::Key::F11, egui::Key::F12,
                ] {
                    if i.key_pressed(key) {
                        let name = format!("{key:?}");
                        let vk = if key == egui::Key::Space {
                            Some(0x20)
                        } else if name.len() == 1 {
                            name.bytes().next().map(|b| b as u32)
                        } else { name.strip_prefix('F').and_then(|s| s.parse::<u32>().ok()).map(|n| 0x6F + n) };
                        return Some(Some(DragKeyBinding {
                            ctrl,
                            shift,
                            alt,
                            key: Some(name),
                            vk,
                        }));
                    }
                }
            }
            None
        });
        if let Some(res) = captured {
            if let Some(binding) = res {
                let mut cfg = crate::read_or_recover(&core.settings).clone();
                let other = match slot {
                    HotkeySlot::Convert => &cfg.drag_hotkeys.tools,
                    HotkeySlot::Tools => &cfg.drag_hotkeys.convert,
                };
                if *other == binding {
                    state.hotkey_error = Some("That shortcut is already assigned to the other wheel.".into());
                } else {
                    match slot {
                        HotkeySlot::Convert => cfg.drag_hotkeys.convert = binding,
                        HotkeySlot::Tools => cfg.drag_hotkeys.tools = binding,
                    }
                    state.hotkey_error = None;
                    let _ = core.save_settings(cfg);
                }
            }
            state.recording_hotkey = None;
        }
    }

    let mut close_req = false;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ui, |ui| {
            let (closed, _) = titlebar(
                ui,
                p,
                "PowerWheel Settings",
                None,
                |ui| {
                    search_input(ui, p, &mut state.search, "Search for settings", 260.0);
                },
                |_ui| {},
            );
            close_req = closed;

            let avail = ui.available_rect_before_wrap();
            let rail_w = 216.0;
            let rail_rect = Rect::from_min_max(avail.min, Pos2::new(avail.min.x + rail_w, avail.max.y));
            let content_rect = Rect::from_min_max(Pos2::new(rail_rect.max.x, avail.min.y), avail.max);

            // Seamless sidebar nav (no harsh vertical divider, matching screenshot-3 & screenshot-6)
            let mut rail_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rail_rect.shrink2(Vec2::new(14.0, 14.0)))
                    .layout(Layout::top_down(Align::LEFT)),
            );
            for (tab, label, icon) in [
                (SettingsTab::General, "General", "settings"),
                (SettingsTab::Appearance, "Appearance", "paintbrush"),
                (SettingsTab::Conversion, "Formats", "refresh"),
                (SettingsTab::About, "About", "info"),
            ] {
                let active = state.tab == tab;
                let (rect, resp) =
                    rail_ui.allocate_exact_size(Vec2::new(rail_ui.available_width(), 34.0), Sense::click());
                if active {
                    rail_ui.painter().rect_filled(rect, 7.0, p.card);
                    rail_ui.painter().rect_stroke(
                        rect,
                        7.0,
                        Stroke::new(1.0, p.border),
                        StrokeKind::Inside,
                    );
                    rail_ui.painter().rect_filled(
                        Rect::from_min_max(
                            Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                            Pos2::new(rect.left() + 4.5, rect.bottom() - 8.0),
                        ),
                        2.0,
                        p.accent,
                    );
                } else if resp.hovered() {
                    rail_ui.painter().rect_filled(rect, 7.0, p.surface_low);
                }
                paint_icon(
                    rail_ui.painter(),
                    Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(15.0)),
                    icon,
                    if active { p.accent_text } else { p.ink_muted },
                    1.5,
                );
                rail_ui.painter().text(
                    Pos2::new(rect.left() + 36.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    if active { font_medium(13.5) } else { FontId::proportional(13.5) },
                    if active { p.ink } else { p.ink_muted },
                );
                if resp.hovered() {
                    rail_ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    if state.tab != tab {
                        state.tab = tab;
                        state.tab_changed_at = Some(std::time::Instant::now());
                    }
                    state.search.clear();
                }
                rail_ui.add_space(2.0);
            }

            let rem = rail_ui.available_height();
            if rem > 96.0 {
                rail_ui.add_space(rem - 92.0);
            }
            for (lbl, icon, kind) in [
                ("Welcome to PowerWheel", "sparkles", ModalKind::Welcome),
                ("What's new", "megaphone", ModalKind::WhatsNew),
                ("Give feedback", "mail", ModalKind::Feedback),
            ] {
                let (lr, resp) = rail_ui.allocate_exact_size(Vec2::new(rail_ui.available_width(), 28.0), Sense::click());
                if resp.hovered() {
                    rail_ui.painter().rect_filled(lr, 6.0, p.surface_low);
                }
                paint_icon(
                    rail_ui.painter(),
                    Rect::from_center_size(Pos2::new(lr.left() + 14.0, lr.center().y), Vec2::splat(14.0)),
                    icon,
                    if resp.hovered() { p.ink } else { p.ink_muted },
                    1.4,
                );
                rail_ui.painter().text(
                    Pos2::new(lr.left() + 30.0, lr.center().y),
                    Align2::LEFT_CENTER,
                    lbl,
                    FontId::proportional(12.0),
                    if resp.hovered() { p.ink } else { p.ink_muted },
                );
                if resp.hovered() {
                    rail_ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    state.modal = Some(kind);
                    state.modal_opened_at = Some(std::time::Instant::now());
                }
                rail_ui.add_space(2.0);
            }

            // Exact original `ot-panel-enter` transition: 220ms cubic-bezier(0.2, 0, 0, 1)
            // opacity 0 -> 1 + translateY(8px -> 0) (respects reduce_motion)
            let reduce_motion = crate::read_or_recover(&core.settings).reduce_motion;
            let (tab_alpha, tab_y) = if reduce_motion {
                (1.0, 0.0)
            } else if let Some(ts) = state.tab_changed_at {
                let raw = (ts.elapsed().as_secs_f32() / 0.22).clamp(0.0, 1.0);
                if raw < 1.0 {
                    ctx.request_repaint();
                } else {
                    state.tab_changed_at = None;
                }
                let e = ease_out_quint(raw);
                (e, (1.0 - e) * 8.0)
            } else {
                (1.0, 0.0)
            };

            // Main scrollable tab body — flush to right window edge so scrollbar hugs the edge!
            let body_rect = Rect::from_min_max(
                Pos2::new(content_rect.left(), content_rect.top() + tab_y),
                Pos2::new(content_rect.right(), content_rect.bottom() + tab_y),
            );
            let mut body_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body_rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            if tab_alpha < 0.999 {
                body_ui.set_opacity(tab_alpha);
            }

            let query = state.search.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("settings_body_scroll")
                .auto_shrink([false, false])
                .show(&mut body_ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 28,
                            right: 28,
                            top: 22,
                            bottom: 28,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if !query.is_empty() {
                                render_search_results(ui, state, p, &query);
                                return;
                            }
                            match state.tab {
                                SettingsTab::General => render_general_tab(ui, core, state, p),
                                SettingsTab::Appearance => render_appearance_tab(ui, core, state, p),
                                SettingsTab::Conversion => render_formats_tab(ui, core, state, p),
                                SettingsTab::About => render_about_tab(ui, core, state, p),
                            }
                        });
                });
        });

    if let Some(kind) = state.modal {
        render_modal(&ctx, core, state, p, kind);
    }

    close_req
}

fn render_search_results(ui: &mut Ui, state: &mut SettingsUiState, p: &Palette, q: &str) {
    ui.label(egui::RichText::new("Search Results").font(font_semibold(22.0)).color(p.ink));
    ui.add_space(10.0);
    let entries: &[(&str, &str, SettingsTab, &str)] = &[
        ("Save converted files", "Output folder location (original, Downloads, Desktop, custom).", SettingsTab::General, "output folder path save"),
        ("Reveal results in File Explorer", "Highlight finished outputs in Explorer.", SettingsTab::General, "reveal explorer"),
        ("Delete original after conversion", "Send source files to Recycle Bin after success.", SettingsTab::General, "delete recycle bin"),
        ("Start automatically at login", "Launch silently in tray on Windows sign-in.", SettingsTab::General, "autostart login boot"),
        ("Drag modifiers & keybindings", "Customize Shift / Ctrl / Alt wheel triggers.", SettingsTab::General, "hotkey shortcut keybind shift ctrl alt"),
        ("Excluded applications", "Disable drag wheels inside specific .exe apps.", SettingsTab::General, "exclude ignore exe apps"),
        ("Explorer right-click menu", "Add PowerWheel RS submenu to files and folders.", SettingsTab::General, "context menu shell right click"),
        ("Theme", "Switch between System, Light, and Dark palettes.", SettingsTab::Appearance, "theme dark light system"),
        ("Sync with Windows accent color", "Match highlights to your Windows DWM accent.", SettingsTab::Appearance, "accent color windows"),
        ("Progress indicator", "Off, Corner status card, or Top-center animated pill.", SettingsTab::Appearance, "island pill card progress hud"),
        ("Wheel style & size", "Precision dial or Rounded petals, 280–560px.", SettingsTab::Appearance, "wheel style size petals dial"),
        ("Customize wheel items", "Pin, reorder, or hide formats and tools.", SettingsTab::Appearance, "pin reorder hide wheel items"),
        ("Wheel hover sound", "Subtle tick sound via rodio when hovering wedges.", SettingsTab::Appearance, "sound audio hover tick"),
        ("JPEG / HEIC / WebP quality", "Encoding quality slider from 30% to 100%.", SettingsTab::Conversion, "jpeg webp heic quality"),
        ("Compression profile", "Balanced detail vs Strong smallest-size preset.", SettingsTab::Conversion, "compression preset balanced strong"),
        ("Resize long edge to", "Constrain maximum edge resolution during compression (0 = keep original).", SettingsTab::Conversion, "resize max edge px compression"),
        ("PDF compression preset", "Target DPI for PDF raster optimization.", SettingsTab::Conversion, "pdf dpi compress"),
        ("Hardware acceleration", "Auto, CPU, NVENC, QSV, or AMF video encoding.", SettingsTab::Conversion, "hw accel gpu nvenc qsv amf"),
        ("FFmpeg local engine", "Auto-detect, browse, or one-click install FFmpeg.", SettingsTab::Conversion, "ffmpeg video audio download"),
        ("Reduce motion", "Minimize spring transitions on the radial wheel and progress island.", SettingsTab::Appearance, "motion animation reduce spring"),
        ("Release notes & changelog", "View version changelog and GitHub release notes.", SettingsTab::About, "release notes changelog version"),
        ("Windows Shell integration", "Explorer & Desktop drag-hook listener status.", SettingsTab::About, "shell integration status active"),
        ("Updates & diagnostics", "Stable/Beta channel, GitHub releases, debug logs.", SettingsTab::About, "update version beta logs report"),
    ];
    let mut count = 0;
    for &(title, desc, tab, kw) in entries {
        if title.to_lowercase().contains(q)
            || desc.to_lowercase().contains(q)
            || kw.contains(q)
        {
            count += 1;
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(title).size(13.5).color(p.ink));
                        ui.label(egui::RichText::new(desc).size(11.5).color(p.ink_muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_button(ui, p, "Open", true).clicked() {
                            state.tab = tab;
                            state.search.clear();
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }
    }
    if count == 0 {
        ui.label(egui::RichText::new("No matching settings found.").color(p.ink_muted));
    }
}

fn section_heading(ui: &mut Ui, p: &Palette, title: &str) {
    ui.add_space(16.0);
    ui.label(egui::RichText::new(title).font(font_medium(12.5)).color(p.ink_muted));
    ui.add_space(6.0);
}

fn setting_row(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    desc: &str,
    control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 220.0).max(200.0));
            ui.label(egui::RichText::new(title).font(font_medium(13.5)).color(p.ink));
            if !desc.is_empty() {
                ui.label(egui::RichText::new(desc).size(11.5).color(p.ink_muted));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            control(ui);
        });
    });
}

fn row_divider(ui: &mut Ui, p: &Palette) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(rect.left(), rect.center().y), Pos2::new(rect.right(), rect.center().y)],
        Stroke::new(1.0, p.border_subtle),
    );
    ui.add_space(6.0);
}

fn setting_row_icon(
    ui: &mut Ui,
    p: &Palette,
    icon: &str,
    title: &str,
    desc: &str,
    control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
        paint_icon(ui.painter(), ir, icon, p.ink_muted, 1.45);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 220.0).max(200.0));
            ui.label(egui::RichText::new(title).font(font_medium(13.5)).color(p.ink));
            if !desc.is_empty() {
                ui.label(egui::RichText::new(desc).size(11.5).color(p.ink_muted));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            control(ui);
        });
    });
}

fn render_hero_banner(ui: &mut Ui, state: &mut SettingsUiState, p: &Palette, is_about: bool) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let (tile_rect, _) = ui.allocate_exact_size(Vec2::new(172.0, 96.0), Sense::hover());
        paint_brand_hero_tile(ui.painter(), tile_rect, p.bg);
        ui.add_space(18.0);
        ui.vertical(|ui| {
            ui.add_space(14.0);
            if is_about {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("PowerWheel for Windows").size(16.0).color(p.ink));
                    badge_pill(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), p.surface_high, p.ink_muted);
                    badge_pill(ui, "Windows 11 x64", p.surface_high, p.ink_muted);
                    badge_pill(ui, "100% Pure Rust", p.accent_soft, p.accent_text);
                });
                ui.add_space(4.0);
            }
            ui.label(
                egui::RichText::new("100% local Windows 11 utility for instant file conversion, Explorer drag wheels, and 31 built-in media & PDF tools.")
                    .size(13.0)
                    .color(p.ink),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                if clickable_link(ui, p, "Documentation", font_medium(12.5)).clicked() {
                    let _ = open::that("https://powerwheel.pages.dev/docs/");
                }
                if clickable_link(ui, p, "GitHub repository", font_medium(12.5)).clicked() {
                    let _ = open::that("https://github.com/ReturnKartikey/PowerWheel");
                }
                if clickable_link(ui, p, "Report a bug", font_medium(12.5)).clicked() {
                    state.feedback_kind = 1;
                    state.modal = Some(ModalKind::Feedback);
                    state.modal_opened_at = Some(std::time::Instant::now());
                }
            });
        });
    });
    ui.add_space(8.0);
}

fn render_general_tab(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut SettingsUiState,
    p: &Palette,
) {
    ui.label(egui::RichText::new("General").font(font_semibold(26.0)).color(p.ink));
    ui.label(
        egui::RichText::new("A few thoughtful defaults. A smoother day.")
            .size(13.0)
            .color(p.ink_muted),
    );
    render_hero_banner(ui, state, p, false);

    let mut cfg = crate::read_or_recover(&core.settings).clone();
    let mut dirty = false;

    section_heading(ui, p, "Output");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row_icon(ui, p, "folder", "Save converted files", "", |ui| {
            let prev = cfg.output_location;
            if custom_select(
                ui,
                p,
                "set_out_loc",
                &mut cfg.output_location,
                &[
                    (OutputLocation::BesideOriginal, "Next to the original"),
                    (OutputLocation::Downloads, "Downloads"),
                    (OutputLocation::Desktop, "Desktop"),
                    (OutputLocation::Custom, "Custom folder"),
                ],
                182.0,
            ) && cfg.output_location != prev
            {
                if cfg.output_location == OutputLocation::Custom
                    && cfg.custom_output_dir.trim().is_empty()
                {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("Choose output folder")
                        .pick_folder()
                    {
                        cfg.custom_output_dir = dir.to_string_lossy().to_string();
                    } else {
                        cfg.output_location = prev;
                    }
                }
                dirty = true;
            }
        });
        if cfg.output_location == OutputLocation::Custom {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(&mut cfg.custom_output_dir).hint_text("Choose output folder…").desired_width(340.0)).changed() {
                    dirty = true;
                }
                if secondary_button(ui, p, "Browse…", true).clicked()
                    && let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        cfg.custom_output_dir = dir.to_string_lossy().to_string();
                        dirty = true;
                    }
            });
        }
        row_divider(ui, p);
        setting_row_icon(ui, p, "external-link", "Reveal results in File Explorer", "", |ui| {
            if toggle_switch_labeled(ui, p, &mut cfg.reveal_in_explorer).changed() {
                dirty = true;
            }
        });
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "trash",
            "Delete original after conversion",
            "Move the source file to the Windows Recycle Bin once conversion succeeds.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.delete_original_after_conversion).changed() {
                    dirty = true;
                }
            },
        );
    });

    section_heading(ui, p, "Startup & system tray behavior");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row_icon(
            ui,
            p,
            "power",
            "Start automatically at login",
            "Launches silently in the Windows background system tray when you sign in.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.launch_at_login).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "minus",
            "Start minimized to system tray",
            "Keep the main window hidden on launch so only the tray icon appears.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.start_minimized_to_tray).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "panel",
            "Close window to system tray",
            "Clicking the close button keeps PowerWheel active in the background tray instead of quitting.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.minimize_to_tray_on_close).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "mouse-pointer-click",
            "Enable Explorer / Desktop drag wheels",
            "Drag selected files while holding your modifier shortcut to pop open the radial wheel.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.enable_drag_wheels).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "layers",
            "Windows Explorer right-click menu",
            "Add PowerWheel RS Convert and Tools options when right-clicking files or folders.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.explorer_context_menu).changed() {
                    dirty = true;
                }
            },
        );
    });

    section_heading(ui, p, "Drag trigger & modifiers");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row_icon(
            ui,
            p,
            "mouse-pointer-click",
            "Trigger behavior",
            "Hold Shift / Shift + Alt while dragging, or just press once to keep the wheel open.",
            |ui| {
                let prev = cfg.drag_trigger_mode;
                segmented_toggle(
                    ui,
                    p,
                    &mut cfg.drag_trigger_mode,
                    &[(DragTriggerMode::Hold, "Hold"), (DragTriggerMode::Press, "Press to keep")],
                );
                if cfg.drag_trigger_mode != prev {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        for (slot, icon, title, desc, binding) in [
            (
                HotkeySlot::Convert,
                "arrow-left-right",
                "Conversion wheel",
                "Quick format targets while dragging",
                &cfg.drag_hotkeys.convert,
            ),
            (
                HotkeySlot::Tools,
                "sliders",
                "Tools wheel (31 tools)",
                "Media, PDF & subtitle editors while dragging",
                &cfg.drag_hotkeys.tools,
            ),
        ] {
            let recording = state.recording_hotkey == Some(slot);
            setting_row_icon(ui, p, icon, title, desc, |ui| {
                let btn_lbl = if recording { "Cancel" } else { "Change" };
                if secondary_button(ui, p, btn_lbl, true).clicked() {
                    state.hotkey_error = None;
                    state.recording_hotkey = if recording { None } else { Some(slot) };
                }
                ui.add_space(6.0);
                let kbd_text = if recording {
                    "Press keys… (Esc cancels)".into()
                } else {
                    format_binding(binding)
                };
                badge_pill(
                    ui,
                    &kbd_text,
                    if recording { p.accent_soft } else { p.surface_low },
                    if recording { p.accent_text } else { p.ink },
                );
            });
            row_divider(ui, p);
        }
        if let Some(ref err) = state.hotkey_error {
            ui.label(egui::RichText::new(err).size(11.5).color(p.error));
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            let hint = if cfg.drag_trigger_mode == DragTriggerMode::Press {
                "Press the shortcut once while dragging files to keep the wheel open until you drop or hit Esc."
            } else {
                "Click Change and press a modifier (Ctrl, Alt, Shift) or modifier + key combo. Hold it while dragging."
            };
            ui.label(egui::RichText::new(hint).size(11.5).color(p.ink_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if compact_button(ui, p, "Reset hotkeys", true).clicked() {
                    cfg.drag_hotkeys = DragHotkeys::default();
                    state.hotkey_error = None;
                    dirty = true;
                }
            });
        });
    });

    section_heading(ui, p, "Excluded applications");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            paint_icon(ui.painter(), ir, "shield", p.ink_muted, 1.5);
            ui.label(
                egui::RichText::new("Drag shortcuts stay off when a drag starts in these apps (e.g. CorelDRAW, Photoshop).")
                    .size(12.0)
                    .color(p.ink_muted),
            );
        });
        ui.add_space(6.0);
        let mut to_remove = None;
        for (k, v) in &cfg.excluded_applications {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(v).font(font_medium(12.5)).color(p.ink));
                ui.label(egui::RichText::new(k).size(11.0).monospace().color(p.ink_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if compact_button(ui, p, "Remove", true).clicked() {
                        to_remove = Some(k.clone());
                    }
                });
            });
            ui.add_space(2.0);
        }
        if let Some(k) = to_remove {
            cfg.excluded_applications.remove(&k);
            dirty = true;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if secondary_button(ui, p, "Browse .exe…", true).clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter("Application", &["exe"])
                    .pick_file()
                    && let Some(name) = f.file_name().map(|n| n.to_string_lossy().to_string()) {
                        let key = name.to_lowercase();
                        let label = f
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| name.clone());
                        cfg.excluded_applications.insert(key, label);
                        dirty = true;
                    }
            if secondary_button(ui, p, "Pick running app…", true).clicked() {
                state.running_apps = crate::platform::win32_util::list_running_apps();
                state.show_running_picker = !state.show_running_picker;
            }
            ui.add(egui::TextEdit::singleline(&mut state.custom_exe_input).hint_text("e.g. photoshop.exe").desired_width(150.0));
            if compact_button(ui, p, "Add", !state.custom_exe_input.trim().is_empty()).clicked() {
                let exe = state.custom_exe_input.trim().to_lowercase();
                if !exe.is_empty() {
                    cfg.excluded_applications.insert(exe.clone(), exe);
                    state.custom_exe_input.clear();
                    dirty = true;
                }
            }
        });
        if state.show_running_picker {
            ui.add_space(6.0);
            if state.running_apps.is_empty() {
                ui.label(egui::RichText::new("No other visible apps detected.").size(11.5).color(p.ink_muted));
            } else {
                ui.horizontal_wrapped(|ui| {
                    for (exe, title) in state.running_apps.iter().take(16) {
                        if compact_button(ui, p, &format!("+ {title}"), true).clicked() {
                            cfg.excluded_applications.insert(exe.clone(), title.clone());
                            state.show_running_picker = false;
                            dirty = true;
                        }
                    }
                });
            }
        }
    });

    if dirty {
        let _ = core.save_settings(cfg);
    }
}

fn render_appearance_tab(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut SettingsUiState,
    p: &Palette,
) {
    ui.label(egui::RichText::new("Appearance").font(font_semibold(26.0)).color(p.ink));
    ui.label(
        egui::RichText::new("Make your workspace feel like yours.")
            .size(13.0)
            .color(p.ink_muted),
    );
    ui.add_space(12.0);

    let mut cfg = crate::read_or_recover(&core.settings).clone();
    let mut dirty = false;

    section_heading(ui, p, "Theme & accent");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row(ui, p, "Theme", "Choose System, Light, or Dark appearance.", |ui| {
            let prev = cfg.appearance_mode;
            segmented_toggle(
                ui,
                p,
                &mut cfg.appearance_mode,
                &[
                    (AppearanceMode::System, "System"),
                    (AppearanceMode::Light, "Light"),
                    (AppearanceMode::Dark, "Dark"),
                ],
            );
            if cfg.appearance_mode != prev {
                dirty = true;
            }
        });
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "palette",
            "Sync with Windows accent color",
            "Match buttons, toggles, wheels, and highlights to your Windows personalization color.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.sync_windows_accent).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "panel",
            "Progress indicator",
            "Off, corner status card, or animated top-center pill.",
            |ui| {
                let mut cur = if !cfg.show_progress_island {
                    ProgressIndicatorOption::Off
                } else if cfg.progress_style == ProgressStyle::Card {
                    ProgressIndicatorOption::Card
                } else {
                    ProgressIndicatorOption::Pill
                };
                let prev = cur;
                segmented_toggle(
                    ui,
                    p,
                    &mut cur,
                    &[
                        (ProgressIndicatorOption::Off, "Off"),
                        (ProgressIndicatorOption::Card, "Corner card"),
                        (ProgressIndicatorOption::Pill, "Top pill"),
                    ],
                );
                if cur != prev {
                    match cur {
                        ProgressIndicatorOption::Off => cfg.show_progress_island = false,
                        ProgressIndicatorOption::Card => {
                            cfg.show_progress_island = true;
                            cfg.progress_style = ProgressStyle::Card;
                        }
                        ProgressIndicatorOption::Pill => {
                            cfg.show_progress_island = true;
                            cfg.progress_style = ProgressStyle::Pill;
                        }
                    }
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "droplet",
            "Island surface",
            "Solid matte obsidian or translucent glass notch material.",
            |ui| {
                let prev = cfg.notch_surface;
                segmented_toggle(
                    ui,
                    p,
                    &mut cfg.notch_surface,
                    &[(NotchSurface::Black, "Obsidian"), (NotchSurface::Glass, "Glass")],
                );
                if cfg.notch_surface != prev {
                    dirty = true;
                }
            },
        );
    });

    section_heading(ui, p, "Radial drag wheel");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 230.0).max(260.0));
                setting_row(ui, p, "Wheel style", "", |ui| {
                    let prev = cfg.wheel_style;
                    segmented_toggle(
                        ui,
                        p,
                        &mut cfg.wheel_style,
                        &[
                            (WheelStyle::PrecisionDial, "Precision dial"),
                            (WheelStyle::RoundedPetals, "Rounded petals"),
                        ],
                    );
                    if cfg.wheel_style != prev {
                        dirty = true;
                    }
                });
                row_divider(ui, p);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Wheel size").font(font_medium(13.5)).color(p.ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if cfg.wheel_size != 380 && compact_button(ui, p, "Reset", true).clicked() {
                            cfg.wheel_size = 380;
                            dirty = true;
                        }
                        let mut sz = cfg.wheel_size as i32;
                        if ui
                            .add(egui::Slider::new(&mut sz, 280..=560).suffix(" px"))
                            .changed()
                        {
                            cfg.wheel_size = sz as u32;
                            dirty = true;
                        }
                    });
                });
                row_divider(ui, p);
                setting_row(
                    ui,
                    p,
                    "Show hub hints & file count",
                    "Display active selection pill and release prompt inside the wheel.",
                    |ui| {
                        if toggle_switch_labeled(ui, p, &mut cfg.show_wheel_hints).changed() {
                            dirty = true;
                        }
                    },
                );
                row_divider(ui, p);
                setting_row(
                    ui,
                    p,
                    "Wheel hover sound",
                    "Play a subtle click sound when hovering over options inside the wheel.",
                    |ui| {
                        if toggle_switch_labeled(ui, p, &mut cfg.wheel_hover_sound).changed() {
                            dirty = true;
                        }
                    },
                );
                row_divider(ui, p);
                setting_row(
                    ui,
                    p,
                    "Reduce motion",
                    "Minimize spring transitions on the radial wheel and progress island.",
                    |ui| {
                        if toggle_switch_labeled(ui, p, &mut cfg.reduce_motion).changed() {
                            dirty = true;
                        }
                    },
                );
            });

            // Live interactive pure-Rust SVG wheel preview (real hover, sound, size & pin order!)
            let base_formats = [
                FileFormat::Webp,
                FileFormat::Png,
                FileFormat::Jpg,
                FileFormat::Pdf,
                FileFormat::Avif,
                FileFormat::Tiff,
            ];
            let visible_formats: Vec<FileFormat> = base_formats
                .iter()
                .copied()
                .filter(|f| !cfg.hidden_wheel_formats.iter().any(|h| h == f.key()))
                .collect();
            let ordered_formats = apply_wheel_order(
                if visible_formats.is_empty() {
                    vec![FileFormat::Webp]
                } else {
                    visible_formats
                },
                &cfg.pinned_wheel_formats,
                |f: &FileFormat| f.key(),
            );
            let sample: Vec<RadialItem> = ordered_formats
                .into_iter()
                .take(8)
                .map(RadialItem::from_format)
                .collect();

            // True 1:2 proportional scale reflecting the actual Wheel size (280px -> 140px, 380px -> 190px, 560px -> 280px)
            let display_sz = (cfg.wheel_size as f32 * 0.5).clamp(140.0, 280.0);

            ui.vertical_centered(|ui| {
                let (wheel_rect, wheel_resp) =
                    ui.allocate_exact_size(Vec2::splat(display_sz), Sense::click());

                // Hit-test cursor position against actual wheel geometry
                let new_hover = wheel_resp.hover_pos().and_then(|pos| {
                    let dx = (pos.x - wheel_rect.center().x) as f64;
                    let dy = (pos.y - wheel_rect.center().y) as f64;
                    wedge_index_at_size(dx, dy, sample.len(), display_sz as f64)
                });
                if new_hover != state.wheel_preview_hovered {
                    if new_hover.is_some() && cfg.wheel_hover_sound {
                        core.audio.play_hover_tick();
                    }
                    state.wheel_preview_hovered = new_hover;
                }
                if new_hover.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if wheel_resp.clicked() && cfg.wheel_hover_sound && new_hover.is_some() {
                    core.audio.play_hover_tick();
                }

                let active_idx = state
                    .wheel_preview_hovered
                    .filter(|&i| i < sample.len());
                let hub_label = active_idx
                    .and_then(|i| sample.get(i))
                    .map(|it| it.label.as_str())
                    .unwrap_or("Convert");

                let order_sig = sample
                    .iter()
                    .map(|it| it.id.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                let cache_key = format!(
                    "{:?}-{}-{}-{}-{:?}-{order_sig}",
                    cfg.wheel_style,
                    cfg.show_wheel_hints,
                    p.is_light,
                    p.accent_hex_str(),
                    active_idx,
                );
                let tex = if let Some(existing) = state.wheel_preview_cache.get(&cache_key) {
                    existing.clone()
                } else if let Some((rgba, w, h)) = render_wheel_preview_rgba(
                    &sample,
                    active_idx,
                    hub_label,
                    cfg.wheel_style,
                    cfg.show_wheel_hints,
                    p.is_light,
                    p.accent_hex_str(),
                    240,
                ) {
                    let t = rgba_to_texture(
                        ui.ctx(),
                        &format!("settings_wheel_prev_{}", state.wheel_preview_cache.len()),
                        &rgba,
                        w,
                        h,
                    );
                    if state.wheel_preview_cache.len() > 32 {
                        state.wheel_preview_cache.clear();
                    }
                    state.wheel_preview_cache.insert(cache_key, t.clone());
                    t
                } else {
                    return;
                };
                ui.painter().image(
                    tex.id(),
                    wheel_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                ui.add_space(4.0);
                let caption = if let Some(idx) = active_idx {
                    format!("Preview: {} · {} px", sample[idx].label, cfg.wheel_size)
                } else {
                    format!("Hover wheel to test · {} px", cfg.wheel_size)
                };
                ui.label(
                    egui::RichText::new(caption)
                        .size(11.0)
                        .color(if active_idx.is_some() { p.accent_text } else { p.ink_subtle }),
                );
            });
        });
    });

    section_heading(ui, p, "Customize wheel items");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        segmented_toggle(
            ui,
            p,
            &mut state.wheel_customize_formats,
            &[(true, "Formats"), (false, "Tools")],
        );
        ui.add_space(8.0);
        if state.wheel_customize_formats {
            ui.horizontal_wrapped(|ui| {
                for &fmt in &[
                    FileFormat::Jpg, FileFormat::Png, FileFormat::Webp, FileFormat::Avif,
                    FileFormat::Heic, FileFormat::Tiff, FileFormat::Bmp, FileFormat::Ico,
                    FileFormat::Pdf, FileFormat::Docx, FileFormat::Txt, FileFormat::Mp4,
                    FileFormat::Mp3, FileFormat::Wav, FileFormat::Flac, FileFormat::Gif,
                ] {
                    let key = fmt.key().to_string();
                    let hidden = cfg.hidden_wheel_formats.contains(&key);
                    let pinned = cfg.pinned_wheel_formats.contains(&key);
                    let text = if hidden {
                        format!("{} (hidden)", fmt.display_name())
                    } else if pinned {
                        format!("★ {}", fmt.display_name())
                    } else {
                        fmt.display_name().to_string()
                    };
                    if ui.selectable_label(pinned && !hidden, text).clicked() {
                        if hidden {
                            cfg.hidden_wheel_formats.retain(|h| h != &key);
                        } else if pinned {
                            cfg.pinned_wheel_formats.retain(|x| x != &key);
                            cfg.hidden_wheel_formats.push(key);
                        } else {
                            cfg.pinned_wheel_formats.push(key);
                        }
                        dirty = true;
                    }
                }
            });
            ui.label(
                egui::RichText::new("Click to cycle: Normal → ★ Pinned first → Hidden.")
                    .size(11.0)
                    .color(p.ink_subtle),
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                for &tool in ToolID::ALL {
                    let key = tool.key().to_string();
                    let hidden = cfg.hidden_wheel_tools.contains(&key);
                    let pinned = cfg.pinned_wheel_tools.contains(&key);
                    let text = if hidden {
                        format!("{} (hidden)", tool.title())
                    } else if pinned {
                        format!("★ {}", tool.title())
                    } else {
                        tool.title().to_string()
                    };
                    if ui.selectable_label(pinned && !hidden, text).clicked() {
                        if hidden {
                            cfg.hidden_wheel_tools.retain(|h| h != &key);
                        } else if pinned {
                            cfg.pinned_wheel_tools.retain(|x| x != &key);
                            cfg.hidden_wheel_tools.push(key);
                        } else {
                            cfg.pinned_wheel_tools.push(key);
                        }
                        dirty = true;
                    }
                }
            });
        }
    });

    if dirty {
        let _ = core.save_settings(cfg);
    }
}

fn render_formats_tab(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut SettingsUiState,
    p: &Palette,
) {
    ui.label(egui::RichText::new("Formats").font(font_semibold(26.0)).color(p.ink));
    ui.label(
        egui::RichText::new("Find the balance between detail and size.")
            .size(13.0)
            .color(p.ink_muted),
    );
    ui.add_space(12.0);

    let mut cfg = crate::read_or_recover(&core.settings).clone();
    let mut dirty = false;

    section_heading(ui, p, "Image & compression defaults");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Image quality").font(font_medium(13.5)).color(p.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut q = (cfg.jpeg_quality * 100.0).round() as i32;
                if q != 90 && compact_button(ui, p, "Reset", true).clicked() {
                    cfg.jpeg_quality = 0.90;
                    dirty = true;
                }
                if ui.add(egui::Slider::new(&mut q, 30..=100).suffix("%")).changed() {
                    cfg.jpeg_quality = q as f64 / 100.0;
                    dirty = true;
                }
            });
        });
        row_divider(ui, p);
        let profile_desc = match cfg.compression_preset {
            CompressionPreset::Balanced => "Balanced keeps crisp detail while trimming file size noticeably.",
            CompressionPreset::Strong => "Strong prioritizes smallest output size with subtle visual trade-offs.",
        };
        setting_row_icon(ui, p, "gauge", "Compression profile", profile_desc, |ui| {
            let prev = cfg.compression_preset;
            segmented_toggle(
                ui,
                p,
                &mut cfg.compression_preset,
                &[
                    (CompressionPreset::Balanced, "Balanced"),
                    (CompressionPreset::Strong, "Strong"),
                ],
            );
            if cfg.compression_preset != prev {
                dirty = true;
            }
        });
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "maximize",
            "Resize long edge to",
            "Constrain maximum edge resolution during compression (0 = keep original).",
            |ui| {
                ui.label(egui::RichText::new("px").size(11.5).monospace().color(p.ink_muted));
                let mut edge = cfg.compression_resize_long_edge;
                if ui
                    .add(
                        egui::DragValue::new(&mut edge)
                            .range(0..=16384)
                            .speed(10),
                    )
                    .changed()
                {
                    cfg.compression_resize_long_edge = edge;
                    dirty = true;
                }
            },
        );
    });

    section_heading(ui, p, "Metadata & PDF defaults");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row_icon(
            ui,
            p,
            "shield",
            "Preserve EXIF & GPS metadata",
            "Keep camera, date, and location tags when converting or compressing images.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.preserve_metadata).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "save",
            "PDF compression preset",
            "Target DPI used by Compress PDF.",
            |ui| {
                let prev = cfg.pdf_compression_dpi;
                segmented_toggle(
                    ui,
                    p,
                    &mut cfg.pdf_compression_dpi,
                    &[(72, "72 DPI"), (150, "150 DPI"), (300, "300 DPI")],
                );
                if cfg.pdf_compression_dpi != prev {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "cpu",
            "Hardware acceleration",
            "Use GPU video encoding when supported by your graphics driver.",
            |ui| {
                let prev = cfg.hw_accel;
                if custom_select(
                    ui,
                    p,
                    "set_hw_accel",
                    &mut cfg.hw_accel,
                    &[
                        (HardwareAccel::Auto, "Auto"),
                        (HardwareAccel::Cpu, "CPU (x264)"),
                        (HardwareAccel::Nvenc, "NVIDIA NVENC"),
                        (HardwareAccel::Qsv, "Intel QSV"),
                        (HardwareAccel::Amf, "AMD AMF"),
                    ],
                    148.0,
                ) && cfg.hw_accel != prev
                {
                    dirty = true;
                }
            },
        );
    });

    section_heading(ui, p, "FFmpeg local engine (Video & Audio)");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(health) = state.ffmpeg_health.clone() {
            ui.horizontal(|ui| {
                let (bg, fg, txt) = match health.status.as_str() {
                    "ready" => (p.success_bg, p.success, format!("Ready · v{}", health.version.as_deref().unwrap_or("?"))),
                    "broken" => (p.error_bg, p.error, "Broken".into()),
                    _ => (p.warning_bg, p.warning, "Not installed".into()),
                };
                badge_pill(ui, &txt, bg, fg);
                if health.status == "ready" {
                    ui.label(
                        egui::RichText::new(format!("{} encoders detected", health.encoders.len()))
                            .size(11.5)
                            .color(p.ink_muted),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_button(ui, p, "Re-check", true).clicked() {
                        state.ffmpeg_health = Some(ffmpeg::check_health(&cfg.ffmpeg_path));
                    }
                    if secondary_button(ui, p, "Browse ffmpeg.exe…", true).clicked()
                        && let Some(f) = rfd::FileDialog::new()
                            .add_filter("Executable", &["exe"])
                            .pick_file()
                        {
                            cfg.ffmpeg_path = f.to_string_lossy().to_string();
                            state.ffmpeg_health = Some(ffmpeg::check_health(&cfg.ffmpeg_path));
                            dirty = true;
                        }
                });
            });
            if let Some(ref path) = health.path {
                ui.label(egui::RichText::new(path).size(11.0).monospace().color(p.ink_subtle));
            }
        }
        ui.add_space(8.0);
        let dl_state = state.ffmpeg_downloading.lock().ok().and_then(|g| g.clone());
        if let Some((prog, msg)) = dl_state {
            ui.label(egui::RichText::new(msg).size(12.0).color(p.ink_muted));
            ui.add(egui::ProgressBar::new(prog as f32).fill(p.accent).show_percentage());
        } else if accent_button(ui, p, "Download / Install FFmpeg", true, 200.0).clicked() {
            let dl_arc = state.ffmpeg_downloading.clone();
            let err_arc = state.ffmpeg_error.clone();
            let core_c = core.clone();
            *crate::lock_or_recover(&dl_arc) = Some((0.02, "Starting download…".into()));
            *crate::lock_or_recover(&err_arc) = None;
            core.rt.spawn(async move {
                let dl_cb = dl_arc.clone();
                let res = ffmpeg::download_ffmpeg(move |prog, msg| {
                    *crate::lock_or_recover(&dl_cb) = Some((prog, msg.to_string()));
                })
                .await;
                match res {
                    Ok(path) => {
                        let mut c = crate::read_or_recover(&core_c.settings).clone();
                        c.ffmpeg_path = path.to_string_lossy().to_string();
                        let _ = core_c.save_settings(c);
                        *crate::lock_or_recover(&dl_arc) = None;
                    }
                    Err(e) => {
                        *crate::lock_or_recover(&err_arc) = Some(e);
                        *crate::lock_or_recover(&dl_arc) = None;
                    }
                }
            });
        }
        if let Some(err) = state.ffmpeg_error.lock().ok().and_then(|g| g.clone()) {
            ui.label(egui::RichText::new(err).size(11.5).color(p.error));
        }
        ui.add_space(4.0);
    });

    if dirty {
        let _ = core.save_settings(cfg);
    }
}

fn render_about_tab(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut SettingsUiState,
    p: &Palette,
) {
    ui.label(egui::RichText::new("About").font(font_semibold(26.0)).color(p.ink));
    ui.label(
        egui::RichText::new("Updates, diagnostics, and open-source info.")
            .size(13.0)
            .color(p.ink_muted),
    );
    render_hero_banner(ui, state, p, true);

    let mut cfg = crate::read_or_recover(&core.settings).clone();
    let mut dirty = false;

    section_heading(ui, p, "Updates");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let checking = *crate::lock_or_recover(&state.update_checking);
        let cached = core.cached_update.lock().ok().and_then(|g| g.clone());
        setting_row(
            ui,
            p,
            cached
                .as_ref()
                .and_then(|u| {
                    if u.update_available {
                        Some("Update available")
                    } else if u.checked {
                        Some("You're up to date")
                    } else {
                        None
                    }
                })
                .unwrap_or("Check GitHub releases"),
            cached
                .as_ref()
                .and_then(|u| u.latest_version.as_deref().or(u.error.as_deref()))
                .unwrap_or("Zero telemetry — checks only when requested."),
            |ui| {
                if accent_button(ui, p, if checking { "Checking…" } else { "Check for updates" }, !checking, 148.0).clicked() {
                    let flag = state.update_checking.clone();
                    let core_c = core.clone();
                    let ch = cfg.update_channel;
                    *crate::lock_or_recover(&flag) = true;
                    core.rt.spawn(async move {
                        let res = crate::updater::check_updates(env!("CARGO_PKG_VERSION"), ch).await;
                        *crate::lock_or_recover(&core_c.cached_update) = Some(res);
                        *crate::lock_or_recover(&flag) = false;
                        core_c.request_repaint();
                    });
                }
            },
        );
        row_divider(ui, p);
        setting_row(ui, p, "Update channel", "", |ui| {
            let prev = cfg.update_channel;
            segmented_toggle(
                ui,
                p,
                &mut cfg.update_channel,
                &[(UpdateChannel::Stable, "Stable"), (UpdateChannel::Beta, "Beta")],
            );
            if cfg.update_channel != prev {
                dirty = true;
            }
        });
        row_divider(ui, p);
        setting_row_icon(ui, p, "refresh", "Check for updates automatically", "Check GitHub Releases on startup and notify when a new version is published.", |ui| {
            if toggle_switch_labeled(ui, p, &mut cfg.auto_check_updates).changed() {
                dirty = true;
            }
        });
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "file-text",
            &format!("Release notes · v{}", env!("CARGO_PKG_VERSION")),
            "View full changelog and synced GitHub release notes.",
            |ui| {
                if secondary_button(ui, p, "View changelog", true).clicked() {
                    state.modal = Some(ModalKind::Changelog);
                }
            },
        );
    });

    section_heading(ui, p, "Runtime & engine");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(health) = state.ffmpeg_health.clone() {
            let desc = if health.status == "ready" {
                format!("Static local binary · Zero cloud uploads ({} encoders)", health.encoders.len())
            } else {
                "Required for video & audio tools — one-click local install".into()
            };
            setting_row_icon(ui, p, "cpu", "FFmpeg local engine", &desc, |ui| {
                if health.status == "ready" {
                    let ver = health.version.as_deref().unwrap_or("ready").split('-').next().unwrap_or("ready");
                    ui.label(egui::RichText::new(format!("{ver}-x64")).size(12.0).monospace().color(p.ink_muted));
                } else if secondary_button(ui, p, "Configure…", true).clicked() {
                    state.tab = SettingsTab::Conversion;
                }
            });
            row_divider(ui, p);
        }
        setting_row_icon(ui, p, "layers", "Windows Shell integration", "Explorer & Desktop drag-hook listener", |ui| {
            let active = cfg.enable_drag_wheels;
            ui.label(
                egui::RichText::new(if active { "Active" } else { "Paused" })
                    .font(font_medium(12.0))
                    .color(if active { p.success } else { p.ink_muted }),
            );
        });
        row_divider(ui, p);
        setting_row_icon(ui, p, "folder", "App data & logs", "%TEMP%\\PowerWheelRS-Diagnostics", |ui| {
            if secondary_button(ui, p, "Open folder", true).clicked() {
                let last = core.cached_update.lock().ok().and_then(|g| g.clone());
                let rep = crate::updater::write_diagnostic_report(env!("CARGO_PKG_VERSION"), &cfg, last.as_ref());
                let _ = crate::operations::file_actions::reveal_in_explorer(&[rep]);
            }
            if secondary_button(ui, p, "Copy debug info", true).clicked() {
                let info = format!(
                    "PowerWheel RS v{} ({}/{})\nRust edition 2024 · eframe 0.38.1 · wgpu 30\nScreen: {}\nFFmpeg: {:?}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                    crate::platform::win32_util::screen_summary(),
                    state.ffmpeg_health.as_ref().map(|h| h.status.as_str()).unwrap_or("unknown"),
                );
                let _ = crate::operations::file_actions::copy_text_to_clipboard(&info);
                state.copied_debug = Some(std::time::Instant::now());
            }
        });
        if let Some(ts) = state.copied_debug
            && ts.elapsed().as_secs_f32() < 2.5 {
                ui.label(egui::RichText::new("Copied debug info").size(11.0).color(p.success));
            }
    });

    section_heading(ui, p, "Privacy & License");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row_icon(
            ui,
            p,
            "shield",
            "Privacy Policy",
            "100% local processing. Zero file uploads, zero telemetry, and zero tracking.",
            |ui| {
                if secondary_button(ui, p, "View policy", true).clicked() {
                    state.modal = Some(ModalKind::Privacy);
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "scale",
            "Open-source license",
            "GNU GPL-3.0-only · Pure-Rust PowerWheel RS. Includes FFmpeg, Inter, Lucide & Rust crate notices.",
            |ui| {
                if secondary_button(ui, p, "View license", true).clicked() {
                    state.modal = Some(ModalKind::Licenses);
                }
            },
        );
    });

    ui.add_space(22.0);
    let fid = font_semibold(19.0);
    let left_g = ui.painter().layout_no_wrap("MADE WITH".into(), fid.clone(), p.ink_subtle);
    let right_g = ui.painter().layout_no_wrap("BY KARTIKEY".into(), fid.clone(), p.ink_subtle);
    let gap = 10.0;
    let heart_sz = Vec2::new(22.0, 20.0);
    let total_w = left_g.size().x + gap + heart_sz.x + gap + right_g.size().x;
    let (row_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    let mut x = row_r.center().x - total_w * 0.5;
    let cy = row_r.center().y;
    let muted = egui::Color32::from_rgba_unmultiplied(
        p.ink_subtle.r(),
        p.ink_subtle.g(),
        p.ink_subtle.b(),
        205,
    );
    ui.painter().text(Pos2::new(x, cy), Align2::LEFT_CENTER, "MADE WITH", fid.clone(), muted);
    x += left_g.size().x + gap;
    let h_rect = Rect::from_min_size(Pos2::new(x, cy - heart_sz.y * 0.5), heart_sz);
    paint_kartikey_heart(ui.painter(), h_rect);
    x += heart_sz.x + gap;
    ui.painter().text(Pos2::new(x, cy), Align2::LEFT_CENTER, "BY KARTIKEY", fid, muted);
    ui.add_space(10.0);

    if dirty {
        let _ = core.save_settings(cfg);
    }
}

fn render_modal(
    ctx: &egui::Context,
    core: &Arc<AppCore>,
    state: &mut SettingsUiState,
    p: &Palette,
    kind: ModalKind,
) {
    let cfg = crate::read_or_recover(&core.settings).clone();
    let reduce_motion = cfg.reduce_motion;
    if state.modal_opened_at.is_none() {
        state.modal_opened_at = Some(std::time::Instant::now());
    }
    let raw_t = if reduce_motion {
        1.0
    } else {
        let elapsed = state
            .modal_opened_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(1.0);
        let t = (elapsed / 0.18).clamp(0.0, 1.0);
        if t < 1.0 {
            ctx.request_repaint();
        }
        ease_out_cubic(t)
    };

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.modal = None;
        state.modal_opened_at = None;
        return;
    }

    let screen = ctx.content_rect();
    let scrim_alpha = (128.0 * raw_t).round() as u8;
    let mut close_clicked = false;

    // 1. Dimmed backdrop scrim (click outside modal to close)
    egui::Area::new(egui::Id::unique("settings_modal_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(scrim_alpha));
            if resp.clicked() {
                close_clicked = true;
            }
        });

    let (title, subtitle) = match kind {
        ModalKind::Welcome => (
            "Welcome to PowerWheel",
            "Fast local conversions & 31 media tools right from Explorer.",
        ),
        ModalKind::WhatsNew => (
            "What's new in PowerWheel",
            "Key highlights in this release",
        ),
        ModalKind::Changelog => (
            "Changelog · v2.0.0",
            "Synced with GitHub Releases · ReturnKartikey/PowerWheel",
        ),
        ModalKind::Feedback => (
            "Send Feedback",
            "Share ideas, bug reports, or questions directly with Kartikey",
        ),
        ModalKind::Privacy => (
            "Privacy Policy",
            "Your files stay on your PC — always.",
        ),
        ModalKind::Licenses => (
            "Open-source license",
            "GNU GPL-3.0-only & third-party component notices",
        ),
    };

    // Subtle upward slide + opacity fade matching CSS cubic-bezier(0.2, 0, 0, 1)
    let y_offset = (1.0 - raw_t) * 10.0;
    let modal_w = 500.0;

    egui::Area::new(egui::Id::unique("settings_modal_dialog"))
        .order(egui::Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, y_offset))
        .show(ctx, |ui| {
            ui.set_opacity(raw_t);
            egui::Frame::new()
                .fill(p.card)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 18],
                    blur: 40,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(140),
                })
                .inner_margin(egui::Margin::same(22))
                .show(ui, |ui| {
                    ui.set_width(modal_w - 44.0);

                    // Header: BrandLogo (34px) + Title + Subtitle + Close X
                    ui.horizontal(|ui| {
                        let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        paint_brand_mark(ui.painter(), logo_rect, p.accent);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(egui::RichText::new(title).font(font_semibold(16.0)).color(p.ink));
                            ui.label(egui::RichText::new(subtitle).size(11.5).color(p.ink_muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                            let (xr, xresp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                            if xresp.hovered() {
                                ui.painter().rect_filled(xr, 5.0, p.surface_high);
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(xr.center(), Vec2::splat(13.0)),
                                "close",
                                if xresp.hovered() { p.ink } else { p.ink_muted },
                                1.5,
                            );
                            if xresp.clicked() {
                                close_clicked = true;
                            }
                        });
                    });

                    ui.add_space(16.0);

                    match kind {
                        ModalKind::Welcome => {
                            for (label, key_txt) in [
                                ("Drag & Convert Wheel", format_binding(&cfg.drag_hotkeys.convert)),
                                ("31 Editors & Media Tools", format_binding(&cfg.drag_hotkeys.tools)),
                                ("Batch Drop Window", "Tray / Menu".to_string()),
                            ] {
                                egui::Frame::new()
                                    .fill(p.surface_low)
                                    .stroke(Stroke::new(1.0, p.border_subtle))
                                    .corner_radius(egui::CornerRadius::same(7))
                                    .inner_margin(egui::Margin::symmetric(14, 11))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new(label).font(font_medium(13.0)).color(p.ink));
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                egui::Frame::new()
                                                    .fill(p.card)
                                                    .stroke(Stroke::new(1.0, p.border))
                                                    .corner_radius(egui::CornerRadius::same(5))
                                                    .inner_margin(egui::Margin::symmetric(8, 3))
                                                    .show(ui, |ui| {
                                                        ui.label(egui::RichText::new(key_txt).size(11.0).monospace().color(p.ink));
                                                    });
                                            });
                                        });
                                    });
                                ui.add_space(8.0);
                            }
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new(
                                    "Start dragging any file(s) in Windows Explorer or on your Desktop, then hold your assigned shortcut to pop open a radial wheel around the cursor.",
                                )
                                .size(11.8)
                                .color(p.ink_muted),
                            );
                            ui.add_space(16.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, p, "Close", true).clicked() {
                                    close_clicked = true;
                                }
                                if accent_button(ui, p, "Open Batch Drop Window", true, 175.0).clicked() {
                                    core.send_cmd(crate::app::AppCommand::OpenBatch(vec![]));
                                    close_clicked = true;
                                }
                            });
                        }
                        ModalKind::WhatsNew => {
                            for (lead, desc) in [
                                ("Expanded Formats: ", "Convert .7z archives, Markdown, HTML, CSV, multi-size ICO icons, EPUB, ASS subtitles, and AAC/M4V/TS media locally."),
                                ("Custom & Resizable Wheel: ", "Resize the Explorer wheel (280–560px) and choose which formats, tools, and actions appear."),
                                ("Faster Organize PDF: ", "Instant pure-Rust hayro thumbnail rendering with direct reordering and PDF annotations."),
                                ("Windows Accent & Auto-Updates: ", "Optional Windows accent color sync and seamless Stable/Beta GitHub updates."),
                            ] {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.label(egui::RichText::new("•  ").color(p.ink_muted).size(13.0));
                                    ui.label(egui::RichText::new(lead).font(font_medium(12.8)).color(p.ink));
                                    ui.label(egui::RichText::new(desc).size(12.8).color(p.ink_muted));
                                });
                                ui.add_space(8.0);
                            }
                            ui.add_space(10.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, p, "Close", true).clicked() {
                                    close_clicked = true;
                                }
                                if accent_button(ui, p, "Check for Updates", true, 150.0).clicked() {
                                    state.tab = SettingsTab::About;
                                    state.tab_changed_at = Some(std::time::Instant::now());
                                    close_clicked = true;
                                }
                            });
                        }
                        ModalKind::Feedback => {
                            accent_segmented_tabs(
                                ui,
                                p,
                                &mut state.feedback_kind,
                                &[(0, "Suggestion"), (1, "Bug report"), (2, "Question")],
                            );
                            ui.add_space(12.0);
                            ui.label(egui::RichText::new("Subject").font(font_medium(12.0)).color(p.ink));
                            ui.add_space(3.0);
                            let hint = match state.feedback_kind {
                                1 => "What went wrong?",
                                2 => "How can we help?",
                                _ => "What would make PowerWheel better?",
                            };
                            egui::Frame::new()
                                .fill(p.surface_low)
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.feedback_subject)
                                            .frame(egui::Frame::NONE)
                                            .hint_text(egui::RichText::new(hint).color(p.ink_subtle).size(12.5))
                                            .desired_width(f32::INFINITY),
                                    );
                                });
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new("Message").font(font_medium(12.0)).color(p.ink));
                            ui.add_space(3.0);
                            egui::Frame::new()
                                .fill(p.surface_low)
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(
                                        egui::TextEdit::multiline(&mut state.feedback_body)
                                            .frame(egui::Frame::NONE)
                                            .hint_text(
                                                egui::RichText::new("Write your feedback or steps to reproduce…")
                                                    .color(p.ink_subtle)
                                                    .size(12.5),
                                            )
                                            .desired_rows(4)
                                            .desired_width(f32::INFINITY),
                                    );
                                });
                            ui.add_space(10.0);
                            // Orange accent checkbox matching original
                            ui.horizontal(|ui| {
                                let (cb_rect, cb_resp) =
                                    ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                if cb_resp.clicked() {
                                    state.feedback_include_meta = !state.feedback_include_meta;
                                }
                                if state.feedback_include_meta {
                                    ui.painter().rect_filled(cb_rect, 4.0, p.accent);
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(cb_rect.center(), Vec2::splat(11.0)),
                                        "check",
                                        p.on_accent,
                                        2.0,
                                    );
                                } else {
                                    ui.painter().rect_filled(cb_rect, 4.0, p.surface_low);
                                    ui.painter().rect_stroke(
                                        cb_rect,
                                        4.0,
                                        Stroke::new(1.0, p.border),
                                        StrokeKind::Inside,
                                    );
                                }
                                let lbl = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!(
                                            "Include debug info (PowerWheel v{}, PC specs, FFmpeg & recent logs)",
                                            env!("CARGO_PKG_VERSION")
                                        ))
                                        .size(11.8)
                                        .color(p.ink_muted),
                                    )
                                    .selectable(false)
                                    .sense(Sense::click()),
                                ).on_hover_cursor(egui::CursorIcon::PointingHand);
                                if lbl.clicked() {
                                    state.feedback_include_meta = !state.feedback_include_meta;
                                }
                            });
                            ui.add_space(14.0);
                            let has_text = !state.feedback_body.trim().is_empty()
                                || !state.feedback_subject.trim().is_empty();
                            let tag = match state.feedback_kind {
                                1 => "[Bug]",
                                2 => "[Question]",
                                _ => "[Feedback]",
                            };
                            let label = match state.feedback_kind {
                                1 => "bug",
                                2 => "question",
                                _ => "enhancement",
                            };
                            let debug_block = format!(
                                "PowerWheel RS v{} ({}/{}) · Screen: {} · FFmpeg: {:?}",
                                env!("CARGO_PKG_VERSION"),
                                std::env::consts::OS,
                                std::env::consts::ARCH,
                                crate::platform::win32_util::screen_summary(),
                                state.ffmpeg_health.as_ref().map(|h| h.status.as_str()).unwrap_or("unknown"),
                            );
                            let meta = if state.feedback_include_meta {
                                format!("\n\n---\n{debug_block}")
                            } else {
                                String::new()
                            };
                            let enc = |s: &str| {
                                s.replace('%', "%25")
                                    .replace('&', "%26")
                                    .replace('+', "%2B")
                                    .replace('#', "%23")
                                    .replace(' ', "%20")
                                    .replace('\n', "%0A")
                            };
                            let copied_ok = state
                                .feedback_copied
                                .map(|t| t.elapsed().as_secs_f32() < 1.8)
                                .unwrap_or(false);

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if accent_button_icon(ui, p, "send", "Open GitHub Issue", has_text, 152.0).clicked()
                                    && has_text
                                {
                                    let subj = state.feedback_subject.trim();
                                    let title_s = if subj.is_empty() { "PowerWheel Feedback" } else { subj };
                                    let body = format!("{}{meta}", state.feedback_body.trim());
                                    let url = format!(
                                        "https://github.com/ReturnKartikey/PowerWheel/issues/new?title={}&body={}&labels={}",
                                        enc(title_s),
                                        enc(&body),
                                        label
                                    );
                                    let _ = open::that(url);
                                    close_clicked = true;
                                }
                                if secondary_button_icon(ui, p, "mail", "Send Email", has_text).clicked()
                                    && has_text
                                {
                                    let subj = format!("{tag} {}", if state.feedback_subject.trim().is_empty() { "PowerWheel Feedback" } else { state.feedback_subject.trim() });
                                    let body = format!("{}{meta}", state.feedback_body.trim());
                                    let url = format!(
                                        "https://mail.google.com/mail/?view=cm&fs=1&to=returnkartikey%40gmail.com&su={}&body={}",
                                        enc(&subj),
                                        enc(&body)
                                    );
                                    let _ = open::that(url);
                                }
                                if secondary_button_icon(
                                    ui,
                                    p,
                                    if copied_ok { "check" } else { "copy" },
                                    if copied_ok { "Copied" } else { "Copy" },
                                    has_text,
                                )
                                .clicked()
                                    && has_text
                                {
                                    let subj = format!("{tag} {}", if state.feedback_subject.trim().is_empty() { "PowerWheel Feedback" } else { state.feedback_subject.trim() });
                                    let txt = format!("{subj}\n\n{}{meta}", state.feedback_body.trim());
                                    let _ = crate::operations::file_actions::copy_text_to_clipboard(&txt);
                                    state.feedback_copied = Some(std::time::Instant::now());
                                }
                            });
                        }
                        ModalKind::Changelog => {
                            let cached_notes = crate::lock_or_recover(&core.cached_update)
                                .clone()
                                .and_then(|u| u.release_notes);
                            egui::Frame::new()
                                .fill(p.surface_low)
                                .stroke(Stroke::new(1.0, p.border_subtle))
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(egui::Margin::same(14))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                                        let text = cached_notes.unwrap_or_else(|| {
                                            "PowerWheel RS v2.0.0 — Release Notes\n\n• 100% Pure Rust rewrite (Edition 2024, eframe 0.38.1, wgpu 30)\n• Native Windows Segoe UI Regular/SemiBold typography & Lucide 1.89 icons\n• Native Win11 DWM rounded corners & UpdateLayeredWindow overlays\n• Pure-Rust PDF Editor & Annotator (hayro + lopdf, zero PDF.js)\n• All 31 interactive media, image, audio & PDF tools\n• Branded NSIS installer & uninstaller (11.47 MB, zero WebView2)".into()
                                        });
                                        ui.label(egui::RichText::new(text).size(12.2).color(p.ink_muted));
                                    });
                                });
                            ui.add_space(14.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, p, "Close", true).clicked() {
                                    close_clicked = true;
                                }
                                if accent_button(ui, p, "Check for Updates", true, 150.0).clicked() {
                                    state.tab = SettingsTab::About;
                                    close_clicked = true;
                                }
                            });
                        }
                        ModalKind::Privacy => {
                            for (heading, body) in [
                                ("100% Local Processing", "All file conversions, PDF edits, audio/video jobs, and metadata inspections run locally on your Windows device. Files never leave your computer."),
                                ("Zero Telemetry or Tracking", "PowerWheel RS collects no analytics, usage metrics, crash uploads, or personal identifiers. Settings live strictly in %APPDATA%\\PowerWheelRS."),
                                ("Optional Network Requests", "Network access is only used when checking GitHub Releases for updates or downloading the optional local FFmpeg engine."),
                            ] {
                                egui::Frame::new()
                                    .fill(p.surface_low)
                                    .stroke(Stroke::new(1.0, p.border_subtle))
                                    .corner_radius(egui::CornerRadius::same(7))
                                    .inner_margin(egui::Margin::symmetric(14, 10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(egui::RichText::new(heading).font(font_medium(12.8)).color(p.ink));
                                        ui.label(egui::RichText::new(body).size(12.0).color(p.ink_muted));
                                    });
                                ui.add_space(8.0);
                            }
                            ui.add_space(8.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, p, "Close", true).clicked() {
                                    close_clicked = true;
                                }
                                if accent_button(ui, p, "Open Repository", true, 140.0).clicked() {
                                    let _ = open::that("https://github.com/ReturnKartikey/PowerWheel");
                                }
                            });
                        }
                        ModalKind::Licenses => {
                            for (heading, body) in [
                                ("PowerWheel RS for Windows", "Released under the GNU General Public License v3.0 only (GPL-3.0-only)."),
                                ("Core Engines & Frameworks", "eframe/egui, wgpu, resvg, hayro, lopdf, image, tokio, reqwest, rodio, tray-icon, rfd, windows-rs, FFmpeg (LGPL/GPL), Lucide Icons (ISC), and Inter fallback font (SIL OFL)."),
                            ] {
                                egui::Frame::new()
                                    .fill(p.surface_low)
                                    .stroke(Stroke::new(1.0, p.border_subtle))
                                    .corner_radius(egui::CornerRadius::same(7))
                                    .inner_margin(egui::Margin::symmetric(14, 10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(egui::RichText::new(heading).font(font_medium(12.8)).color(p.ink));
                                        ui.label(egui::RichText::new(body).size(12.0).color(p.ink_muted));
                                    });
                                ui.add_space(8.0);
                            }
                            ui.add_space(8.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, p, "Close", true).clicked() {
                                    close_clicked = true;
                                }
                                if accent_button(ui, p, "Open Repository", true, 140.0).clicked() {
                                    let _ = open::that("https://github.com/ReturnKartikey/PowerWheel");
                                }
                            });
                        }
                    }
                });
        });

    if close_clicked {
        state.modal = None;
        state.modal_opened_at = None;
    }
}
