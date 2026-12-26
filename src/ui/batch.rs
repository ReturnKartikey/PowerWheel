use crate::app::{AppCommand, AppCore};
use crate::jobs::{job_display_detail, job_display_title};
use crate::models::{
    ConversionMatrix, FileActionId, FileFormat, FormatCategory, JobStatus, RadialAction,
    RadialItem, ToolID,
};
use crate::paths::{file_name, validate_source_file, MAX_BATCH_FILES, MAX_INPUT_BYTES};
use crate::settings::OutputLocation;
use crate::ui::icons::paint_icon;
use crate::ui::theme::{font_medium, font_semibold, Palette};
use crate::ui::widgets::{
    accent_button, badge_pill, clickable_link, compact_button, ease_out_quint, format_bytes,
    format_size_delta, icon_button, search_input, secondary_button, secondary_button_icon,
    segmented_toggle, titlebar,
};
use egui::{
    Align, Align2, CornerRadius, FontId, Layout, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, Vec2,
};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchMode {
    Convert,
    Tools,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCategoryId {
    All,
    Image,
    Video,
    Audio,
    PdfBatch,
}

#[derive(Debug, Clone)]
pub struct FileEntryInfo {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub format: Option<FileFormat>,
    pub error: Option<String>,
}

struct CatalogEntry {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    category: ToolCategoryId,
    section: &'static str,
    tool: Option<ToolID>,
    action: Option<FileActionId>,
    keywords: &'static str,
}

const TOOL_CATALOG: &[CatalogEntry] = &[
    // IMAGE (8)
    CatalogEntry { id: "editImage", label: "Edit photo", icon: "sliders", category: ToolCategoryId::Image, section: "IMAGE", tool: Some(ToolID::EditImage), action: None, keywords: "photo image color filter adjust" },
    CatalogEntry { id: "cropImage", label: "Crop image", icon: "crop", category: ToolCategoryId::Image, section: "IMAGE", tool: Some(ToolID::CropImage), action: None, keywords: "crop trim aspect ratio image" },
    CatalogEntry { id: "resizeImage", label: "Resize images", icon: "maximize", category: ToolCategoryId::Image, section: "IMAGE", tool: Some(ToolID::ResizeImage), action: None, keywords: "resize scale width height pixels" },
    CatalogEntry { id: "compress", label: "Compress", icon: "compress", category: ToolCategoryId::Image, section: "IMAGE", tool: Some(ToolID::Compress), action: None, keywords: "compress shrink optimize size pdf video audio" },
    CatalogEntry { id: "frameImage", label: "Add a background", icon: "frame", category: ToolCategoryId::Image, section: "IMAGE", tool: Some(ToolID::FrameImage), action: None, keywords: "background frame gradient padding wallpaper" },
    CatalogEntry { id: "redactImage", label: "Redact photo", icon: "eye-off", category: ToolCategoryId::Image, section: "IMAGE", tool: Some(ToolID::RedactImage), action: None, keywords: "redact blur pixelate censor privacy" },
    CatalogEntry { id: "rotateImage", label: "Rotate & flip", icon: "rotate-cw", category: ToolCategoryId::Image, section: "IMAGE", tool: Some(ToolID::RotateImage), action: None, keywords: "rotate flip turn orientation" },
    CatalogEntry { id: "editMetadata", label: "Edit metadata", icon: "shield", category: ToolCategoryId::Image, section: "IMAGE", tool: Some(ToolID::EditMetadata), action: None, keywords: "exif gps strip metadata tags privacy" },
    // VIDEO & AUDIO (16: 9 video + 7 audio — covers ALL ToolIDs!)
    CatalogEntry { id: "trimVideo", label: "Trim video", icon: "scissors", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::TrimVideo), action: None, keywords: "trim cut clip start end video" },
    CatalogEntry { id: "splitVideo", label: "Split video", icon: "split", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::SplitVideo), action: None, keywords: "split chapters segments video" },
    CatalogEntry { id: "cropVideo", label: "Crop video", icon: "crop", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::CropVideo), action: None, keywords: "crop aspect ratio video frame" },
    CatalogEntry { id: "changeVideoSpeed", label: "Video speed", icon: "gauge", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::ChangeVideoSpeed), action: None, keywords: "speed slow fast motion video" },
    CatalogEntry { id: "videoSnapshots", label: "Save video frames", icon: "camera", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::VideoSnapshots), action: None, keywords: "frames snapshot thumbnail capture video" },
    CatalogEntry { id: "joinVideos", label: "Join videos", icon: "plus", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::JoinVideos), action: None, keywords: "join merge concat combine videos" },
    CatalogEntry { id: "redactVideo", label: "Redact video", icon: "video-off", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::RedactVideo), action: None, keywords: "redact blur mask censor video" },
    CatalogEntry { id: "muteVideo", label: "Mute video", icon: "volume-x", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::MuteVideo), action: None, keywords: "mute remove audio silence video" },
    CatalogEntry { id: "rotateVideo", label: "Rotate video", icon: "rotate-cw", category: ToolCategoryId::Video, section: "VIDEO & AUDIO", tool: Some(ToolID::RotateVideo), action: None, keywords: "rotate turn orientation video" },
    CatalogEntry { id: "trimAudio", label: "Trim audio", icon: "waveform", category: ToolCategoryId::Audio, section: "VIDEO & AUDIO", tool: Some(ToolID::TrimAudio), action: None, keywords: "trim cut silence audio" },
    CatalogEntry { id: "normalizeAudio", label: "Normalize volume", icon: "waveform", category: ToolCategoryId::Audio, section: "VIDEO & AUDIO", tool: Some(ToolID::NormalizeAudio), action: None, keywords: "normalize lufs loudness volume audio" },
    CatalogEntry { id: "redactAudio", label: "Bleep audio", icon: "volume-x", category: ToolCategoryId::Audio, section: "VIDEO & AUDIO", tool: Some(ToolID::RedactAudio), action: None, keywords: "bleep censor mute redact audio" },
    CatalogEntry { id: "audioToVideo", label: "Audio visualizer", icon: "sparkles", category: ToolCategoryId::Audio, section: "VIDEO & AUDIO", tool: Some(ToolID::AudioToVideo), action: None, keywords: "visualizer waveform mp4 audio video" },
    CatalogEntry { id: "audioChannels", label: "Audio channels", icon: "headphones", category: ToolCategoryId::Audio, section: "VIDEO & AUDIO", tool: Some(ToolID::AudioChannels), action: None, keywords: "mono stereo channels remix audio" },
    CatalogEntry { id: "joinAudio", label: "Join audio", icon: "link", category: ToolCategoryId::Audio, section: "VIDEO & AUDIO", tool: Some(ToolID::JoinAudio), action: None, keywords: "join concat merge tracks audio" },
    CatalogEntry { id: "fadeAudio", label: "Fade audio", icon: "waveform", category: ToolCategoryId::Audio, section: "VIDEO & AUDIO", tool: Some(ToolID::FadeAudio), action: None, keywords: "fade in out envelope audio" },
    // PDF & BATCH (11: 6 PDF/layout + 1 Subtitles + 4 File Actions)
    CatalogEntry { id: "mergePDF", label: "Merge PDFs", icon: "layers", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: Some(ToolID::MergePDF), action: None, keywords: "merge combine pdf documents" },
    CatalogEntry { id: "splitPDF", label: "Split PDF", icon: "split", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: Some(ToolID::SplitPDF), action: None, keywords: "split extract pages pdf" },
    CatalogEntry { id: "annotatePDF", label: "Edit PDF", icon: "pen-tool", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: Some(ToolID::AnnotatePDF), action: None, keywords: "annotate sign highlight draw edit pdf" },
    CatalogEntry { id: "organizePDF", label: "Organize PDF", icon: "file-text", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: Some(ToolID::OrganizePDF), action: None, keywords: "organize reorder rotate delete pages pdf" },
    CatalogEntry { id: "createPDF", label: "Images to PDF", icon: "file-plus", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: Some(ToolID::CreatePDF), action: None, keywords: "create pdf images combine" },
    CatalogEntry { id: "createCollage", label: "Create collage", icon: "layout-grid", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: Some(ToolID::CreateCollage), action: None, keywords: "collage grid images layout" },
    CatalogEntry { id: "shiftSubtitles", label: "Shift subtitles", icon: "clock", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: Some(ToolID::ShiftSubtitles), action: None, keywords: "srt vtt ass subtitle offset sync utf8 bilingual" },
    CatalogEntry { id: "action:reveal", label: "Reveal in Explorer", icon: "folder", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: None, action: Some(FileActionId::Reveal), keywords: "reveal show open explorer folder" },
    CatalogEntry { id: "action:duplicate", label: "Duplicate files", icon: "copy", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: None, action: Some(FileActionId::Duplicate), keywords: "duplicate copy files" },
    CatalogEntry { id: "action:paths", label: "Copy file paths", icon: "file-text", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: None, action: Some(FileActionId::Paths), keywords: "copy path text clipboard" },
    CatalogEntry { id: "action:hash", label: "SHA-256 Checksum", icon: "hash", category: ToolCategoryId::PdfBatch, section: "PDF & BATCH", tool: None, action: Some(FileActionId::Hash), keywords: "sha256 checksum hash digest verify" },
];

