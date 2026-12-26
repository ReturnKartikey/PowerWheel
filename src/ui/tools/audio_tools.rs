use crate::app::AppCore;
use crate::models::FileFormat;
use crate::operations::audio_ops::{
    self, BleepRange, ChannelMode, LoudnessStats, VisualizerOrientation, VisualizerStyle,
};
use crate::operations::video_ops;
use crate::paths::{file_name, StagedOutput};
use crate::settings::AppSettings;
use crate::ui::theme::Palette;
use crate::ui::tools::make_tool_dest;
use crate::ui::tools::video_tools::ui_reorder_list;
use crate::ui::widgets::{badge_pill, card_frame, format_timecode, icon_button, secondary_button, segmented_toggle};
use egui::{Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

fn spawn_waveform_and_duration(
    path: String,
    core: &Arc<AppCore>,
    wave: Arc<Mutex<Vec<f32>>>,
    dur: Arc<Mutex<f64>>,
) {
    let ff = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
    let core_c = core.clone();
    core.rt.spawn_blocking(move || {
        let info = video_ops::probe_media_info(Path::new(&path), &ff);
        if info.duration > 0.0 {
            *crate::lock_or_recover(&dur) = info.duration;
        }
        let buckets = audio_ops::waveform_buckets(Path::new(&path), 140, &ff);
        *crate::lock_or_recover(&wave) = buckets;
        core_c.request_repaint();
    });
}

fn paint_waveform(ui: &mut Ui, rect: Rect, wave: &[f32], p: &Palette, highlight: Option<(f64, f64, f64)>) {
    ui.painter().rect_filled(rect, 8.0, p.stage_bg);
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    if wave.is_empty() {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Decoding waveform via FFmpeg…",
            egui::FontId::proportional(12.5),
            p.ink_muted,
        );
        return;
    }
    let bar_w = rect.width() / wave.len() as f32;
    let mid_y = rect.center().y;
    let max_h = rect.height() * 0.8;
    for (i, &amp) in wave.iter().enumerate() {
        let x = rect.left() + i as f32 * bar_w + bar_w * 0.5;
        let h = (amp * max_h).max(3.0);
        let frac = i as f64 / wave.len().max(1) as f64;
        let active = highlight
            .map(|(s, e, d)| {
                let d = d.max(0.01);
                frac >= s / d && frac <= e / d
            })
            .unwrap_or(true);
        let col = if active { p.accent } else { p.surface_high };
        ui.painter().line_segment(
            [Pos2::new(x, mid_y - h * 0.5), Pos2::new(x, mid_y + h * 0.5)],
            Stroke::new((bar_w * 0.58).max(1.5), col),
        );
    }
}

// -------- Normalize Volume --------

pub struct NormalizeState {
    pub measured: Arc<Mutex<Option<LoudnessStats>>>,
    pub target_lufs: f64,
    pub range: f64,
    pub true_peak: f64,
}

impl NormalizeState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let measured = Arc::new(Mutex::new(None));
        if let Some(first) = files.first().cloned() {
            let m = measured.clone();
            let ff = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
            let core_c = core.clone();
            core.rt.spawn_blocking(move || {
                let res = audio_ops::measure_loudness(Path::new(&first), &ff);
                *crate::lock_or_recover(&m) = res;
                core_c.request_repaint();
            });
        }
        Self { measured, target_lufs: -14.0, range: 11.0, true_peak: -1.5 }
    }
}

