
mod about;
mod appearance;
mod formats;
mod general;
mod modals;

use about::render_about_tab;
use appearance::render_appearance_tab;
use formats::render_formats_tab;
use general::render_general_tab;
use modals::render_modal;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_tab_parses_aliases() {
        assert_eq!(SettingsTab::from_str_opt(None), SettingsTab::General);
        assert_eq!(SettingsTab::from_str_opt(Some("appearance")), SettingsTab::Appearance);
        assert_eq!(SettingsTab::from_str_opt(Some("formats")), SettingsTab::Conversion);
        assert_eq!(SettingsTab::from_str_opt(Some("conversion")), SettingsTab::Conversion);
        assert_eq!(SettingsTab::from_str_opt(Some("about")), SettingsTab::About);
        assert_eq!(SettingsTab::from_str_opt(Some("unknown")), SettingsTab::General);
    }

    #[test]
    fn multi_token_search_matches_any_order() {
        let title = "Wheel style & size";
        let desc = "Precision dial or Rounded petals, 280–560px.";
        let kw = "wheel style size petals dial";
        assert!(matches_search_query("size wheel", title, desc, kw));
        assert!(matches_search_query("petals 280", title, desc, kw));
        assert!(matches_search_query("  WHEEL   DIAL  ", title, desc, kw));
        assert!(!matches_search_query("wheel ffmpeg", title, desc, kw));
        assert!(matches_search_query("", title, desc, kw));
    }

    #[test]
    fn filtered_entries_cover_common_queries_and_empty() {
        assert!(!filter_search_entries("size wheel").is_empty());
        assert_eq!(filter_search_entries("size wheel")[0].section, "Radial drag wheel");
        assert!(!filter_search_entries("recycle delete").is_empty());
        assert!(filter_search_entries("zzzz-nonexistent").is_empty());
    }
}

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
    rgba_to_texture, search_input_with_id, secondary_button, secondary_button_icon, segmented_toggle,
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

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Conversion => "Formats",
            Self::About => "About",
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
pub(super) enum ProgressIndicatorOption {
    Off,
    Card,
    Pill,
}