const SHOWCASE_FORMATS: &[(FileFormat, &str, &str, bool)] = &[
    (FileFormat::Webp, "WEBP", "Image", true),
    (FileFormat::Avif, "AVIF", "Image", true),
    (FileFormat::Png, "PNG", "Image", false),
    (FileFormat::Jpg, "JPG", "Image", true),
    (FileFormat::Pdf, "PDF", "Doc", false),
    (FileFormat::Mp4, "MP4", "Video", false),
    (FileFormat::Mp3, "MP3", "Audio", false),
    (FileFormat::Tiff, "TIFF", "Print", false),
];

pub struct BatchUiState {
    pub mode: BatchMode,
    pub prev_mode: BatchMode,
    pub mode_changed_at: Option<std::time::Instant>,
    pub entries: Vec<FileEntryInfo>,
    pub conversion_items: Vec<RadialItem>,
    pub selected_convert_id: String,
    pub selected_tool_id: &'static str,
    pub tool_category: ToolCategoryId,
    pub prev_tool_category: ToolCategoryId,
    pub category_changed_at: Option<std::time::Instant>,
    pub tool_filter: String,
    pub toast: Option<(String, std::time::Instant)>,
    pub drag_hover: bool,
}

impl Default for BatchUiState {
    fn default() -> Self {
        Self {
            mode: BatchMode::Convert,
            prev_mode: BatchMode::Convert,
            mode_changed_at: None,
            entries: vec![],
            conversion_items: vec![],
            selected_convert_id: "convert:webp".into(),
            selected_tool_id: "editImage",
            tool_category: ToolCategoryId::All,
            prev_tool_category: ToolCategoryId::All,
            category_changed_at: None,
            tool_filter: String::new(),
            toast: None,
            drag_hover: false,
        }
    }
}