pub fn ui_normalize(ui: &mut Ui, st: &mut NormalizeState, p: &Palette) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(ref m) = *crate::lock_or_recover(&st.measured) {
            ui.horizontal(|ui| {
                badge_pill(ui, &format!("Measured: {:.1} LUFS", m.integrated), p.surface_high, p.ink);
                badge_pill(ui, &format!("True Peak: {:.1} dB", m.true_peak), p.surface_high, p.ink_muted);
                badge_pill(ui, &format!("LRA: {:.1} LU", m.range), p.surface_high, p.ink_muted);
            });
        } else {
            ui.label(egui::RichText::new("Measuring loudness via FFmpeg EBU R128…").color(p.ink_muted));
        }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            for (lbl, lufs) in [("Streaming (-14)", -14.0), ("Podcast (-16)", -16.0), ("Broadcast (-23)", -23.0)] {
                if secondary_button(ui, p, lbl, true).clicked() {
                    st.target_lufs = lufs;
                }
            }
        });
        ui.add_space(8.0);
        ui.add(egui::Slider::new(&mut st.target_lufs, -30.0..=-5.0).suffix(" LUFS").text("Target loudness"));
        ui.add(egui::Slider::new(&mut st.range, 1.0..=20.0).suffix(" LU").text("Loudness range"));
        ui.add(egui::Slider::new(&mut st.true_peak, -6.0..=0.0).suffix(" dB").text("True peak limit"));
    });
}

pub fn run_normalize(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &NormalizeState) {
    let files = files.to_vec();
    let total = files.len();
    let (lufs, range, tp, ff) = (st.target_lufs, st.range, st.true_peak, cfg.ffmpeg_path.clone());
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Normalizing",
        &format!("{total} file(s)"),
        "waveform",
        Box::new(move |cancel, prog| {
            let mut outputs = Vec::new();
            for (idx, raw) in files.iter().enumerate() {
                crate::engines::check_cancel(cancel)?;
                let src = PathBuf::from(raw);
                let fmt = audio_ops::output_format(&src);
                let dest = make_tool_dest(&cfg_c, &src, "normalized", fmt.file_extension());
                let staged = StagedOutput::new(&dest)?;
                audio_ops::normalize(&src, lufs, range, tp, &staged.stage_path, fmt, &ff, cancel, &|p| {
                    prog((idx as f64 + p) / total.max(1) as f64);
                })?;
                outputs.push(staged.publish()?);
            }
            Ok(outputs)
        }),
    );
}

// -------- Audio Visualizer --------

pub struct VisualizerState {
    pub style: VisualizerStyle,
    pub orientation: VisualizerOrientation,
    pub accent_hex: String,
    pub bg_hex: String,
    pub image_path: Option<String>,
}

impl VisualizerState {
    pub fn new(_files: &[String], _core: &Arc<AppCore>) -> Self {
        Self {
            style: VisualizerStyle::Bars,
            orientation: VisualizerOrientation::Landscape,
            accent_hex: "#f4844e".into(),
            bg_hex: "#121211".into(),
            image_path: None,
        }
    }
}

pub fn ui_visualizer(ui: &mut Ui, st: &mut VisualizerState, p: &Palette) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut s_i = match st.style { VisualizerStyle::Waveform => 0, VisualizerStyle::Bars => 1, VisualizerStyle::StillImage => 2 };
        if segmented_toggle(ui, p, &mut s_i, &[(0, "Waveform"), (1, "Bars"), (2, "Still Image")]) {
            st.style = match s_i { 0 => VisualizerStyle::Waveform, 2 => VisualizerStyle::StillImage, _ => VisualizerStyle::Bars };
        }
        ui.add_space(8.0);
        let mut o_i = match st.orientation { VisualizerOrientation::Landscape => 0, VisualizerOrientation::Portrait => 1, VisualizerOrientation::Square => 2 };
        if segmented_toggle(ui, p, &mut o_i, &[(0, "16:9 Landscape"), (1, "9:16 Portrait"), (2, "1:1 Square")]) {
            st.orientation = match o_i { 1 => VisualizerOrientation::Portrait, 2 => VisualizerOrientation::Square, _ => VisualizerOrientation::Landscape };
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Accent:");
            ui.add(egui::TextEdit::singleline(&mut st.accent_hex).desired_width(90.0));
            ui.label("Background:");
            ui.add(egui::TextEdit::singleline(&mut st.bg_hex).desired_width(90.0));
        });
        ui.add_space(8.0);
        if secondary_button(ui, p, "Pick Cover Image…", true).clicked()
            && let Some(f) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "webp"]).pick_file() {
                st.image_path = Some(f.to_string_lossy().to_string());
            }
        if let Some(ref img) = st.image_path {
            ui.label(egui::RichText::new(file_name(Path::new(img))).size(11.5).color(p.ink_muted));
        }
    });
}

