use crate::app::AppCore;
use crate::engines::ffmpeg;
use crate::models::{FileFormat, MediaInfoData, RectNorm, RedactionBox, RedactionStyle};
use crate::operations::video_ops;
use crate::paths::{file_name, stripped_base_name, unique_directory, StagedOutput};
use crate::settings::AppSettings;
use crate::ui::theme::Palette;
use crate::ui::tools::image_tools::interactive_rect_overlay;
use crate::ui::tools::make_tool_dest;
use crate::ui::widgets::{
    badge_pill, card_frame, compact_button, dynamic_image_to_texture, format_timecode,
    icon_button, secondary_button, segmented_toggle, toggle_switch,
};
use egui::{Align, Color32, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2};
use image::DynamicImage;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

fn spawn_probe(path: String, core: &Arc<AppCore>, slot: Arc<Mutex<Option<MediaInfoData>>>) {
    let ff = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
    let core_c = core.clone();
    core.rt.spawn_blocking(move || {
        let info = video_ops::probe_media_info(Path::new(&path), &ff);
        *crate::lock_or_recover(&slot) = Some(info);
        core_c.request_repaint();
    });
}

fn spawn_frame(
    path: String,
    sec: f64,
    core: &Arc<AppCore>,
    slot: Arc<Mutex<Option<DynamicImage>>>,
) {
    let ff = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
    let core_c = core.clone();
    core.rt.spawn_blocking(move || {
        if let Ok(mut img) = video_ops::snapshot(Path::new(&path), sec, &ff) {
            if img.width().max(img.height()) > 900 {
                img = img.resize(900, 900, image::imageops::FilterType::Triangle);
            }
            *crate::lock_or_recover(&slot) = Some(img);
            core_c.request_repaint();
        }
    });
}

fn draw_tex_stage(ui: &mut Ui, tex: Option<&TextureHandle>, p: &Palette, rect: Rect) -> Option<Rect> {
    ui.painter().rect_filled(rect, 8.0, p.stage_bg);
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    let Some(tex) = tex else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Loading video frame (FFmpeg)…",
            egui::FontId::proportional(13.0),
            p.ink_muted,
        );
        return None;
    };
    let ts = tex.resolution_vec2();
    let s = ((rect.width() - 20.0) / ts.x.max(1.0)).min((rect.height() - 20.0) / ts.y.max(1.0));
    let ir = Rect::from_center_size(rect.center(), ts * s);
    ui.painter().image(
        tex.id(),
        ir,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    Some(ir)
}

// -------- Trim Video --------

pub struct TrimVideoState {
    pub info_in: Arc<Mutex<Option<MediaInfoData>>>,
    pub info: MediaInfoData,
    pub start: f64,
    pub end: f64,
    pub frame_in: Arc<Mutex<Option<DynamicImage>>>,
    pub tex: Option<TextureHandle>,
}

impl TrimVideoState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let info_in = Arc::new(Mutex::new(None));
        let frame_in = Arc::new(Mutex::new(None));
        if let Some(first) = files.first().cloned() {
            spawn_probe(first.clone(), core, info_in.clone());
            spawn_frame(first, 0.2, core, frame_in.clone());
        }
        Self {
            info_in,
            info: MediaInfoData { duration: 10.0, ..Default::default() },
            start: 0.0,
            end: 10.0,
            frame_in,
            tex: None,
        }
    }
}

pub fn ui_trim_video(
    ui: &mut Ui,
    ctx: &egui::Context,
    core: &Arc<AppCore>,
    files: &[String],
    st: &mut TrimVideoState,
    p: &Palette,
) {
    if let Some(info) = crate::lock_or_recover(&st.info_in).take() {
        let d = info.duration.max(0.5);
        st.info = info;
        st.end = d;
    }
    if let Some(img) = crate::lock_or_recover(&st.frame_in).take() {
        st.tex = Some(dynamic_image_to_texture(ctx, "trim_vid_frame", &img));
    }
    let dur = st.info.duration.max(0.5);
    let (sr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), (ui.available_height() - 110.0).max(180.0)), Sense::hover());
    draw_tex_stage(ui, st.tex.as_ref(), p, sr);
    ui.add_space(10.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("Start: {}", format_timecode(st.start, true))).color(p.ink));
            if ui.add(egui::Slider::new(&mut st.start, 0.0..=(st.end - 0.1).max(0.0)).suffix(" s")).drag_stopped()
                && let Some(f) = files.first().cloned() {
                    spawn_frame(f, st.start, core, st.frame_in.clone());
                }
            ui.add_space(16.0);
            ui.label(egui::RichText::new(format!("End: {}", format_timecode(st.end, true))).color(p.ink));
            if ui.add(egui::Slider::new(&mut st.end, (st.start + 0.1).min(dur)..=dur).suffix(" s")).drag_stopped()
                && let Some(f) = files.first().cloned() {
                    spawn_frame(f, (st.end - 0.1).max(0.0), core, st.frame_in.clone());
                }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge_pill(ui, &format!("Clip: {}", format_timecode((st.end - st.start).max(0.0), true)), p.accent_soft, p.accent_text);
            });
        });
    });
}