impl BatchUiState {
    pub fn add_files(&mut self, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        let expanded = crate::paths::expand_dropped_paths(
            &paths.into_iter().map(PathBuf::from).collect::<Vec<_>>(),
            MAX_BATCH_FILES,
        );
        let existing: std::collections::HashSet<String> =
            self.entries.iter().map(|e| e.path.clone()).collect();
        for raw in expanded {
            if self.entries.len() >= MAX_BATCH_FILES || existing.contains(&raw) {
                continue;
            }
            let p = PathBuf::from(&raw);
            let name = file_name(&p);
            match validate_source_file(&p, MAX_INPUT_BYTES) {
                Ok(valid) => {
                    let size = std::fs::metadata(&valid).map(|m| m.len()).unwrap_or(0);
                    let format = FileFormat::detect(&valid);
                    self.entries.push(FileEntryInfo {
                        path: valid.to_string_lossy().to_string(),
                        name,
                        size,
                        format,
                        error: if format.is_none() {
                            Some("Unsupported format".into())
                        } else {
                            None
                        },
                    });
                }
                Err(err) => {
                    self.entries.push(FileEntryInfo {
                        path: raw,
                        name,
                        size: 0,
                        format: None,
                        error: Some(err),
                    });
                }
            }
        }
        self.recompute_targets();
    }

    pub fn remove_at(&mut self, idx: usize) {
        if idx < self.entries.len() {
            self.entries.remove(idx);
            self.recompute_targets();
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.conversion_items.clear();
        self.selected_convert_id = "convert:webp".into();
    }

    fn recompute_targets(&mut self) {
        let formats: Vec<FileFormat> = self.entries.iter().filter_map(|e| e.format).collect();
        let all_valid = !formats.is_empty() && formats.len() == self.entries.len();
        self.conversion_items.clear();
        if all_valid {
            if formats.iter().all(|f| *f == FileFormat::Pdf) {
                for t in [
                    ToolID::AnnotatePDF,
                    ToolID::MergePDF,
                    ToolID::OrganizePDF,
                    ToolID::SplitPDF,
                ] {
                    if t.applies_to(&formats) {
                        self.conversion_items.push(RadialItem::from_tool(t));
                    }
                }
            }
            for target in ConversionMatrix::common_targets(&formats) {
                self.conversion_items.push(RadialItem::from_format(target));
            }
        }
        if !self
            .conversion_items
            .iter()
            .any(|i| i.id == self.selected_convert_id)
        {
            self.selected_convert_id = self
                .conversion_items
                .first()
                .map(|i| i.id.clone())
                .unwrap_or_else(|| "convert:webp".into());
        }
    }
}

fn format_tag(fmt: FileFormat) -> (&'static str, bool) {
    if fmt == FileFormat::Tiff {
        return ("Print", false);
    }
    let lossy = matches!(
        fmt,
        FileFormat::Webp | FileFormat::Avif | FileFormat::Jpg | FileFormat::Heic
    );
    let tag = match fmt.category() {
        FormatCategory::Image => "Image",
        FormatCategory::Video => "Video",
        FormatCategory::Audio => "Audio",
        FormatCategory::Document => "Doc",
        FormatCategory::Subtitle => "Sub",
        FormatCategory::Archive => "Archive",
    };
    (tag, lossy)
}

pub fn render_batch_window(
    ui: &mut egui::Ui,
    core: &Arc<AppCore>,
    state: &mut BatchUiState,
    p: &Palette,
) -> bool {
    let ctx = ui.ctx().clone();
    // Handle OS file drops onto the Batch window
    let dropped: Vec<String> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_string_lossy().to_string())
            .collect()
    });
    let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
    state.drag_hover = hovering_files;
    if !dropped.is_empty() {
        state.add_files(dropped);
    }

    if let Some((_, ts)) = &state.toast
        && ts.elapsed().as_secs_f32() > 3.0 {
            state.toast = None;
        }

    let mut close_req = false;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ui, |ui| {
            // Top titlebar with Convert / Tools segmented toggle + Settings button
            let (closed, _) = titlebar(
                ui,
                p,
                "PowerWheel",
                None,
                |ui| {
                    segmented_toggle(
                        ui,
                        p,
                        &mut state.mode,
                        &[(BatchMode::Convert, "Convert"), (BatchMode::Tools, "Tools")],
                    );
                },
                |ui| {
                    if icon_button(ui, p, "settings", 30.0, "Settings").clicked() {
                        core.send_cmd(AppCommand::OpenSettings(None));
                    }
                },
            );
            close_req = closed;

            let avail = ui.available_rect_before_wrap();
            let footer_h = 68.0;
            let rail_w = 216.0;

            let body_rect = Rect::from_min_max(avail.min, Pos2::new(avail.max.x, avail.max.y - footer_h));
            let footer_rect = Rect::from_min_max(Pos2::new(avail.min.x, body_rect.max.y), avail.max);
            let rail_rect = Rect::from_min_max(body_rect.min, Pos2::new(body_rect.min.x + rail_w, body_rect.max.y));
            let main_rect = Rect::from_min_max(Pos2::new(rail_rect.max.x, body_rect.min.y), body_rect.max);

            // Trigger exact 220ms `ot-panel-enter` transition on Convert <-> Tools or category switch
            if state.mode != state.prev_mode {
                state.prev_mode = state.mode;
                state.mode_changed_at = Some(std::time::Instant::now());
            }
            if state.tool_category != state.prev_tool_category {
                state.prev_tool_category = state.tool_category;
                state.category_changed_at = Some(std::time::Instant::now());
            }
            let reduce_motion = crate::read_or_recover(&core.settings).reduce_motion;
            let panel_ts = match (state.mode_changed_at, state.category_changed_at) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            let (page_alpha, page_y) = if reduce_motion {
                (1.0, 0.0)
            } else if let Some(ts) = panel_ts {
                let raw = (ts.elapsed().as_secs_f32() / 0.22).clamp(0.0, 1.0);
                if raw < 1.0 {
                    ctx.request_repaint();
                } else {
                    state.mode_changed_at = None;
                    state.category_changed_at = None;
                }
                let e = ease_out_quint(raw);
                (e, (1.0 - e) * 8.0)
            } else {
                (1.0, 0.0)
            };

            // Seamless matte layout matching original Screenshot 1 & 2 (no harsh divider lines)
            let mut rail_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rail_rect.shrink2(Vec2::new(16.0, 12.0)))
                    .layout(Layout::top_down(Align::LEFT)),
            );
            match state.mode {
                BatchMode::Convert => render_convert_rail(&mut rail_ui, core, state, p),
                BatchMode::Tools => render_tools_rail(&mut rail_ui, state, p),
            }

            // Main Content — give ScrollArea full right window edge so scrollbar hugs the border!
            let mut main_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        Pos2::new(main_rect.left() + 26.0, main_rect.top() + 14.0 + page_y),
                        Pos2::new(main_rect.right(), main_rect.bottom() - 4.0 + page_y),
                    ))
                    .layout(Layout::top_down(Align::LEFT)),
            );
            if page_alpha < 0.999 {
                main_ui.set_opacity(page_alpha);
            }
            match state.mode {
                BatchMode::Convert => render_convert_main(&mut main_ui, core, state, p),
                BatchMode::Tools => render_tools_main(&mut main_ui, core, state, p),
            }

            // Footer aligned cleanly with main area (rail bottom holds Encoding/Selected Tool card)
            let mut foot_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        Pos2::new(main_rect.left() + 26.0, footer_rect.top() + 12.0),
                        Pos2::new(footer_rect.right() - 26.0, footer_rect.bottom() - 16.0),
                    ))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            render_footer(&mut foot_ui, core, state, p);
        });

    close_req
}

