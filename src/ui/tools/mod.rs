pub mod any_tools;
pub mod audio_tools;
pub mod image_tools;
pub mod pdf_tools;
pub mod video_tools;

use crate::app::AppCore;
use crate::models::{FileFormat, ToolID};
use crate::paths::{file_name, stripped_base_name, unique_url};
use crate::settings::AppSettings;
use crate::ui::theme::Palette;
use crate::ui::widgets::{accent_button, secondary_button, titlebar};
use egui::{Align, CornerRadius, Layout, Stroke};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn make_tool_dest(cfg: &AppSettings, source: &Path, suffix: &str, ext: &str) -> PathBuf {
    let dir = cfg
        .output_location
        .resolve_dir(source, &cfg.custom_output_dir);
    let base = stripped_base_name(&file_name(source));
    unique_url(&dir, &base, suffix, ext, &HashSet::new())
}

pub fn image_tool_output_format(source: &Path) -> FileFormat {
    match FileFormat::detect(source).unwrap_or(FileFormat::Png) {
        FileFormat::Svg | FileFormat::Bmp | FileFormat::Heic => FileFormat::Png,
        other => other,
    }
}

pub struct ToolWindowSession {
    pub id: String,
    pub tool: ToolID,
    pub files: Vec<String>,
    pub kind: ToolKindState,
}

pub enum ToolKindState {
    Compress(any_tools::CompressState),
    EditMetadata(any_tools::MetadataState),
    ShiftSubtitles(any_tools::SubtitleState),
    EditImage(image_tools::EditPhotoState),
    FrameImage(image_tools::FrameState),
    CropImage(image_tools::CropImageState),
    RedactImage(image_tools::RedactImageState),
    ResizeImage(image_tools::ResizeState),
    RotateImage(image_tools::RotateImageState),
    CreatePdf(image_tools::CreatePdfState),
    CreateCollage(image_tools::CollageState),
    TrimVideo(video_tools::TrimVideoState),
    CropVideo(video_tools::CropVideoState),
    VideoSpeed(video_tools::VideoSpeedState),
    JoinVideos(video_tools::JoinVideosState),
    VideoSnapshots(video_tools::SnapshotsState),
    SplitVideo(video_tools::SplitVideoState),
    RedactVideo(video_tools::RedactVideoState),
    MuteVideo,
    RotateVideo(video_tools::RotateVideoState),
    NormalizeAudio(audio_tools::NormalizeState),
    AudioVisualizer(audio_tools::VisualizerState),
    TrimAudio(audio_tools::TrimAudioState),
    AudioChannels(audio_tools::ChannelsState),
    RedactAudio(audio_tools::BleepAudioState),
    JoinAudio(audio_tools::JoinAudioState),
    FadeAudio(audio_tools::FadeAudioState),
    AnnotatePdf(pdf_tools::AnnotatePdfState),
    MergePdf(pdf_tools::MergePdfState),
    OrganizePdf(pdf_tools::OrganizePdfState),
    SplitPdf(pdf_tools::SplitPdfState),
}