pub fn run_trim_video(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &TrimVideoState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let dest = make_tool_dest(cfg, &src, "trimmed", ext);
    let detail = file_name(&src);
    let (s, e, ff, hw) = (st.start, st.end, cfg.ffmpeg_path.clone(), cfg.hw_accel);
    core.runner.enqueue(
        "Trimming",
        &detail,
        "scissors",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            video_ops::trim_with_accel(&src, s, e, &staged.stage_path, &ff, hw, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Crop Video --------

pub struct CropVideoState {
    pub info_in: Arc<Mutex<Option<MediaInfoData>>>,
    pub info: MediaInfoData,
    pub frame_in: Arc<Mutex<Option<DynamicImage>>>,
    pub tex: Option<TextureHandle>,
    pub rect_norm: [f32; 4],
    pub drag_start: Option<(f32, f32)>,
}

impl CropVideoState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let info_in = Arc::new(Mutex::new(None));
        let frame_in = Arc::new(Mutex::new(None));
        if let Some(first) = files.first().cloned() {
            spawn_probe(first.clone(), core, info_in.clone());
            spawn_frame(first, 0.5, core, frame_in.clone());
        }
        Self {
            info_in,
            info: MediaInfoData { width: 1920, height: 1080, ..Default::default() },
            frame_in,
            tex: None,
            rect_norm: [0.1, 0.1, 0.8, 0.8],
            drag_start: None,
        }
    }
}

pub fn ui_crop_video(ui: &mut Ui, ctx: &egui::Context, st: &mut CropVideoState, p: &Palette) {
    if let Some(i) = crate::lock_or_recover(&st.info_in).take() {
        st.info = i;
    }
    if let Some(img) = crate::lock_or_recover(&st.frame_in).take() {
        st.tex = Some(dynamic_image_to_texture(ctx, "crop_vid_frame", &img));
    }
    let w = (st.rect_norm[2] * st.info.width.max(2) as f32).round() as u32 & !1;
    let h = (st.rect_norm[3] * st.info.height.max(2) as f32).round() as u32 & !1;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Drag on frame to crop video").color(p.ink_muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            badge_pill(ui, &format!("{w} × {h}"), p.accent_soft, p.accent_text);
            if secondary_button(ui, p, "Reset", true).clicked() {
                st.rect_norm = [0.0, 0.0, 1.0, 1.0];
            }
        });
    });
    ui.add_space(6.0);
    let (sr, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    if let Some(ir) = draw_tex_stage(ui, st.tex.as_ref(), p, sr) {
        interactive_rect_overlay(ui, ir, &mut st.rect_norm, &mut st.drag_start, p.accent, "crop_vid_drag");
    }
}