fn render_convert_rail(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut BatchUiState,
    p: &Palette,
) {
    ui.label(
        egui::RichText::new("TARGET FORMAT")
            .font(font_semibold(11.0))
            .color(p.ink_muted),
    );
    ui.add_space(8.0);

    let cfg = crate::read_or_recover(&core.settings).clone();
    let jpeg_pct = (cfg.jpeg_quality * 100.0).round() as u32;

    if state.entries.is_empty() {
        for &(fmt, label, tag, is_lossy) in SHOWCASE_FORMATS {
            let id = format!("convert:{}", fmt.file_extension());
            let selected = state.selected_convert_id == id;
            let right = if is_lossy && selected {
                format!("{jpeg_pct}%")
            } else {
                tag.to_string()
            };
            if rail_row(ui, p, label, &right, selected, is_lossy && selected, true) {
                state.selected_convert_id = id;
            }
        }
    } else if state.conversion_items.is_empty() {
        ui.label(
            egui::RichText::new("No shared target format for these files.")
                .size(12.0)
                .color(p.ink_muted),
        );
    } else {
        egui::ScrollArea::vertical()
            .id_salt("convert_targets_scroll")
            .max_height(ui.available_height() - 88.0)
            .show(ui, |ui| {
                for item in &state.conversion_items {
                    let selected = state.selected_convert_id == item.id;
                    let (right, is_pct) = match item.action {
                        RadialAction::Convert { target } => {
                            let (tag, lossy) = format_tag(target);
                            if lossy && selected {
                                (format!("{jpeg_pct}%"), true)
                            } else {
                                (tag.to_string(), false)
                            }
                        }
                        _ => ("Tool".to_string(), false),
                    };
                    if rail_row(ui, p, &item.label, &right, selected, is_pct, true) {
                        state.selected_convert_id = item.id.clone();
                    }
                }
            });
    }

    // Bottom Encoding summary card pinned near bottom of rail
    let rem = ui.available_height();
    if rem > 74.0 {
        ui.add_space(rem - 70.0);
    }
    let card_resp = egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Encoding").font(font_medium(12.5)).color(p.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if clickable_link(ui, p, "Adjust", font_medium(11.5)).clicked() {
                        core.send_cmd(AppCommand::OpenSettings(Some("conversion".into())));
                    }
                });
            });
            ui.add_space(2.0);
            let preset_str = match cfg.compression_preset {
                crate::settings::CompressionPreset::Balanced => "Balanced",
                crate::settings::CompressionPreset::Strong => "Strong",
            };
            let exif_str = if cfg.preserve_metadata { "EXIF" } else { "Clean" };
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                paint_icon(ui.painter(), ir, "sliders", p.ink_muted, 1.4);
                ui.label(
                    egui::RichText::new(format!("{jpeg_pct}% · {preset_str} · {exif_str}"))
                        .size(11.0)
                        .color(p.ink_muted),
                );
            });
        })
        .response;
    let _ = card_resp;
}

fn render_tools_rail(ui: &mut Ui, state: &mut BatchUiState, p: &Palette) {
    ui.label(
        egui::RichText::new("CATEGORIES")
            .font(font_semibold(11.0))
            .color(p.ink_muted),
    );
    ui.add_space(8.0);
    for (cat, label) in [
        (ToolCategoryId::All, "All Tools"),
        (ToolCategoryId::Image, "Image"),
        (ToolCategoryId::Video, "Video"),
        (ToolCategoryId::Audio, "Audio"),
        (ToolCategoryId::PdfBatch, "PDF & Batch"),
    ] {
        let active = state.tool_category == cat;
        if rail_row(ui, p, label, "", active, false, true) {
            state.tool_category = cat;
        }
    }

    let rem = ui.available_height();
    if rem > 74.0 {
        ui.add_space(rem - 70.0);
    }
    let selected_label = TOOL_CATALOG
        .iter()
        .find(|t| t.id == state.selected_tool_id)
        .map(|t| t.label)
        .unwrap_or("Edit photo");
    let selected_icon = TOOL_CATALOG
        .iter()
        .find(|t| t.id == state.selected_tool_id)
        .map(|t| t.icon)
        .unwrap_or("sliders");

    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Selected Tool")
                        .size(11.0)
                        .color(p.ink_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new("LOCAL")
                            .size(10.0)
                            .color(p.accent_text),
                    );
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui.painter(), ir, selected_icon, p.ink_muted, 1.5);
                ui.label(egui::RichText::new(selected_label).size(12.5).color(p.ink));
            });
        });
}