pub struct SettingsUiState {
    pub tab: SettingsTab,
    pub search: String,
    pub search_selected: usize,
    pub highlight_section: Option<(&'static str, std::time::Instant)>,
    pub scroll_to_section: Option<&'static str>,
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
            search_selected: 0,
            highlight_section: None,
            scroll_to_section: None,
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

pub(super) fn format_binding(b: &DragKeyBinding) -> String {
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

    // Keyboard shortcut: Ctrl+K or Ctrl+F focuses the search box (unless recording a hotkey / in modal)
    let search_id = egui::Id::unique("settings_search_input");
    let mut request_search_focus = false;
    if state.recording_hotkey.is_none() && state.modal.is_none() {
        let focus_combo = ctx.input(|i| {
            i.modifiers.ctrl
                && (i.key_pressed(egui::Key::K) || i.key_pressed(egui::Key::F))
        });
        if focus_combo {
            request_search_focus = true;
        }
    }

    let mut search_enter = false;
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
                    let sres = search_input_with_id(
                        ui,
                        p,
                        &mut state.search,
                        "Search for settings",
                        268.0,
                        search_id,
                        request_search_focus,
                    );
                    if sres.changed {
                        state.search_selected = 0;
                    }
                    if sres.escape_pressed && !state.search.is_empty() {
                        state.search.clear();
                        state.search_selected = 0;
                    }
                    search_enter = sres.enter_pressed;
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

            // Push active section highlight pulse into ctx temp data so section_heading can animate/scroll
            let highlight_id = egui::Id::unique("settings_section_highlight");
            if let Some((sec, started)) = state.highlight_section {
                if started.elapsed().as_secs_f32() < 1.4 {
                    let do_scroll = state.scroll_to_section == Some(sec);
                    state.scroll_to_section = None;
                    ctx.data_mut(|d| d.insert_temp(highlight_id, (sec, started, do_scroll)));
                    ctx.request_repaint();
                } else {
                    state.highlight_section = None;
                    state.scroll_to_section = None;
                    ctx.data_mut(|d| d.remove::<(&'static str, std::time::Instant, bool)>(highlight_id));
                }
            } else {
                ctx.data_mut(|d| d.remove::<(&'static str, std::time::Instant, bool)>(highlight_id));
            }

            let query = state.search.trim().to_lowercase();
            let any_key_enter = !query.is_empty()
                && state.modal.is_none()
                && state.recording_hotkey.is_none()
                && ctx.input(|i| i.key_pressed(egui::Key::Enter));
            let any_key_esc = !query.is_empty()
                && state.modal.is_none()
                && state.recording_hotkey.is_none()
                && ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if any_key_esc {
                state.search.clear();
                state.search_selected = 0;
            }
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
                            let live_q = state.search.trim().to_lowercase();
                            if !live_q.is_empty() {
                                render_search_results(
                                    ui,
                                    state,
                                    p,
                                    &live_q,
                                    search_enter || any_key_enter,
                                    search_id,
                                );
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

#[derive(Debug, Clone, Copy)]
struct SearchEntry {
    title: &'static str,
    desc: &'static str,
    tab: SettingsTab,
    section: &'static str,
    kw: &'static str,
}

const SEARCH_ENTRIES: &[SearchEntry] = &[
    SearchEntry { title: "Save converted files", desc: "Output folder location (original, Downloads, Desktop, custom).", tab: SettingsTab::General, section: "Output", kw: "output folder path save destination" },
    SearchEntry { title: "Reveal results in File Explorer", desc: "Highlight finished outputs in Explorer.", tab: SettingsTab::General, section: "Output", kw: "reveal explorer show folder" },
    SearchEntry { title: "Delete original after conversion", desc: "Send source files to Recycle Bin after success.", tab: SettingsTab::General, section: "Output", kw: "delete remove recycle bin source" },
    SearchEntry { title: "Start automatically at login", desc: "Launch silently in tray on Windows sign-in.", tab: SettingsTab::General, section: "Startup & system tray behavior", kw: "autostart login boot startup tray" },
    SearchEntry { title: "Explorer right-click menu", desc: "Add PowerWheel RS submenu to files and folders.", tab: SettingsTab::General, section: "Startup & system tray behavior", kw: "context menu shell right click explorer" },
    SearchEntry { title: "Drag modifiers & keybindings", desc: "Customize Shift / Ctrl / Alt wheel triggers.", tab: SettingsTab::General, section: "Drag trigger & modifiers", kw: "hotkey shortcut keybind shift ctrl alt trigger hold press" },
    SearchEntry { title: "Excluded applications", desc: "Disable drag wheels inside specific .exe apps.", tab: SettingsTab::General, section: "Excluded applications", kw: "exclude ignore exe apps blocklist" },
    SearchEntry { title: "Theme", desc: "Switch between System, Light, and Dark palettes.", tab: SettingsTab::Appearance, section: "Theme & accent", kw: "theme dark light system mode" },
    SearchEntry { title: "Sync with Windows accent color", desc: "Match highlights to your Windows DWM accent.", tab: SettingsTab::Appearance, section: "Theme & accent", kw: "accent color windows dwm" },
    SearchEntry { title: "Progress indicator", desc: "Off, Corner status card, or Top-center animated pill.", tab: SettingsTab::Appearance, section: "Theme & accent", kw: "island pill card progress hud notch glass" },
    SearchEntry { title: "Reduce motion", desc: "Minimize spring transitions on the radial wheel and progress island.", tab: SettingsTab::Appearance, section: "Theme & accent", kw: "motion animation reduce spring accessibility" },
    SearchEntry { title: "Wheel style & size", desc: "Precision dial or Rounded petals, 280–560px.", tab: SettingsTab::Appearance, section: "Radial drag wheel", kw: "wheel style size petals dial radius scale" },
    SearchEntry { title: "Wheel hover sound", desc: "Subtle tick sound via rodio when hovering wedges.", tab: SettingsTab::Appearance, section: "Radial drag wheel", kw: "sound audio hover tick mute volume" },
    SearchEntry { title: "Customize wheel items", desc: "Pin, reorder, or hide formats and tools.", tab: SettingsTab::Appearance, section: "Customize wheel items", kw: "pin reorder hide wheel items formats" },
    SearchEntry { title: "JPEG / HEIC / WebP quality", desc: "Encoding quality slider from 30% to 100%.", tab: SettingsTab::Conversion, section: "Image & compression defaults", kw: "jpeg jpg webp heic avif quality encoding" },
    SearchEntry { title: "Compression profile", desc: "Balanced detail vs Strong smallest-size preset.", tab: SettingsTab::Conversion, section: "Image & compression defaults", kw: "compression preset balanced strong size" },
    SearchEntry { title: "Resize long edge to", desc: "Constrain maximum edge resolution during compression (0 = keep original).", tab: SettingsTab::Conversion, section: "Image & compression defaults", kw: "resize max edge px compression dimensions" },
    SearchEntry { title: "PDF compression preset", desc: "Target DPI for PDF raster optimization.", tab: SettingsTab::Conversion, section: "Metadata & PDF defaults", kw: "pdf dpi compress metadata exif" },
    SearchEntry { title: "Hardware acceleration", desc: "Auto, CPU, NVENC, QSV, or AMF video encoding.", tab: SettingsTab::Conversion, section: "FFmpeg local engine (Video & Audio)", kw: "hw accel gpu nvenc qsv amf hardware video" },
    SearchEntry { title: "FFmpeg local engine", desc: "Auto-detect, browse, or one-click install FFmpeg.", tab: SettingsTab::Conversion, section: "FFmpeg local engine (Video & Audio)", kw: "ffmpeg ffprobe video audio download install" },
    SearchEntry { title: "Updates & update channel", desc: "Stable/Beta channel, GitHub releases, check now.", tab: SettingsTab::About, section: "Updates", kw: "update version beta stable release" },
    SearchEntry { title: "Windows Shell integration", desc: "Explorer & Desktop drag-hook listener status.", tab: SettingsTab::About, section: "Runtime & engine", kw: "shell integration status active runtime" },
    SearchEntry { title: "Release notes & changelog", desc: "View version changelog and GitHub release notes.", tab: SettingsTab::About, section: "Privacy & License", kw: "release notes changelog version privacy license logs diagnostics" },
];

fn matches_search_query(query: &str, title: &str, desc: &str, kw: &str) -> bool {
    let tokens: Vec<&str> = query.split_whitespace().collect();
    if tokens.is_empty() {
        return true;
    }
    let haystack = format!("{} {} {}", title, desc, kw).to_lowercase();
    tokens.iter().all(|tok| haystack.contains(&tok.to_lowercase()))
}

fn filter_search_entries(query: &str) -> Vec<&'static SearchEntry> {
    SEARCH_ENTRIES
        .iter()
        .filter(|e| matches_search_query(query, e.title, e.desc, e.kw))
        .collect()
}

fn activate_search_entry(state: &mut SettingsUiState, entry: &SearchEntry) {
    let now = std::time::Instant::now();
    state.tab = entry.tab;
    state.tab_changed_at = Some(now);
    state.search.clear();
    state.search_selected = 0;
    state.scroll_to_section = Some(entry.section);
    state.highlight_section = Some((entry.section, now));
}

fn render_search_results(
    ui: &mut Ui,
    state: &mut SettingsUiState,
    p: &Palette,
    q: &str,
    enter_pressed: bool,
    search_id: egui::Id,
) {
    let matches = filter_search_entries(q);
    if !matches.is_empty() {
        let ctx = ui.ctx();
        let down = ctx.input(|i| i.key_pressed(egui::Key::ArrowDown));
        let up = ctx.input(|i| i.key_pressed(egui::Key::ArrowUp));
        if down {
            state.search_selected = (state.search_selected + 1).min(matches.len() - 1);
        }
        if up {
            state.search_selected = state.search_selected.saturating_sub(1);
        }
        state.search_selected = state.search_selected.min(matches.len() - 1);
    }

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Search Results").font(font_semibold(22.0)).color(p.ink));
        ui.add_space(10.0);
        let summary = if matches.len() == 1 {
            format!("1 match for \"{}\"", q)
        } else {
            format!("{} matches for \"{}\"", matches.len(), q)
        };
        ui.label(egui::RichText::new(summary).size(12.5).color(p.ink_muted));
    });
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Use ↑/↓ to navigate, Enter to open, Esc to clear · Ctrl+K anytime")
            .size(11.5)
            .color(p.ink_subtle),
    );
    ui.add_space(12.0);

    if matches.is_empty() {
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                paint_icon(ui.painter(), ir, "search", p.ink_subtle, 1.5);
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(format!("No settings match \"{}\"", q))
                        .font(font_medium(14.0))
                        .color(p.ink),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Try a different keyword or jump to one of these:")
                        .size(12.0)
                        .color(p.ink_muted),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 280.0).max(0.0) * 0.5);
                    for chip in ["wheel", "ffmpeg", "theme", "output"] {
                        if secondary_button(ui, p, chip, true).clicked() {
                            state.search = chip.to_string();
                            state.search_selected = 0;
                            ui.ctx().memory_mut(|m| m.request_focus(search_id));
                        }
                    }
                });
                ui.add_space(10.0);
                if clickable_link(ui, p, "Clear search", font_medium(12.5)).clicked() {
                    state.search.clear();
                    state.search_selected = 0;
                    ui.ctx().memory_mut(|m| m.request_focus(search_id));
                }
            });
            ui.add_space(14.0);
        });
        return;
    }

    if enter_pressed && let Some(entry) = matches.get(state.search_selected) {
        activate_search_entry(state, entry);
        return;
    }

    let mut chosen: Option<&'static SearchEntry> = None;
    for (idx, entry) in matches.iter().enumerate() {
        let is_selected = idx == state.search_selected;
        let card_w = ui.available_width();
        let card_h = 62.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
        let is_hovered = resp.hovered();
        if is_hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let fill = if is_selected {
            p.accent_soft
        } else if is_hovered {
            p.surface_low
        } else {
            p.card
        };
        let stroke = if is_selected {
            Stroke::new(1.0, p.accent)
        } else if is_hovered {
            Stroke::new(1.0, crate::ui::widgets::lerp_color(p.border, p.ink_muted, 0.38))
        } else {
            Stroke::new(1.0, p.border)
        };
        ui.painter().rect_filled(rect, 8.0, fill);
        ui.painter().rect_stroke(rect, 8.0, stroke, StrokeKind::Inside);

        let text_left = rect.left() + 14.0;
        ui.painter().text(
            Pos2::new(text_left, rect.top() + 21.0),
            Align2::LEFT_CENTER,
            entry.title,
            font_medium(13.5),
            p.ink,
        );
        ui.painter().text(
            Pos2::new(text_left, rect.top() + 41.0),
            Align2::LEFT_CENTER,
            entry.desc,
            FontId::proportional(11.5),
            p.ink_muted,
        );

        let tab_label = entry.tab.label();
        let pill_galley = ui.painter().layout_no_wrap(
            tab_label.to_string(),
            font_medium(11.0),
            if is_selected { p.accent_text } else { p.ink_muted },
        );
        let pill_w = pill_galley.size().x + 16.0;
        let chevron_x = rect.right() - 18.0;
        let pill_rect = Rect::from_min_max(
            Pos2::new(chevron_x - 14.0 - pill_w, rect.center().y - 10.5),
            Pos2::new(chevron_x - 14.0, rect.center().y + 10.5),
        );
        ui.painter().rect_filled(
            pill_rect,
            10.5,
            if is_selected { p.card } else { p.surface_high },
        );
        ui.painter().rect_stroke(
            pill_rect,
            10.5,
            Stroke::new(1.0, if is_selected { p.accent } else { p.border }),
            StrokeKind::Inside,
        );
        ui.painter().galley(
            Pos2::new(
                pill_rect.center().x - pill_galley.size().x * 0.5,
                pill_rect.center().y - pill_galley.size().y * 0.5,
            ),
            pill_galley,
            if is_selected { p.accent_text } else { p.ink_muted },
        );
        paint_icon(
            ui.painter(),
            Rect::from_center_size(Pos2::new(chevron_x, rect.center().y), Vec2::splat(14.0)),
            "chevron-right",
            if is_selected || is_hovered { p.accent_text } else { p.ink_subtle },
            1.6,
        );

        if resp.clicked() {
            chosen = Some(entry);
        }
        ui.add_space(6.0);
    }

    if let Some(entry) = chosen {
        activate_search_entry(state, entry);
    }
}