impl ToolWindowSession {
    pub fn new(id: String, tool: ToolID, files: Vec<String>, core: &Arc<AppCore>) -> Self {
        let cfg = crate::read_or_recover(&core.settings).clone();
        let kind = match tool {
            ToolID::Compress => ToolKindState::Compress(any_tools::CompressState::new(&files, &cfg)),
            ToolID::EditMetadata => ToolKindState::EditMetadata(any_tools::MetadataState::new(&files, core)),
            ToolID::ShiftSubtitles => ToolKindState::ShiftSubtitles(any_tools::SubtitleState::new()),
            ToolID::EditImage => ToolKindState::EditImage(image_tools::EditPhotoState::new(&files, core)),
            ToolID::FrameImage => ToolKindState::FrameImage(image_tools::FrameState::new(&files, core)),
            ToolID::CropImage => ToolKindState::CropImage(image_tools::CropImageState::new(&files, core)),
            ToolID::RedactImage => ToolKindState::RedactImage(image_tools::RedactImageState::new(&files, core)),
            ToolID::ResizeImage => ToolKindState::ResizeImage(image_tools::ResizeState::new(&files, core)),
            ToolID::RotateImage => ToolKindState::RotateImage(image_tools::RotateImageState::new(&files, core)),
            ToolID::CreatePDF => ToolKindState::CreatePdf(image_tools::CreatePdfState::new(&files)),
            ToolID::CreateCollage => ToolKindState::CreateCollage(image_tools::CollageState::new(&files, core)),
            ToolID::TrimVideo => ToolKindState::TrimVideo(video_tools::TrimVideoState::new(&files, core)),
            ToolID::CropVideo => ToolKindState::CropVideo(video_tools::CropVideoState::new(&files, core)),
            ToolID::ChangeVideoSpeed => ToolKindState::VideoSpeed(video_tools::VideoSpeedState::new(&files, core)),
            ToolID::JoinVideos => ToolKindState::JoinVideos(video_tools::JoinVideosState::new(&files)),
            ToolID::VideoSnapshots => ToolKindState::VideoSnapshots(video_tools::SnapshotsState::new(&files, core)),
            ToolID::SplitVideo => ToolKindState::SplitVideo(video_tools::SplitVideoState::new(&files, core)),
            ToolID::RedactVideo => ToolKindState::RedactVideo(video_tools::RedactVideoState::new(&files, core)),
            ToolID::MuteVideo => ToolKindState::MuteVideo,
            ToolID::RotateVideo => ToolKindState::RotateVideo(video_tools::RotateVideoState::new()),
            ToolID::NormalizeAudio => ToolKindState::NormalizeAudio(audio_tools::NormalizeState::new(&files, core)),
            ToolID::AudioToVideo => ToolKindState::AudioVisualizer(audio_tools::VisualizerState::new(&files, core)),
            ToolID::TrimAudio => ToolKindState::TrimAudio(audio_tools::TrimAudioState::new(&files, core)),
            ToolID::AudioChannels => ToolKindState::AudioChannels(audio_tools::ChannelsState::new()),
            ToolID::RedactAudio => ToolKindState::RedactAudio(audio_tools::BleepAudioState::new(&files, core)),
            ToolID::JoinAudio => ToolKindState::JoinAudio(audio_tools::JoinAudioState::new(&files)),
            ToolID::FadeAudio => ToolKindState::FadeAudio(audio_tools::FadeAudioState::new(&files, core)),
            ToolID::AnnotatePDF => ToolKindState::AnnotatePdf(pdf_tools::AnnotatePdfState::new(&files, core)),
            ToolID::MergePDF => ToolKindState::MergePdf(pdf_tools::MergePdfState::new(&files)),
            ToolID::OrganizePDF => ToolKindState::OrganizePdf(pdf_tools::OrganizePdfState::new(&files, core)),
            ToolID::SplitPDF => ToolKindState::SplitPdf(pdf_tools::SplitPdfState::new(&files)),
        };
        Self { id, tool, files, kind }
    }

    pub fn initial_size(tool: ToolID) -> [f32; 2] {
        match tool {
            ToolID::Compress => [840.0, 580.0],
            ToolID::ResizeImage => [720.0, 500.0],
            ToolID::CreatePDF | ToolID::MergePDF => [880.0, 620.0],
            ToolID::SplitPDF | ToolID::AudioChannels | ToolID::RotateVideo => [820.0, 540.0],
            ToolID::RotateImage | ToolID::ShiftSubtitles => [840.0, 560.0],
            ToolID::EditMetadata
            | ToolID::NormalizeAudio
            | ToolID::TrimAudio
            | ToolID::RedactAudio
            | ToolID::FadeAudio
            | ToolID::AudioToVideo => [920.0, 640.0],
            ToolID::OrganizePDF | ToolID::CreateCollage | ToolID::JoinVideos | ToolID::JoinAudio => [1020.0, 700.0],
            _ => [1120.0, 760.0],
        }
    }