fn rail_row(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    right: &str,
    selected: bool,
    right_accent: bool,
    boxed_selected: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    if selected {
        if boxed_selected {
            ui.painter().rect_filled(rect, 8.0, p.card);
            ui.painter()
                .rect_stroke(rect, 8.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
        }
        let bar = Rect::from_min_max(
            Pos2::new(rect.left() + 4.0, rect.top() + 9.0),
            Pos2::new(rect.left() + 6.5, rect.bottom() - 9.0),
        );
        ui.painter().rect_filled(bar, 2.0, p.accent);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 7.0, p.surface_low);
    }
    ui.painter().text(
        Pos2::new(rect.left() + 16.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        if selected { font_medium(13.5) } else { FontId::proportional(13.5) },
        if selected { p.ink } else { p.ink_muted },
    );
    if !right.is_empty() {
        ui.painter().text(
            Pos2::new(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            right,
            if right_accent { font_semibold(11.5) } else { FontId::proportional(11.5) },
            if right_accent {
                p.accent_text
            } else {
                p.ink_subtle
            },
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn render_convert_main(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut BatchUiState,
    p: &Palette,
) {
    // Update / FFmpeg compact notice banners
    if let Some(upd) = core.cached_update.lock().ok().and_then(|g| g.clone())
        && upd.update_available {
            egui::Frame::new()
                .inner_margin(egui::Margin { left: 0, right: 26, top: 0, bottom: 0 })
                .show(ui, |ui| {
                    egui::Frame::new()
                        .fill(p.accent_soft)
                        .stroke(Stroke::new(1.0, p.accent))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "PowerWheel {} available",
                                        upd.latest_version.as_deref().unwrap_or("")
                                    ))
                                    .font(font_medium(12.5))
                                    .color(p.ink),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if compact_button(ui, p, "View", true).clicked() {
                                        core.send_cmd(AppCommand::OpenSettings(Some("about".into())));
                                    }
                                });
                            });
                        });
                });
            ui.add_space(10.0);
        }

    // Header padded inside so Queue ScrollArea below hugs the exact right window edge
    egui::Frame::new()
        .inner_margin(egui::Margin { left: 0, right: 26, top: 0, bottom: 0 })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Queue").font(font_semibold(17.0)).color(p.ink));
                if !state.entries.is_empty() {
                    let total: u64 = state.entries.iter().map(|e| e.size).sum();
                    ui.label(
                        egui::RichText::new(format!("{} files · {}", state.entries.len(), format_bytes(total)))
                            .size(12.0)
                            .color(p.ink_muted),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_button(ui, p, "+ Add files", true).clicked() {
                        pick_files_for_batch(core);
                    }
                    if !state.entries.is_empty() && secondary_button(ui, p, "Clear", true).clicked() {
                        state.clear();
                    }
                });
            });
        });

    ui.add_space(12.0);

    let target_label = selected_target_label(state);
    let active_jobs = core.runner.snapshot().jobs;

    if state.entries.is_empty() && active_jobs.is_empty() {
        let mut avail = ui.available_size();
        avail.x = (avail.x - 26.0).max(100.0);
        let (rect, _) = ui.allocate_exact_size(avail, Sense::hover());
        if state.drag_hover {
            ui.painter().rect_filled(rect, 12.0, p.accent_soft);
            ui.painter().rect_stroke(
                rect,
                12.0,
                Stroke::new(1.5, p.accent),
                StrokeKind::Inside,
            );
        }
        let center = rect.center();
        let tile = Rect::from_center_size(Pos2::new(center.x, center.y - 54.0), Vec2::splat(38.0));
        ui.painter().rect_filled(tile, 9.0, p.card);
        ui.painter()
            .rect_stroke(tile, 9.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
        paint_icon(
            ui.painter(),
            Rect::from_center_size(tile.center(), Vec2::splat(18.0)),
            "upload",
            p.accent,
            1.7,
        );
        ui.painter().text(
            Pos2::new(center.x, center.y - 12.0),
            Align2::CENTER_CENTER,
            format!("Drop files or folders to convert to {target_label}"),
            font_medium(16.0),
            p.ink,
        );
        // Format chips
        let chips = ["PNG", "JPG", "HEIC", "PDF", "MP4", "WAV"];
        let chip_w = 42.0;
        let gap = 6.0;
        let total_w = chips.len() as f32 * chip_w + (chips.len() - 1) as f32 * gap;
        let mut x = center.x - total_w * 0.5;
        for c in chips {
            let cr = Rect::from_min_size(Pos2::new(x, center.y + 12.0), Vec2::new(chip_w, 22.0));
            ui.painter().rect_filled(cr, 5.0, p.surface_high);
            ui.painter().text(
                cr.center(),
                Align2::CENTER_CENTER,
                c,
                FontId::proportional(10.5),
                p.ink_muted,
            );
            x += chip_w + gap;
        }
        let btn_area = Rect::from_center_size(Pos2::new(center.x, center.y + 62.0), Vec2::new(150.0, 34.0));
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(btn_area));
        bui.centered_and_justified(|ui| {
            if secondary_button_icon(ui, p, "folder", "Browse files", true).clicked() {
                pick_files_for_batch(core);
            }
        });
    } else {
        egui::ScrollArea::vertical()
            .id_salt("batch_queue_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin { left: 0, right: 26, top: 0, bottom: 8 })
                    .show(ui, |ui| {
                // Active/recent jobs section
                if !active_jobs.is_empty() {
                    ui.label(egui::RichText::new("ACTIVE JOBS").size(10.5).color(p.ink_subtle));
                    ui.add_space(4.0);
                    for job in &active_jobs {
                        egui::Frame::new()
                            .fill(p.card)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(job_display_title(job))
                                                .size(13.0)
                                                .color(p.ink),
                                        );
                                        ui.label(
                                            egui::RichText::new(job_display_detail(job))
                                                .size(11.5)
                                                .color(if matches!(job.status, JobStatus::Failed { .. }) {
                                                    p.error
                                                } else {
                                                    p.ink_muted
                                                }),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        match job.status {
                                            JobStatus::Done => {
                                                if let Some((delta, saved)) =
                                                    format_size_delta(job.input_bytes, job.output_bytes)
                                                {
                                                    badge_pill(
                                                        ui,
                                                        &delta,
                                                        if saved { p.success_bg } else { p.surface_high },
                                                        if saved { p.success } else { p.ink_muted },
                                                    );
                                                }
                                                if !job.outputs.is_empty() {
                                                    if compact_button(ui, p, "Show", true).clicked() {
                                                        let pbs: Vec<PathBuf> =
                                                            job.outputs.iter().map(PathBuf::from).collect();
                                                        let _ = crate::operations::file_actions::reveal_in_explorer(&pbs);
                                                    }
                                                    if compact_button(ui, p, "Open", true).clicked() {
                                                        let _ = open::that(&job.outputs[0]);
                                                    }
                                                }
                                            }
                                            JobStatus::Running | JobStatus::Waiting => {
                                                let pct = (job.progress * 100.0).round() as i32;
                                                ui.label(
                                                    egui::RichText::new(format!("{pct}%"))
                                                        .font(font_medium(12.0))
                                                        .color(p.accent_text),
                                                );
                                                if compact_button(ui, p, "Cancel", true).clicked() {
                                                    core.runner.cancel_job(&job.id);
                                                }
                                            }
                                            _ => {}
                                        }
                                    });
                                });
                                if matches!(job.status, JobStatus::Running | JobStatus::Waiting) {
                                    ui.add_space(4.0);
                                    let bar = egui::ProgressBar::new(job.progress as f32)
                                        .desired_height(4.0)
                                        .fill(p.accent);
                                    ui.add(bar);
                                }
                            });
                        ui.add_space(5.0);
                    }
                    ui.add_space(10.0);
                }

                // Queued files rows
                let mut remove_idx = None;
                for (idx, entry) in state.entries.iter().enumerate() {
                    let row = egui::Frame::new()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let icon = entry
                                    .format
                                    .map(|f| f.category().symbol())
                                    .unwrap_or("file-text");
                                let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                paint_icon(ui.painter(), ir, icon, p.ink_muted, 1.5);
                                ui.label(egui::RichText::new(&entry.name).size(13.0).color(p.ink));
                                if let Some(fmt) = entry.format {
                                    badge_pill(ui, fmt.display_name(), p.surface_high, p.ink_muted);
                                }
                                if let Some(ref err) = entry.error {
                                    badge_pill(ui, err, p.error_bg, p.error);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icon_button(ui, p, "close", 24.0, "Remove").clicked() {
                                        remove_idx = Some(idx);
                                    }
                                    ui.label(
                                        egui::RichText::new(format_bytes(entry.size))
                                            .size(12.0)
                                            .monospace()
                                            .color(p.ink_muted),
                                    );
                                });
                            });
                        });
                    let _ = row;
                    ui.add_space(4.0);
                }
                if let Some(i) = remove_idx {
                    state.remove_at(i);
                }
                    });
            });
    }
}