pub fn run_visualizer(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &VisualizerState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let dest = make_tool_dest(cfg, &src, "visualizer", "mp4");
    let detail = file_name(&src);
    let (style, ori, acc, bg, img, ff) = (
        st.style, st.orientation, st.accent_hex.clone(), st.bg_hex.clone(), st.image_path.clone(), cfg.ffmpeg_path.clone(),
    );
    core.runner.enqueue(
        "Creating visualizer",
        &detail,
        "sparkles",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            audio_ops::visualize(&src, style, ori, &acc, &bg, img.as_deref().map(Path::new), &staged.stage_path, &ff, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Trim Audio --------

pub struct TrimAudioState {
    pub wave: Arc<Mutex<Vec<f32>>>,
    pub dur: Arc<Mutex<f64>>,
    pub start: f64,
    pub end: f64,
    pub init_done: bool,
}

impl TrimAudioState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let wave = Arc::new(Mutex::new(Vec::new()));
        let dur = Arc::new(Mutex::new(10.0));
        if let Some(first) = files.first().cloned() {
            spawn_waveform_and_duration(first, core, wave.clone(), dur.clone());
        }
        Self { wave, dur, start: 0.0, end: 10.0, init_done: false }
    }
}

pub fn ui_trim_audio(ui: &mut Ui, st: &mut TrimAudioState, p: &Palette) {
    let d = (*crate::lock_or_recover(&st.dur)).max(0.5);
    if !st.init_done && d > 0.5 {
        st.end = d;
        st.init_done = true;
    }
    let wave = crate::lock_or_recover(&st.wave).clone();
    let (wr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 160.0), Sense::hover());
    paint_waveform(ui, wr, &wave, p, Some((st.start, st.end, d)));
    ui.add_space(10.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(format!("Start: {}", format_timecode(st.start, true)));
            ui.add(egui::Slider::new(&mut st.start, 0.0..=(st.end - 0.1).max(0.0)).suffix(" s"));
            ui.add_space(12.0);
            ui.label(format!("End: {}", format_timecode(st.end, true)));
            ui.add(egui::Slider::new(&mut st.end, (st.start + 0.1).min(d)..=d).suffix(" s"));
        });
    });
}

pub fn run_trim_audio(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &TrimAudioState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let fmt = audio_ops::output_format(&src);
    let dest = make_tool_dest(cfg, &src, "trimmed", fmt.file_extension());
    let detail = file_name(&src);
    let (s, e, ff) = (st.start, st.end, cfg.ffmpeg_path.clone());
    core.runner.enqueue(
        "Trimming",
        &detail,
        "scissors",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            audio_ops::trim(&src, s, e, &staged.stage_path, fmt, &ff, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Audio Channels --------

pub struct ChannelsState {
    pub mode: ChannelMode,
    pub left_gain: f64,
    pub right_gain: f64,
}

impl ChannelsState {
    pub fn new() -> Self {
        Self { mode: ChannelMode::Stereo, left_gain: 1.0, right_gain: 1.0 }
    }
}

impl Default for ChannelsState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn ui_channels(ui: &mut Ui, st: &mut ChannelsState, p: &Palette) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut idx = match st.mode {
            ChannelMode::Stereo => 0,
            ChannelMode::Mono => 1,
            ChannelMode::LeftOnly => 2,
            ChannelMode::RightOnly => 3,
            ChannelMode::Swap => 4,
        };
        if segmented_toggle(ui, p, &mut idx, &[(0, "Stereo"), (1, "Mono"), (2, "Left"), (3, "Right"), (4, "Swap")]) {
            st.mode = match idx {
                1 => ChannelMode::Mono,
                2 => ChannelMode::LeftOnly,
                3 => ChannelMode::RightOnly,
                4 => ChannelMode::Swap,
                _ => ChannelMode::Stereo,
            };
        }
        ui.add_space(10.0);
        ui.add(egui::Slider::new(&mut st.left_gain, 0.0..=2.0).text("Left gain"));
        ui.add(egui::Slider::new(&mut st.right_gain, 0.0..=2.0).text("Right gain"));
    });
}