pub fn run_crop_video(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &CropVideoState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let dest = make_tool_dest(cfg, &src, "cropped", "mp4");
    let detail = file_name(&src);
    let (iw, ih) = (st.info.width.max(2), st.info.height.max(2));
    let x = ((st.rect_norm[0] * iw as f32).round() as u32) & !1;
    let y = ((st.rect_norm[1] * ih as f32).round() as u32) & !1;
    let w = (((st.rect_norm[2] * iw as f32).round() as u32) & !1).max(2);
    let h = (((st.rect_norm[3] * ih as f32).round() as u32) & !1).max(2);
    let (ff, hw) = (cfg.ffmpeg_path.clone(), cfg.hw_accel);
    core.runner.enqueue(
        "Cropping",
        &detail,
        "crop",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            video_ops::crop_with_accel(&src, x, y, w, h, None, None, &staged.stage_path, &ff, hw, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Video Speed --------

pub struct VideoSpeedState {
    pub factor: f64,
    pub preserve_pitch: bool,
}

impl VideoSpeedState {
    pub fn new(_files: &[String], _core: &Arc<AppCore>) -> Self {
        Self { factor: 1.5, preserve_pitch: true }
    }
}

pub fn ui_video_speed(ui: &mut Ui, st: &mut VideoSpeedState, p: &Palette) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new("Playback Speed").size(14.5).color(p.ink));
        ui.add_space(6.0);
        ui.add(egui::Slider::new(&mut st.factor, 0.25..=4.0).suffix("×"));
        ui.horizontal_wrapped(|ui| {
            for s in [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0] {
                if secondary_button(ui, p, &format!("{s}×"), true).clicked() {
                    st.factor = s;
                }
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Preserve audio pitch").color(p.ink));
            toggle_switch(ui, p, &mut st.preserve_pitch);
        });
    });
}

pub fn run_video_speed(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &VideoSpeedState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let clean = format!("{:.2}", st.factor).trim_end_matches('0').trim_end_matches('.').to_string();
    let suffix = format!("{clean}x");
    let dest = make_tool_dest(cfg, &src, &suffix, "mp4");
    let detail = file_name(&src);
    let (factor, pitch, ff, hw) = (st.factor, st.preserve_pitch, cfg.ffmpeg_path.clone(), cfg.hw_accel);
    core.runner.enqueue(
        "Changing speed",
        &detail,
        "gauge",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            video_ops::change_speed_with_accel(&src, factor, pitch, &staged.stage_path, &ff, hw, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Join Videos --------

pub struct JoinVideosState {
    pub files: Vec<String>,
}

impl JoinVideosState {
    pub fn new(files: &[String]) -> Self { Self { files: files.to_vec() } }
}

pub fn ui_join_videos(ui: &mut Ui, st: &mut JoinVideosState, p: &Palette) {
    ui_reorder_list(ui, &mut st.files, p, "Videos", &["mp4", "mov", "mkv", "webm", "avi"]);
}

pub fn ui_reorder_list(ui: &mut Ui, files: &mut Vec<String>, p: &Palette, filter_name: &str, exts: &[&str]) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Clip Order").size(15.0).color(p.ink));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if secondary_button(ui, p, "+ Add files", true).clicked()
                && let Some(picked) = rfd::FileDialog::new().add_filter(filter_name, exts).pick_files() {
                    for f in picked {
                        files.push(f.to_string_lossy().to_string());
                    }
                }
        });
    });
    ui.add_space(6.0);
    let mut swap = None;
    let mut rm = None;
    let len = files.len();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, path) in files.iter().enumerate() {
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    badge_pill(ui, &format!("#{}", i + 1), p.surface_high, p.ink_muted);
                    ui.label(egui::RichText::new(file_name(Path::new(path))).color(p.ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, p, "close", 24.0, "Remove").clicked() { rm = Some(i); }
                        if i + 1 < len && icon_button(ui, p, "arrow-down", 24.0, "Move down").clicked() { swap = Some((i, i + 1)); }
                        if i > 0 && icon_button(ui, p, "arrow-up", 24.0, "Move up").clicked() { swap = Some((i, i - 1)); }
                    });
                });
            });
            ui.add_space(4.0);
        }
    });
    if let Some((a, b)) = swap { files.swap(a, b); }
    if let Some(i) = rm { files.remove(i); }
}