fn render_tools_main(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut BatchUiState,
    p: &Palette,
) {
    // Header padded inside so ScrollArea below hugs the exact right window edge
    egui::Frame::new()
        .inner_margin(egui::Margin { left: 0, right: 26, top: 0, bottom: 0 })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Tools").font(font_semibold(17.0)).color(p.ink));
                if !state.entries.is_empty() {
                    badge_pill(
                        ui,
                        &format!("{} file(s) ready", state.entries.len()),
                        p.accent_soft,
                        p.accent_text,
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_button(ui, p, "+ Add files", true).clicked() {
                        pick_files_for_batch(core);
                    }
                    ui.add_space(8.0);
                    search_input(ui, p, &mut state.tool_filter, "Filter tools...", 210.0);
                });
            });
        });

    ui.add_space(12.0);

    let filter = state.tool_filter.trim().to_lowercase();
    let sections = ["IMAGE", "VIDEO & AUDIO", "PDF & BATCH"];

    egui::ScrollArea::vertical()
        .id_salt("tools_catalog_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin { left: 0, right: 26, top: 0, bottom: 12 })
                .show(ui, |ui| {
                    for section in sections {
                let matching: Vec<&CatalogEntry> = TOOL_CATALOG
                    .iter()
                    .filter(|e| e.section == section)
                    .filter(|e| state.tool_category == ToolCategoryId::All || e.category == state.tool_category)
                    .filter(|e| {
                        filter.is_empty()
                            || e.label.to_lowercase().contains(&filter)
                            || e.keywords.contains(&filter)
                    })
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(section).font(font_semibold(11.0)).color(p.ink_subtle));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{}", matching.len()))
                                .font(font_medium(11.0))
                                .color(p.ink_subtle),
                        );
                    });
                });
                ui.add_space(6.0);

                let avail_w = ui.available_width();
                let cols = if avail_w >= 580.0 { 3 } else if avail_w >= 380.0 { 2 } else { 1 };
                let gap = 8.0;
                let tile_w = (avail_w - gap * (cols - 1) as f32) / cols as f32;

                for chunk in matching.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for entry in chunk {
                            let selected = state.selected_tool_id == entry.id;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(tile_w, 46.0), Sense::click());
                            let fill = if selected {
                                p.card
                            } else if resp.hovered() {
                                p.surface_high
                            } else {
                                p.card
                            };
                            let border = if selected {
                                p.accent
                            } else if resp.hovered() {
                                p.ink_subtle
                            } else {
                                p.border
                            };
                            ui.painter().rect_filled(rect, 8.0, fill);
                            ui.painter().rect_stroke(
                                rect,
                                8.0,
                                Stroke::new(1.0, border),
                                StrokeKind::Inside,
                            );
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(rect.left() + 20.0, rect.center().y),
                                    Vec2::splat(15.0),
                                ),
                                entry.icon,
                                if selected { p.accent_text } else { p.ink_muted },
                                1.5,
                            );
                            ui.painter().text(
                                Pos2::new(rect.left() + 36.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                entry.label,
                                font_medium(12.5),
                                p.ink,
                            );
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                state.selected_tool_id = entry.id;
                            }
                            if resp.double_clicked() {
                                launch_selected_tool(core, state, entry);
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
                ui.add_space(10.0);
            }
                });
        });
}