pub fn run_channels(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &ChannelsState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let fmt = audio_ops::output_format(&src);
    let suffix = if matches!(st.mode, ChannelMode::Mono) { "mono" } else { "channels" };
    let dest = make_tool_dest(cfg, &src, suffix, fmt.file_extension());
    let detail = file_name(&src);
    let (mode, lg, rg, ff) = (st.mode, st.left_gain, st.right_gain, cfg.ffmpeg_path.clone());
    core.runner.enqueue(
        "Converting channels",
        &detail,
        "headphones",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            audio_ops::convert_channels(&src, mode, lg, rg, &staged.stage_path, fmt, &ff, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Bleep Audio --------

pub struct BleepAudioState {
    pub wave: Arc<Mutex<Vec<f32>>>,
    pub dur: Arc<Mutex<f64>>,
    pub ranges: Vec<BleepRange>,
    pub freq_hz: f64,
}

impl BleepAudioState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let wave = Arc::new(Mutex::new(Vec::new()));
        let dur = Arc::new(Mutex::new(10.0));
        if let Some(first) = files.first().cloned() {
            spawn_waveform_and_duration(first, core, wave.clone(), dur.clone());
        }
        Self {
            wave,
            dur,
            ranges: vec![BleepRange { id: Uuid::new_v4().to_string(), start: 1.0, end: 2.0 }],
            freq_hz: 1000.0,
        }
    }
}

pub fn ui_bleep(ui: &mut Ui, st: &mut BleepAudioState, p: &Palette) {
    let d = (*crate::lock_or_recover(&st.dur)).max(0.5);
    let wave = crate::lock_or_recover(&st.wave).clone();
    let (wr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), Sense::hover());
    paint_waveform(ui, wr, &wave, p, None);
    ui.add_space(8.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut st.freq_hz, 300.0..=3000.0).suffix(" Hz").text("Tone"));
            if secondary_button(ui, p, "+ Add range", true).clicked() {
                st.ranges.push(BleepRange {
                    id: Uuid::new_v4().to_string(),
                    start: 0.0,
                    end: (1.0f64).min(d),
                });
            }
        });
        ui.add_space(6.0);
        let mut rm = None;
        for (i, r) in st.ranges.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut r.start, 0.0..=d).prefix("Start ").suffix(" s"));
                ui.add(egui::Slider::new(&mut r.end, r.start..=d).prefix("End ").suffix(" s"));
                if icon_button(ui, p, "close", 24.0, "Remove").clicked() { rm = Some(i); }
            });
        }
        if let Some(i) = rm { st.ranges.remove(i); }
    });
}