    /// Renders this tool window. Returns `true` when the window should be closed.
    pub fn render(&mut self, ui: &mut egui::Ui, core: &Arc<AppCore>, p: &Palette) -> bool {
        let ctx = ui.ctx().clone();
        let subtitle = if self.files.len() == 1 {
            file_name(Path::new(&self.files[0]))
        } else {
            format!("{} files", self.files.len())
        };

        let mut close_req = false;
        let mut run_clicked = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0, p.border)
                    }),
            )
            .show(ui, |ui| {
                let (closed, _) =
                    titlebar(ui, p, self.tool.title(), Some(&subtitle), |_| {}, |_| {});
                close_req = closed;

                let files = &self.files;
                let footer_h = 56.0;
                let body_h = (ui.available_height() - footer_h).max(120.0);

                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_min_height(body_h - 28.0);
                        ui.set_max_height(body_h - 28.0);
                        match &mut self.kind {
                            ToolKindState::Compress(st) => any_tools::ui_compress(ui, st, p),
                            ToolKindState::EditMetadata(st) => any_tools::ui_metadata(ui, st, p),
                            ToolKindState::ShiftSubtitles(st) => any_tools::ui_subtitles(ui, files, core, st, p),
                            ToolKindState::EditImage(st) => image_tools::ui_edit_photo(ui, &ctx, core, files, st, p),
                            ToolKindState::FrameImage(st) => image_tools::ui_frame_image(ui, &ctx, core, files, st, p),
                            ToolKindState::CropImage(st) => image_tools::ui_crop_image(ui, &ctx, st, p),
                            ToolKindState::RedactImage(st) => image_tools::ui_redact_image(ui, &ctx, core, files, st, p),
                            ToolKindState::ResizeImage(st) => image_tools::ui_resize_image(ui, st, p),
                            ToolKindState::RotateImage(st) => image_tools::ui_rotate_image(ui, &ctx, st, p),
                            ToolKindState::CreatePdf(st) => image_tools::ui_create_pdf(ui, st, p),
                            ToolKindState::CreateCollage(st) => image_tools::ui_collage(ui, &ctx, core, st, p),
                            ToolKindState::TrimVideo(st) => video_tools::ui_trim_video(ui, &ctx, core, files, st, p),
                            ToolKindState::CropVideo(st) => video_tools::ui_crop_video(ui, &ctx, st, p),
                            ToolKindState::VideoSpeed(st) => video_tools::ui_video_speed(ui, st, p),
                            ToolKindState::JoinVideos(st) => video_tools::ui_join_videos(ui, st, p),
                            ToolKindState::VideoSnapshots(st) => video_tools::ui_snapshots(ui, &ctx, core, files, st, p),
                            ToolKindState::SplitVideo(st) => video_tools::ui_split_video(ui, &ctx, core, files, st, p),
                            ToolKindState::RedactVideo(st) => video_tools::ui_redact_video(ui, &ctx, st, p),
                            ToolKindState::MuteVideo => {
                                ui.label(egui::RichText::new("Removes all audio tracks cleanly without re-encoding video.").color(p.ink_muted));
                            }
                            ToolKindState::RotateVideo(st) => video_tools::ui_rotate_video(ui, st, p),
                            ToolKindState::NormalizeAudio(st) => audio_tools::ui_normalize(ui, st, p),
                            ToolKindState::AudioVisualizer(st) => audio_tools::ui_visualizer(ui, st, p),
                            ToolKindState::TrimAudio(st) => audio_tools::ui_trim_audio(ui, st, p),
                            ToolKindState::AudioChannels(st) => audio_tools::ui_channels(ui, st, p),
                            ToolKindState::RedactAudio(st) => audio_tools::ui_bleep(ui, st, p),
                            ToolKindState::JoinAudio(st) => audio_tools::ui_join_audio(ui, st, p),
                            ToolKindState::FadeAudio(st) => audio_tools::ui_fade_audio(ui, st, p),
                            ToolKindState::AnnotatePdf(st) => pdf_tools::ui_annotate_pdf(ui, &ctx, core, files, st, p),
                            ToolKindState::MergePdf(st) => pdf_tools::ui_merge_pdf(ui, st, p),
                            ToolKindState::OrganizePdf(st) => pdf_tools::ui_organize_pdf(ui, &ctx, st, p),
                            ToolKindState::SplitPdf(st) => pdf_tools::ui_split_pdf(ui, st, p),
                        }
                    });

                // Footer action bar
                let cta_label = match self.tool {
                    ToolID::Compress => "Compress",
                    ToolID::AnnotatePDF => "Save Annotated PDF",
                    ToolID::MergePDF => "Merge PDFs",
                    ToolID::OrganizePDF => "Save Organized PDF",
                    ToolID::SplitPDF => "Split PDF",
                    ToolID::CreatePDF => "Create PDF",
                    ToolID::CreateCollage => "Export Collage",
                    ToolID::ShiftSubtitles => "Shift Subtitles",
                    ToolID::MuteVideo => "Mute Video",
                    ToolID::RotateVideo => "Rotate Video",
                    ToolID::JoinAudio => "Join Audio",
                    ToolID::FadeAudio => "Apply Fade",
                    _ => "Apply & Export",
                };

                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(Stroke::new(1.0, p.border_subtle))
                    .corner_radius(CornerRadius::ZERO)
                    .inner_margin(egui::Margin::symmetric(20, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if secondary_button(ui, p, "Cancel", true).clicked() {
                                close_req = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if accent_button(ui, p, cta_label, true, 140.0).clicked() {
                                    run_clicked = true;
                                }
                            });
                        });
                    });
            });

        if run_clicked {
            self.execute(core);
            close_req = true;
        }
        close_req
    }

    fn execute(&self, core: &Arc<AppCore>) {
        let cfg = crate::read_or_recover(&core.settings).clone();
        let files = &self.files;
        match &self.kind {
            ToolKindState::Compress(st) => any_tools::run_compress(core, &cfg, files, st),
            ToolKindState::EditMetadata(st) => any_tools::run_metadata(core, &cfg, files, st),
            ToolKindState::ShiftSubtitles(st) => any_tools::run_shift_subtitles(core, &cfg, files, st),
            ToolKindState::EditImage(st) => image_tools::run_edit_photo(core, &cfg, files, st),
            ToolKindState::FrameImage(st) => image_tools::run_frame_image(core, &cfg, files, st),
            ToolKindState::CropImage(st) => image_tools::run_crop_image(core, &cfg, files, st),
            ToolKindState::RedactImage(st) => image_tools::run_redact_image(core, &cfg, files, st),
            ToolKindState::ResizeImage(st) => image_tools::run_resize_image(core, &cfg, files, st),
            ToolKindState::RotateImage(st) => image_tools::run_rotate_image(core, &cfg, files, st),
            ToolKindState::CreatePdf(st) => image_tools::run_create_pdf(core, &cfg, st),
            ToolKindState::CreateCollage(st) => image_tools::run_collage(core, &cfg, st),
            ToolKindState::TrimVideo(st) => video_tools::run_trim_video(core, &cfg, files, st),
            ToolKindState::CropVideo(st) => video_tools::run_crop_video(core, &cfg, files, st),
            ToolKindState::VideoSpeed(st) => video_tools::run_video_speed(core, &cfg, files, st),
            ToolKindState::JoinVideos(st) => video_tools::run_join_videos(core, &cfg, st),
            ToolKindState::VideoSnapshots(st) => video_tools::run_snapshots(core, &cfg, files, st),
            ToolKindState::SplitVideo(st) => video_tools::run_split_video(core, &cfg, files, st),
            ToolKindState::RedactVideo(st) => video_tools::run_redact_video(core, &cfg, files, st),
            ToolKindState::MuteVideo => video_tools::run_mute_video(core, &cfg, files),
            ToolKindState::RotateVideo(st) => video_tools::run_rotate_video(core, &cfg, files, st),
            ToolKindState::NormalizeAudio(st) => audio_tools::run_normalize(core, &cfg, files, st),
            ToolKindState::AudioVisualizer(st) => audio_tools::run_visualizer(core, &cfg, files, st),
            ToolKindState::TrimAudio(st) => audio_tools::run_trim_audio(core, &cfg, files, st),
            ToolKindState::AudioChannels(st) => audio_tools::run_channels(core, &cfg, files, st),
            ToolKindState::RedactAudio(st) => audio_tools::run_bleep(core, &cfg, files, st),
            ToolKindState::JoinAudio(st) => audio_tools::run_join_audio(core, &cfg, st),
            ToolKindState::FadeAudio(st) => audio_tools::run_fade_audio(core, &cfg, files, st),
            ToolKindState::AnnotatePdf(st) => pdf_tools::run_annotate_pdf(core, &cfg, files, st),
            ToolKindState::MergePdf(st) => pdf_tools::run_merge_pdf(core, &cfg, st),
            ToolKindState::OrganizePdf(st) => pdf_tools::run_organize_pdf(core, &cfg, files, st),
            ToolKindState::SplitPdf(st) => pdf_tools::run_split_pdf(core, &cfg, files, st),
        }
    }
}