pub fn run_join_videos(core: &Arc<AppCore>, cfg: &AppSettings, st: &JoinVideosState) {
    if st.files.is_empty() { return; }
    let paths: Vec<PathBuf> = st.files.iter().map(PathBuf::from).collect();
    let dest = make_tool_dest(cfg, &paths[0], "joined", "mp4");
    let detail = format!("{} videos", paths.len());
    let (ff, hw) = (cfg.ffmpeg_path.clone(), cfg.hw_accel);
    core.runner.enqueue(
        "Joining",
        &detail,
        "link",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            video_ops::join_videos_with_accel(&paths, &staged.stage_path, &ff, hw, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Save Video Frames / Snapshots --------

pub struct SnapshotsState {
    pub info_in: Arc<Mutex<Option<MediaInfoData>>>,
    pub duration: f64,
    pub scrub: f64,
    pub times: Vec<f64>,
    pub format: FileFormat,
    pub frame_in: Arc<Mutex<Option<DynamicImage>>>,
    pub tex: Option<TextureHandle>,
}

impl SnapshotsState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let info_in = Arc::new(Mutex::new(None));
        let frame_in = Arc::new(Mutex::new(None));
        if let Some(first) = files.first().cloned() {
            spawn_probe(first.clone(), core, info_in.clone());
            spawn_frame(first, 0.5, core, frame_in.clone());
        }
        Self { info_in, duration: 10.0, scrub: 0.5, times: vec![0.5], format: FileFormat::Png, frame_in, tex: None }
    }
}

pub fn ui_snapshots(ui: &mut Ui, ctx: &egui::Context, core: &Arc<AppCore>, files: &[String], st: &mut SnapshotsState, p: &Palette) {
    if let Some(i) = crate::lock_or_recover(&st.info_in).take() { st.duration = i.duration.max(0.5); }
    if let Some(img) = crate::lock_or_recover(&st.frame_in).take() { st.tex = Some(dynamic_image_to_texture(ctx, "snap_vid_frame", &img)); }
    let (sr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), (ui.available_height() - 130.0).max(160.0)), Sense::hover());
    draw_tex_stage(ui, st.tex.as_ref(), p, sr);
    ui.add_space(8.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            if ui.add(egui::Slider::new(&mut st.scrub, 0.0..=st.duration).suffix(" s")).drag_stopped()
                && let Some(f) = files.first().cloned() { spawn_frame(f, st.scrub, core, st.frame_in.clone()); }
            if secondary_button(ui, p, "+ Mark frame", true).clicked() {
                st.times.push(st.scrub);
                st.times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            }
            let mut fidx = match st.format { FileFormat::Jpg => 1, FileFormat::Webp => 2, _ => 0 };
            if segmented_toggle(ui, p, &mut fidx, &[(0, "PNG"), (1, "JPG"), (2, "WEBP")]) {
                st.format = match fidx { 1 => FileFormat::Jpg, 2 => FileFormat::Webp, _ => FileFormat::Png };
            }
        });
        ui.add_space(6.0);
        let mut rm = None;
        ui.horizontal_wrapped(|ui| {
            for (i, &t) in st.times.iter().enumerate() {
                if compact_button(ui, p, &format!("{} ×", format_timecode(t, true)), true).clicked() { rm = Some(i); }
            }
        });
        if let Some(i) = rm { st.times.remove(i); }
    });
}

pub fn run_snapshots(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &SnapshotsState) {
    let Some(first) = files.first() else { return };
    if st.times.is_empty() { return; }
    let src = PathBuf::from(first);
    let out_dir = cfg.output_location.resolve_dir(&src, &cfg.custom_output_dir);
    let folder = unique_directory(&out_dir, &format!("{} frames", stripped_base_name(&file_name(&src))));
    let times = st.times.clone();
    let fmt = st.format;
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Saving frames",
        &format!("{} frames", times.len()),
        "camera",
        Box::new(move |cancel, prog| {
            std::fs::create_dir_all(&folder).map_err(|e| format!("Cannot create frames folder: {e}"))?;
            let mut out = Vec::new();
            for (idx, t) in times.iter().enumerate() {
                crate::engines::check_cancel(cancel)?;
                let img = video_ops::snapshot(&src, *t, &cfg_c.ffmpeg_path)?;
                let tc = ffmpeg::timecode(*t).replace(':', "-");
                let dest = folder.join(format!("frame {:03} @ {tc}.{}", idx + 1, fmt.file_extension()));
                crate::engines::image_engine::write_image(&img, &dest, fmt, cfg_c.jpeg_quality, &cfg_c.ffmpeg_path)?;
                out.push(dest);
                prog((idx + 1) as f64 / times.len() as f64);
            }
            Ok(out)
        }),
    );
}

// -------- Split Video --------

pub struct SplitVideoState {
    pub info_in: Arc<Mutex<Option<MediaInfoData>>>,
    pub duration: f64,
    pub scrub: f64,
    pub points: Vec<f64>,
    pub frame_in: Arc<Mutex<Option<DynamicImage>>>,
    pub tex: Option<TextureHandle>,
}