pub fn run_bleep(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &BleepAudioState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let fmt = audio_ops::output_format(&src);
    let dest = make_tool_dest(cfg, &src, "bleeped", fmt.file_extension());
    let detail = file_name(&src);
    let (ranges, freq, ff) = (st.ranges.clone(), st.freq_hz, cfg.ffmpeg_path.clone());
    core.runner.enqueue(
        "Bleeping",
        &detail,
        "volume-x",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            audio_ops::bleep(&src, &ranges, freq, &staged.stage_path, fmt, &ff, cancel, prog)?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Join Audio --------

pub struct JoinAudioState {
    pub files: Vec<String>,
}

impl JoinAudioState {
    pub fn new(files: &[String]) -> Self { Self { files: files.to_vec() } }
}

pub fn ui_join_audio(ui: &mut Ui, st: &mut JoinAudioState, p: &Palette) {
    ui_reorder_list(ui, &mut st.files, p, "Audio", &["mp3", "m4a", "wav", "flac", "ogg", "opus", "aac"]);
}

pub fn run_join_audio(core: &Arc<AppCore>, cfg: &AppSettings, st: &JoinAudioState) {
    if st.files.len() < 2 { return; }
    let paths: Vec<PathBuf> = st.files.iter().map(PathBuf::from).collect();
    let fmt = FileFormat::detect(&paths[0]).unwrap_or(FileFormat::M4a);
    let dest = make_tool_dest(cfg, &paths[0], "joined", fmt.file_extension());
    let detail = format!("{} tracks", paths.len());
    let ff = cfg.ffmpeg_path.clone();
    core.runner.enqueue(
        "Joining",
        &detail,
        "link",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            audio_ops::join_audio(&paths, &staged.stage_path, &ff, cancel, prog)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Fade Audio --------

pub struct FadeAudioState {
    pub wave: Arc<Mutex<Vec<f32>>>,
    pub dur: Arc<Mutex<f64>>,
    pub fade_in: f64,
    pub fade_out: f64,
}

impl FadeAudioState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let wave = Arc::new(Mutex::new(Vec::new()));
        let dur = Arc::new(Mutex::new(10.0));
        if let Some(first) = files.first().cloned() {
            spawn_waveform_and_duration(first, core, wave.clone(), dur.clone());
        }
        Self { wave, dur, fade_in: 2.0, fade_out: 2.0 }
    }
}

pub fn ui_fade_audio(ui: &mut Ui, st: &mut FadeAudioState, p: &Palette) {
    let d = (*crate::lock_or_recover(&st.dur)).max(0.5);
    let wave = crate::lock_or_recover(&st.wave).clone();
    let (wr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 140.0), Sense::hover());
    paint_waveform(ui, wr, &wave, p, None);
    // Draw live fade envelope line
    let fi_x = wr.left() + ((st.fade_in / d).clamp(0.0, 1.0) as f32) * wr.width();
    let fo_x = wr.right() - ((st.fade_out / d).clamp(0.0, 1.0) as f32) * wr.width();
    ui.painter().add(egui::Shape::line(
        vec![
            Pos2::new(wr.left(), wr.bottom() - 8.0),
            Pos2::new(fi_x, wr.top() + 8.0),
            Pos2::new(fo_x, wr.top() + 8.0),
            Pos2::new(wr.right(), wr.bottom() - 8.0),
        ],
        Stroke::new(2.0, p.success),
    ));
    ui.add_space(10.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Slider::new(&mut st.fade_in, 0.0..=(d * 0.5).max(0.5)).suffix(" s").text("Fade in"));
        ui.add(egui::Slider::new(&mut st.fade_out, 0.0..=(d * 0.5).max(0.5)).suffix(" s").text("Fade out"));
    });
}

pub fn run_fade_audio(core: &Arc<AppCore>, cfg: &AppSettings, files: &[String], st: &FadeAudioState) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let fmt = audio_ops::output_format(&src);
    let dest = make_tool_dest(cfg, &src, "faded", fmt.file_extension());
    let detail = file_name(&src);
    let dur = (*crate::lock_or_recover(&st.dur)).max(0.5);
    let (fi, fo, ff) = (st.fade_in, st.fade_out, cfg.ffmpeg_path.clone());
    core.runner.enqueue(
        "Fading",
        &detail,
        "waveform",
        Box::new(move |cancel, prog| {
            let staged = StagedOutput::new(&dest)?;
            audio_ops::fade_audio(&src, fi, fo, dur, &staged.stage_path, fmt, &ff, cancel, prog)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}