fn render_footer(ui: &mut Ui, core: &Arc<AppCore>, state: &mut BatchUiState, p: &Palette) {
    let mut loc = crate::read_or_recover(&core.settings).output_location;
    let prev = loc;
    let options = &[
        (OutputLocation::BesideOriginal, "Beside original"),
        (OutputLocation::Downloads, "Downloads"),
        (OutputLocation::Desktop, "Desktop"),
        (OutputLocation::Custom, "Custom folder"),
    ];
    let cur_label = options
        .iter()
        .find(|(v, _)| *v == loc)
        .map(|(_, l)| *l)
        .unwrap_or("Beside original");

    let label_galley = ui
        .painter()
        .layout_no_wrap("Output:".into(), font_medium(12.0), p.ink_muted);
    let val_galley = ui
        .painter()
        .layout_no_wrap(cur_label.into(), font_medium(12.5), p.ink);
    let pill_w = 12.0 + 14.0 + 8.0 + label_galley.size().x + 8.0 + val_galley.size().x + 8.0 + 14.0 + 12.0;
    let (pill_rect, pill_resp) = ui.allocate_exact_size(Vec2::new(pill_w, 34.0), Sense::click());
    let pop_id = ui.make_persistent_id("batch_out_loc");
    let is_open = egui::Popup::is_id_open(ui.ctx(), pop_id);
    let fill = if pill_resp.hovered() || is_open {
        p.surface_high
    } else {
        p.card
    };
    let border = if is_open {
        p.accent
    } else if pill_resp.hovered() {
        p.ink_subtle
    } else {
        p.border
    };
    ui.painter().rect_filled(pill_rect, 7.0, fill);
    ui.painter()
        .rect_stroke(pill_rect, 7.0, Stroke::new(1.0, border), StrokeKind::Inside);

    let mut x = pill_rect.left() + 12.0;
    let cy = pill_rect.center().y;
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(x + 7.0, cy), Vec2::splat(14.0)),
        "folder",
        p.ink_muted,
        1.5,
    );
    x += 14.0 + 8.0;
    ui.painter().text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        "Output:",
        font_medium(12.0),
        p.ink_muted,
    );
    x += label_galley.size().x + 8.0;
    ui.painter().text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        cur_label,
        font_medium(12.5),
        p.ink,
    );
    x += val_galley.size().x + 8.0;
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(x + 7.0, cy + 0.5), Vec2::splat(14.0)),
        "chevron-down",
        p.ink_muted,
        1.6,
    );
    if pill_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // Note: `Popup::from_toggle_button_response(&pill_resp)` already handles toggle on click!
    // Calling `Popup::toggle_id` manually here caused a double-toggle no-op.
    egui::Popup::from_toggle_button_response(&pill_resp)
        .id(pop_id)
        .show(|ui| {
            ui.set_width(pill_w.max(180.0));
            for &(val, label) in options {
                let selected = loc == val;
                let (row_r, row_resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                if selected {
                    ui.painter().rect_filled(row_r, 6.0, p.accent_soft);
                } else if row_resp.hovered() {
                    ui.painter().rect_filled(row_r, 6.0, p.surface_high);
                }
                ui.painter().text(
                    Pos2::new(row_r.left() + 10.0, row_r.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    if selected { font_medium(12.5) } else { FontId::proportional(12.5) },
                    if selected { p.accent_text } else { p.ink },
                );
                if selected {
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(
                            Pos2::new(row_r.right() - 14.0, row_r.center().y),
                            Vec2::splat(14.0),
                        ),
                        "check",
                        p.accent_text,
                        1.8,
                    );
                }
                if row_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if row_resp.clicked() {
                    loc = val;
                    egui::Popup::close_id(ui.ctx(), pop_id);
                }
            }
        });
    if loc != prev {
        let mut cfg = crate::read_or_recover(&core.settings).clone();
        cfg.output_location = loc;
        if loc == OutputLocation::Custom && cfg.custom_output_dir.trim().is_empty() {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Choose output folder")
                .pick_folder()
            {
                cfg.custom_output_dir = dir.to_string_lossy().to_string();
            } else {
                cfg.output_location = prev;
            }
        }
        let _ = core.save_settings(cfg);
    }

    if let Some((msg, _)) = &state.toast {
        ui.add_space(10.0);
        badge_pill(ui, msg, p.success_bg, p.success);
    }

    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        match state.mode {
            BatchMode::Convert => {
                let target = selected_target_label(state);
                let label = if state.entries.is_empty() {
                    format!("Convert to {target}")
                } else {
                    format!(
                        "Convert {} {} to {target}",
                        state.entries.len(),
                        if state.entries.len() == 1 { "File" } else { "Files" }
                    )
                };
                let enabled = state.entries.is_empty() || !state.conversion_items.is_empty();
                if accent_button(ui, p, &label, enabled, 148.0).clicked() && enabled {
                    if state.entries.is_empty() {
                        pick_files_for_batch(core);
                    } else {
                        let paths: Vec<String> = state.entries.iter().map(|e| e.path.clone()).collect();
                        if let Some(item) = state
                            .conversion_items
                            .iter()
                            .find(|i| i.id == state.selected_convert_id)
                            .cloned()
                        {
                            core.dispatch_radial_action(item.action, paths);
                            state.toast = Some(("Queued conversion job".into(), std::time::Instant::now()));
                        }
                    }
                }
            }
            BatchMode::Tools => {
                if let Some(entry) = TOOL_CATALOG.iter().find(|t| t.id == state.selected_tool_id) {
                    let label = format!("Open {}", entry.label);
                    if accent_button(ui, p, &label, true, 148.0).clicked() {
                        launch_selected_tool(core, state, entry);
                    }
                }
            }
        }
    });
}