pub(super) fn section_heading(ui: &mut Ui, p: &Palette, title: &str) {
    ui.add_space(16.0);
    let highlight_id = egui::Id::unique("settings_section_highlight");
    let hl = ui
        .ctx()
        .data(|d| d.get_temp::<(&'static str, std::time::Instant, bool)>(highlight_id));
    let mut pulse = 0.0_f32;
    let mut do_scroll = false;
    if let Some((sec, started, scroll)) = hl
        && sec == title
    {
        let t = (started.elapsed().as_secs_f32() / 1.4).clamp(0.0, 1.0);
        pulse = (1.0 - t).powi(2);
        do_scroll = scroll;
    }

    let resp = ui.horizontal(|ui| {
        if pulse > 0.01 {
            let text_g = ui
                .painter()
                .layout_no_wrap(title.to_string(), font_medium(12.5), p.accent_text);
            let pill_rect = Rect::from_min_size(
                ui.cursor().min - Vec2::new(8.0, 3.0),
                Vec2::new(text_g.size().x + 24.0, text_g.size().y + 6.0),
            );
            let a = (pulse * 64.0).round().clamp(0.0, 255.0) as u8;
            let fill = egui::Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), a);
            ui.painter().rect_filled(pill_rect, 6.0, fill);
            ui.painter().rect_filled(
                Rect::from_min_max(
                    Pos2::new(pill_rect.left() + 2.0, pill_rect.top() + 4.0),
                    Pos2::new(pill_rect.left() + 4.5, pill_rect.bottom() - 4.0),
                ),
                1.5,
                egui::Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), (pulse * 255.0) as u8),
            );
            ui.label(egui::RichText::new(title).font(font_medium(12.5)).color(p.accent_text));
        } else {
            ui.label(egui::RichText::new(title).font(font_medium(12.5)).color(p.ink_muted));
        }
    }).response;

    if do_scroll {
        resp.scroll_to_me(Some(Align::Center));
    }
    ui.add_space(6.0);
}

pub(super) fn setting_row(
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

pub(super) fn row_divider(ui: &mut Ui, p: &Palette) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(rect.left(), rect.center().y), Pos2::new(rect.right(), rect.center().y)],
        Stroke::new(1.0, p.border_subtle),
    );
    ui.add_space(6.0);
}

pub(super) fn setting_row_icon(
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

pub(super) fn render_hero_banner(ui: &mut Ui, state: &mut SettingsUiState, p: &Palette, is_about: bool) {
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

