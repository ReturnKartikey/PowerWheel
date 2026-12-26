use crate::app::AppCore;
use crate::engines::subtitle_engine;
use crate::models::{FileFormat, MetadataField};
use crate::operations::{compressor, metadata_ops};
use crate::paths::{file_name, StagedOutput};
use crate::settings::{AppSettings, CompressionPreset};
use crate::ui::theme::Palette;
use crate::ui::tools::{image_tool_output_format, make_tool_dest};
use crate::ui::widgets::{
    badge_pill, card_frame, estimate_compressed_size, format_bytes, secondary_button,
    segmented_toggle, toggle_switch,
};
use egui::{Align, Layout, Ui};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

// -------- Compress Tool --------

pub struct CompressState {
    pub preset: CompressionPreset,
    pub resize_long_edge: u32,
    pub use_target_mb: bool,
    pub target_mb: f32,
    pub total_bytes: u64,
    pub is_pdf: bool,
}

impl CompressState {
    pub fn new(files: &[String], cfg: &AppSettings) -> Self {
        let total_bytes: u64 = files
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .sum();
        let is_pdf = files
            .iter()
            .any(|p| FileFormat::detect(std::path::Path::new(p)) == Some(FileFormat::Pdf));
        Self {
            preset: cfg.compression_preset,
            resize_long_edge: cfg.compression_resize_long_edge,
            use_target_mb: false,
            target_mb: ((total_bytes as f32 / (1024.0 * 1024.0)) * 0.5).clamp(0.2, 50.0),
            total_bytes,
            is_pdf,
        }
    }
}

pub fn ui_compress(ui: &mut Ui, st: &mut CompressState, p: &Palette) {
    ui.label(egui::RichText::new("Compression Profile").size(16.0).color(p.ink));
    ui.add_space(6.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Preset").color(p.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                segmented_toggle(
                    ui,
                    p,
                    &mut st.preset,
                    &[
                        (CompressionPreset::Balanced, "Balanced"),
                        (CompressionPreset::Strong, "Strong"),
                    ],
                );
            });
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Resize long edge").color(p.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                segmented_toggle(
                    ui,
                    p,
                    &mut st.resize_long_edge,
                    &[(0, "Original"), (2560, "2560px"), (1920, "1920px"), (1280, "1280px")],
                );
            });
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Target file size cap").color(p.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                toggle_switch(ui, p, &mut st.use_target_mb);
            });
        });
        if st.use_target_mb {
            ui.add_space(6.0);
            ui.add(
                egui::Slider::new(&mut st.target_mb, 0.1..=100.0)
                    .logarithmic(true)
                    .suffix(" MB")
                    .text("Max size"),
            );
        }
    });
    ui.add_space(12.0);
    let cap = if st.use_target_mb {
        Some((st.target_mb * 1024.0 * 1024.0) as u64)
    } else {
        None
    };
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Original total").color(p.ink_muted));
            ui.label(
                egui::RichText::new(format_bytes(st.total_bytes))
                    .monospace()
                    .color(p.ink),
            );
            if let Some(est) = estimate_compressed_size(
                st.total_bytes,
                st.preset == CompressionPreset::Strong,
                st.resize_long_edge,
                cap,
                st.is_pdf,
            ) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge_pill(ui, &est, p.accent_soft, p.accent_text);
                });
            }
        });
    });
}

pub fn run_compress(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &CompressState,
) {
    let target_bytes = if st.use_target_mb {
        Some((st.target_mb * 1024.0 * 1024.0).round() as u64)
    } else {
        None
    };
    let pdf_dpi = cfg.pdf_compression_dpi as f32;
    for raw in files {
        let src = PathBuf::from(raw);
        let fmt = compressor::output_format(&src, &cfg.ffmpeg_path);
        let dest = make_tool_dest(cfg, &src, "compressed", fmt.file_extension());
        let detail = file_name(&src);
        let ff = cfg.ffmpeg_path.clone();
        let hw = cfg.hw_accel;
        let preset = st.preset;
        let edge = st.resize_long_edge;
        let in_bytes = std::fs::metadata(&src).map(|m| m.len()).ok();
        core.runner.enqueue_with_input_bytes(
            "Compressing",
            &detail,
            "compress",
            in_bytes,
            Box::new(move |cancel, prog| {
                let staged = StagedOutput::new(&dest)?;
                compressor::compress_with_hw_options(
                    &src,
                    preset,
                    edge,
                    target_bytes,
                    pdf_dpi,
                    &staged.stage_path,
                    &ff,
                    hw,
                    cancel,
                    prog,
                )?;
                Ok(vec![staged.publish()?])
            }),
        );
    }
}