impl SplitVideoState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let info_in = Arc::new(Mutex::new(None));
        let frame_in = Arc::new(Mutex::new(None));
        if let Some(first) = files.first().cloned() {
            spawn_probe(first.clone(), core, info_in.clone());
            spawn_frame(first, 0.5, core, frame_in.clone());
        }
        Self { info_in, duration: 10.0, scrub: 5.0, points: vec![5.0], frame_in, tex: None }
    }
}

pub fn ui_split_video(ui: &mut Ui, ctx: &egui::Context, core: &Arc<AppCore>, files: &[String], st: &mut SplitVideoState, p: &Palette) {
    if let Some(i) = crate::lock_or_recover(&st.info_in).take() {
        st.duration = i.duration.max(0.5);
        st.scrub = st.duration * 0.5;
        st.points = vec![st.duration * 0.5];
    }
    if let Some(img) = crate::lock_or_recover(&st.frame_in).take() { st.tex = Some(dynamic_image_to_texture(ctx, "split_vid_frame", &img)); }
    let (sr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), (ui.available_height() - 130.0).max(160.0)), Sense::hover());
    draw_tex_stage(ui, st.tex.as_ref(), p, sr);
    ui.add_space(8.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            if ui.add(egui::Slider::new(&mut st.scrub, 0.1..=(st.duration - 0.1).max(0.2)).suffix(" s")).drag_stopped()
                && let Some(f) = files.first().cloned() { spawn_frame(f, st.scrub, core, st.frame_in.clone()); }
            if secondary_button(ui, p, "+ Split point", true).clicked() {
                st.points.push(st.scrub);
                st.points.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            }
            badge_pill(ui, &format!("{} clips", st.points.len() + 1), p.accent_soft, p.accent_text);
        });
        ui.add_space(6.0);
        let mut rm = None;
        ui.horizontal_wrapped(|ui| {
            for (i, &t) in st.points.iter().enumerate() {
                if compact_button(ui, p, &format!("{} ×", format_timecode(t, true)), true).clicked() { rm = Some(i); }
            }
        });
        if let Some(i) = rm { st.points.remove(i); }
    });
}

pub fn run_split_video(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &SplitVideoState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let out_dir = cfg.output_location.resolve_dir(&src, &cfg.custom_output_dir);
    let folder = unique_directory(&out_dir, &format!("{} clips", stripped_base_name(&file_name(&src))));
    let detail = file_name(&src);
    let (pts, dur, ff, hw) = (st.points.clone(), st.duration, cfg.ffmpeg_path.clone(), cfg.hw_accel);
    core.runner.enqueue(
        "Splitting",
        &detail,
        "split",
        Box::new(move |cancel, prog| video_ops::split_with_accel(&src, &pts, dur, &folder, &ff, hw, cancel, prog)),
    );
}

// -------- Redact Video --------

pub struct RedactVideoState {
    pub frame_in: Arc<Mutex<Option<DynamicImage>>>,
    pub tex: Option<TextureHandle>,
    pub boxes: Vec<RedactionBox>,
    pub style: RedactionStyle,
    pub drag_start: Option<(f32, f32)>,
}

impl RedactVideoState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let frame_in = Arc::new(Mutex::new(None));
        if let Some(first) = files.first().cloned() {
            spawn_frame(first, 0.5, core, frame_in.clone());
        }
        Self { frame_in, tex: None, boxes: vec![], style: RedactionStyle::Blur, drag_start: None }
    }
}