fn selected_target_label(state: &BatchUiState) -> String {
    if let Some(it) = state
        .conversion_items
        .iter()
        .find(|i| i.id == state.selected_convert_id)
    {
        return it.label.clone();
    }
    state
        .selected_convert_id
        .strip_prefix("convert:")
        .unwrap_or("WEBP")
        .to_uppercase()
}

fn launch_selected_tool(core: &Arc<AppCore>, state: &mut BatchUiState, entry: &CatalogEntry) {
    let paths: Vec<String> = if state.entries.is_empty() {
        let mut dlg = rfd::FileDialog::new().set_title(format!("Select files for {}", entry.label));
        if let Some(tool) = entry.tool {
            match tool {
                ToolID::EditImage
                | ToolID::CropImage
                | ToolID::ResizeImage
                | ToolID::FrameImage
                | ToolID::RedactImage
                | ToolID::RotateImage
                | ToolID::CreatePDF
                | ToolID::CreateCollage => {
                    dlg = dlg.add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "tiff", "avif", "heic", "svg"]);
                }
                ToolID::AnnotatePDF | ToolID::MergePDF | ToolID::OrganizePDF | ToolID::SplitPDF => {
                    dlg = dlg.add_filter("PDF & Images", &["pdf", "png", "jpg", "jpeg", "webp"]);
                }
                ToolID::TrimVideo
                | ToolID::SplitVideo
                | ToolID::CropVideo
                | ToolID::ChangeVideoSpeed
                | ToolID::VideoSnapshots
                | ToolID::JoinVideos
                | ToolID::RedactVideo
                | ToolID::MuteVideo
                | ToolID::RotateVideo => {
                    dlg = dlg.add_filter("Videos", &["mp4", "mov", "mkv", "webm", "avi", "wmv", "gif"]);
                }
                ToolID::TrimAudio
                | ToolID::NormalizeAudio
                | ToolID::RedactAudio
                | ToolID::AudioToVideo
                | ToolID::AudioChannels
                | ToolID::JoinAudio
                | ToolID::FadeAudio => {
                    dlg = dlg.add_filter("Audio", &["mp3", "m4a", "wav", "flac", "ogg", "opus", "aac", "aiff"]);
                }
                ToolID::ShiftSubtitles => {
                    dlg = dlg.add_filter("Subtitles", &["srt", "vtt", "ass"]);
                }
                _ => {}
            }
        }
        dlg.pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect()
    } else {
        state.entries.iter().map(|e| e.path.clone()).collect()
    };

    if paths.is_empty() {
        return;
    }

    if let Some(tool) = entry.tool {
        if tool == ToolID::MuteVideo {
            core.dispatch_radial_action(RadialAction::Tool { tool }, paths);
            state.toast = Some(("Muting video…".into(), std::time::Instant::now()));
        } else {
            core.send_cmd(AppCommand::OpenTool { tool, files: paths });
        }
    } else if let Some(action) = entry.action {
        let pbs: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        match action {
            FileActionId::Duplicate | FileActionId::Hash => {
                core.dispatch_radial_action(RadialAction::FileAction { action }, paths);
                state.toast = Some((
                    if action == FileActionId::Hash {
                        "SHA-256 copied!".into()
                    } else {
                        "Duplicating files…".into()
                    },
                    std::time::Instant::now(),
                ));
            }
            _ => {
                let _ = crate::operations::file_actions::run_file_action(action, &pbs);
                state.toast = Some(("Done".into(), std::time::Instant::now()));
            }
        }
    }
}

fn pick_files_for_batch(core: &Arc<AppCore>) {
    let core_c = core.clone();
    std::thread::spawn(move || {
        if let Some(picked) = rfd::FileDialog::new()
            .set_title("Add files to PowerWheel")
            .pick_files()
        {
            let list: Vec<String> = picked
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            core_c.send_cmd(AppCommand::AddBatchFiles(list));
        }
    });
}