// -------- Metadata Editor Tool --------

pub struct MetadataState {
    pub fields: Arc<Mutex<Vec<MetadataField>>>,
    pub loading: Arc<Mutex<bool>>,
    pub remove_all: bool,
    pub remove_sensitive: bool,
}

impl MetadataState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let fields = Arc::new(Mutex::new(Vec::new()));
        let loading = Arc::new(Mutex::new(true));
        if let Some(first) = files.first().cloned() {
            let f_arc = fields.clone();
            let l_arc = loading.clone();
            let ff = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
            let core_c = core.clone();
            core.rt.spawn_blocking(move || {
                let data = metadata_ops::read_metadata(std::path::Path::new(&first), &ff);
                *crate::lock_or_recover(&f_arc) = data;
                *crate::lock_or_recover(&l_arc) = false;
                core_c.request_repaint();
            });
        }
        Self {
            fields,
            loading,
            remove_all: false,
            remove_sensitive: false,
        }
    }
}

pub fn ui_metadata(ui: &mut Ui, st: &mut MetadataState, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Privacy Options").size(15.0).color(p.ink));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            toggle_switch(ui, p, &mut st.remove_all);
            ui.label(egui::RichText::new("Strip all").size(12.0).color(p.ink_muted));
            ui.add_space(12.0);
            toggle_switch(ui, p, &mut st.remove_sensitive);
            ui.label(egui::RichText::new("Strip GPS/EXIF").size(12.0).color(p.ink_muted));
        });
    });
    ui.add_space(8.0);
    if *crate::lock_or_recover(&st.loading) {
        ui.label(egui::RichText::new("Reading metadata…").color(p.ink_muted));
        return;
    }
    let mut fields = crate::lock_or_recover(&st.fields);
    if fields.is_empty() {
        ui.label(egui::RichText::new("No metadata tags detected.").color(p.ink_muted));
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("meta_fields_scroll")
        .show(ui, |ui| {
            for f in fields.iter_mut() {
                card_frame(p).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        badge_pill(ui, &f.group, p.surface_high, p.ink_muted);
                        if f.sensitive {
                            badge_pill(ui, "Sensitive", p.warning_bg, p.warning);
                        }
                        ui.label(egui::RichText::new(&f.key).size(12.5).color(p.ink));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if f.editable && !st.remove_all {
                                ui.add(egui::TextEdit::singleline(&mut f.value).desired_width(240.0));
                            } else {
                                ui.label(egui::RichText::new(&f.value).size(12.0).color(p.ink_muted));
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
        });
}

pub fn run_metadata(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &MetadataState,
) {
    let edits = crate::lock_or_recover(&st.fields).clone();
    let rm_all = st.remove_all;
    let rm_sens = st.remove_sensitive;
    for raw in files {
        let src = PathBuf::from(raw);
        let suffix = if rm_all { "clean" } else { "edited" };
        let ext = match FileFormat::detect(&src) {
            Some(f) if f.category() == crate::models::FormatCategory::Image => {
                image_tool_output_format(&src).file_extension()
            }
            _ => src.extension().and_then(|e| e.to_str()).unwrap_or("bin"),
        };
        let dest = make_tool_dest(cfg, &src, suffix, ext);
        let detail = file_name(&src);
        let ff = cfg.ffmpeg_path.clone();
        let edits_c = edits.clone();
        core.runner.enqueue(
            "Editing metadata",
            &detail,
            "tag",
            Box::new(move |cancel, prog| {
                let staged = StagedOutput::new(&dest)?;
                metadata_ops::write_metadata(
                    &src,
                    &edits_c,
                    rm_all,
                    rm_sens,
                    &staged.stage_path,
                    &ff,
                    cancel,
                    prog,
                )?;
                Ok(vec![staged.publish()?])
            }),
        );
    }
}

// -------- Shift Subtitles Tool --------

pub struct SubtitleState {
    pub offset_ms: i64,
    pub strip_formatting: bool,
}

impl SubtitleState {
    pub fn new() -> Self {
        Self {
            offset_ms: 0,
            strip_formatting: false,
        }
    }
}

impl Default for SubtitleState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn ui_subtitles(
    ui: &mut Ui,
    files: &[String],
    core: &Arc<AppCore>,
    st: &mut SubtitleState,
    p: &Palette,
) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new("Timing Offset (ms)").size(14.0).color(p.ink));
        ui.add_space(6.0);
        ui.add(egui::Slider::new(&mut st.offset_ms, -60_000..=60_000).suffix(" ms"));
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for delta in [-5000, -1000, -250, 250, 1000, 5000] {
                let lbl = if delta > 0 { format!("+{delta}ms") } else { format!("{delta}ms") };
                if secondary_button(ui, p, &lbl, true).clicked() {
                    st.offset_ms += delta;
                }
            }
            if secondary_button(ui, p, "Reset", true).clicked() {
                st.offset_ms = 0;
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Strip HTML/ASS formatting tags").color(p.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                toggle_switch(ui, p, &mut st.strip_formatting);
            });
        });
    });
    ui.add_space(10.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new("Quick Actions").size(13.5).color(p.ink));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if secondary_button(ui, p, "Re-encode to UTF-8", true).clicked() {
                let cfg = crate::read_or_recover(&core.settings).clone();
                for raw in files {
                    let src = PathBuf::from(raw);
                    let Some(fmt) = FileFormat::detect(&src) else { continue };
                    let dest = make_tool_dest(&cfg, &src, "utf8", fmt.file_extension());
                    let detail = file_name(&src);
                    core.runner.enqueue(
                        "Converting to UTF-8",
                        &detail,
                        "clock",
                        Box::new(move |_, prog| {
                            let staged = StagedOutput::new(&dest)?;
                            subtitle_engine::reencode_utf8(&src, &staged.stage_path)?;
                            prog(1.0);
                            Ok(vec![staged.publish()?])
                        }),
                    );
                }
            }
            if files.len() >= 2 && secondary_button(ui, p, "Merge Bilingual (first 2)", true).clicked() {
                let cfg = crate::read_or_recover(&core.settings).clone();
                let first = PathBuf::from(&files[0]);
                let second = PathBuf::from(&files[1]);
                let fmt = FileFormat::detect(&first).unwrap_or(FileFormat::Srt);
                let dest = make_tool_dest(&cfg, &first, "bilingual", fmt.file_extension());
                let detail = format!("{} + {}", file_name(&first), file_name(&second));
                core.runner.enqueue(
                    "Merging",
                    &detail,
                    "clock",
                    Box::new(move |_, prog| {
                        let staged = StagedOutput::new(&dest)?;
                        subtitle_engine::merge_bilingual(&first, &second, fmt, &staged.stage_path)?;
                        prog(1.0);
                        Ok(vec![staged.publish()?])
                    }),
                );
            }
        });
    });
}

pub fn run_shift_subtitles(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &SubtitleState,
) {
    let off = st.offset_ms;
    let strip = st.strip_formatting;
    let suffix = if off == 0 && strip {
        "cleaned".to_string()
    } else if off >= 0 {
        format!("+{off}ms")
    } else {
        format!("{off}ms")
    };
    for raw in files {
        let src = PathBuf::from(raw);
        let Some(fmt) = FileFormat::detect(&src) else { continue };
        let dest = make_tool_dest(cfg, &src, &suffix, fmt.file_extension());
        let detail = file_name(&src);
        core.runner.enqueue(
            "Shifting subtitles",
            &detail,
            "clock",
            Box::new(move |_, prog| {
                let staged = StagedOutput::new(&dest)?;
                subtitle_engine::shift_file(&src, fmt, off, strip, &staged.stage_path)?;
                prog(1.0);
                Ok(vec![staged.publish()?])
            }),
        );
    }
}