pub fn ui_redact_video(ui: &mut Ui, ctx: &egui::Context, st: &mut RedactVideoState, p: &Palette) {
    if let Some(img) = crate::lock_or_recover(&st.frame_in).take() {
        st.tex = Some(dynamic_image_to_texture(ctx, "redact_vid_frame", &img));
    }
    ui.horizontal(|ui| {
        let mut s_idx = match st.style { RedactionStyle::Solid => 0, RedactionStyle::Blur => 1, RedactionStyle::Pixelate => 2 };
        if segmented_toggle(ui, p, &mut s_idx, &[(0, "Solid"), (1, "Blur"), (2, "Pixelate")]) {
            st.style = match s_idx { 0 => RedactionStyle::Solid, 2 => RedactionStyle::Pixelate, _ => RedactionStyle::Blur };
        }
        badge_pill(ui, &format!("{} region(s)", st.boxes.len()), p.surface_high, p.ink_muted);
        if secondary_button(ui, p, "Undo", !st.boxes.is_empty()).clicked() { st.boxes.pop(); }
    });
    ui.add_space(6.0);
    let (sr, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    if let Some(ir) = draw_tex_stage(ui, st.tex.as_ref(), p, sr) {
        for b in &st.boxes {
            let r = Rect::from_min_size(
                Pos2::new(ir.left() + b.rect.x as f32 * ir.width(), ir.top() + b.rect.y as f32 * ir.height()),
                Vec2::new(b.rect.width as f32 * ir.width(), b.rect.height as f32 * ir.height()),
            );
            ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(244, 132, 78, 80));
            ui.painter().rect_stroke(r, 0.0, Stroke::new(1.5, p.accent), StrokeKind::Inside);
        }
        let resp = ui.interact(ir, ui.scope_id().with("rv_draw"), Sense::drag());
        let to_n = |pos: Pos2| (((pos.x - ir.left()) / ir.width()).clamp(0.0, 1.0), ((pos.y - ir.top()) / ir.height()).clamp(0.0, 1.0));
        if resp.drag_started() { st.drag_start = resp.interact_pointer_pos().map(to_n); }
        if resp.drag_stopped()
            && let (Some(a), Some(b)) = (st.drag_start.take(), resp.interact_pointer_pos().map(to_n)) {
                let (w, h) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
                if w > 0.02 && h > 0.02 {
                    st.boxes.push(RedactionBox {
                        id: Uuid::new_v4().to_string(),
                        rect: RectNorm { x: a.0.min(b.0) as f64, y: a.1.min(b.1) as f64, width: w as f64, height: h as f64 },
                        style: st.style,
                        color: "#000000".into(),
                        start: 0.0,
                        end: None,
                        label: format!("Box {}", st.boxes.len() + 1),
                    });
                }
            }
    }
}

pub fn run_redact_video(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &RedactVideoState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let dest = make_tool_dest(cfg, &src, "redacted", "mp4");
    let detail = file_name(&src);
    let (boxes, ff, hw) = (st.boxes.clone(), cfg.ffmpeg_path.clone(), cfg.hw_accel);
    core.runner.enqueue(
        "Redacting",
        &detail,
        "video-off",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            video_ops::redact_with_accel(&src, &boxes, &staged.stage_path, &ff, hw, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Mute & Rotate Video --------

pub fn run_mute_video(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String]) {
    for raw in files {
        let src = PathBuf::from(raw);
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
        let dest = make_tool_dest(cfg, &src, "muted", ext);
        let detail = file_name(&src);
        let ff = cfg.ffmpeg_path.clone();
        core.runner.enqueue(
            "Muting",
            &detail,
            "volume-x",
            Box::new(move |cancel, prog| {
                let staged = StagedOutput::new(&dest)?;
                video_ops::mute_video(&src, &staged.stage_path, &ff, cancel, prog)?;
                prog(1.0);
                Ok(vec![staged.publish()?])
            }),
        );
    }
}

pub struct RotateVideoState {
    pub degrees: i32,
}

impl RotateVideoState {
    pub fn new() -> Self { Self { degrees: 90 } }
}

impl Default for RotateVideoState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn ui_rotate_video(ui: &mut Ui, st: &mut RotateVideoState, p: &Palette) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new("Rotation Angle").size(14.0).color(p.ink));
        ui.add_space(8.0);
        segmented_toggle(
            ui,
            p,
            &mut st.degrees,
            &[(90, "90° CW"), (180, "180°"), (270, "270° CCW")],
        );
    });
}

pub fn run_rotate_video(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &RotateVideoState) {
    let deg = st.degrees;
    for raw in files {
        let src = PathBuf::from(raw);
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
        let dest = make_tool_dest(cfg, &src, &format!("rot{deg}"), ext);
        let detail = file_name(&src);
        let (ff, hw) = (cfg.ffmpeg_path.clone(), cfg.hw_accel);
        core.runner.enqueue(
            "Rotating",
            &detail,
            "rotate-cw",
            Box::new(move |cancel, prog| {
                let staged = StagedOutput::new(&dest)?;
                video_ops::rotate_video(&src, deg, &staged.stage_path, &ff, hw, cancel, prog)?;
                prog(1.0);
                Ok(vec![staged.publish()?])
            }),
        );
    }
}
