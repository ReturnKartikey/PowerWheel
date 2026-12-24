use crate::engines::{audio_engine, ffmpeg, ConversionRequest};
use crate::models::FileFormat;
use crate::settings::HardwareAccel;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Returns ordered H.264 encoder candidates for the requested `HardwareAccel` mode,
/// always ending with `"libx264"` as the software fallback.
pub fn h264_encoder_candidates(hw_accel: HardwareAccel, encoders: &HashSet<String>) -> Vec<&'static str> {
    let mut out = Vec::with_capacity(4);
    match hw_accel {
        HardwareAccel::Cpu => {}
        HardwareAccel::Nvenc => {
            if encoders.contains("h264_nvenc") {
                out.push("h264_nvenc");
            }
        }
        HardwareAccel::Qsv => {
            if encoders.contains("h264_qsv") {
                out.push("h264_qsv");
            }
        }
        HardwareAccel::Amf => {
            if encoders.contains("h264_amf") {
                out.push("h264_amf");
            }
        }
        HardwareAccel::Auto => {
            for candidate in ["h264_nvenc", "h264_qsv", "h264_amf"] {
                if encoders.contains(candidate) {
                    out.push(candidate);
                }
            }
        }
    }
    out.push("libx264");
    out
}

fn encoder_candidates_for(hw_accel: HardwareAccel, ffmpeg_path: &str) -> Vec<&'static str> {
    if hw_accel == HardwareAccel::Cpu {
        return vec!["libx264"];
    }
    let Some(exe) = ffmpeg::resolve_ffmpeg(ffmpeg_path) else {
        return vec!["libx264"];
    };
    let encoders = ffmpeg::available_encoders(&exe);
    h264_encoder_candidates(hw_accel, &encoders)
}

fn uses_h264(target: FileFormat) -> bool {
    matches!(
        target,
        FileFormat::Mp4 | FileFormat::M4v | FileFormat::Ts | FileFormat::Mov | FileFormat::Mkv
    )
}

pub fn codec_arguments(target: FileFormat, video_bitrate: Option<u32>, audio_bitrate: Option<u32>) -> Vec<String> {
    codec_arguments_for_encoder(target, "libx264", video_bitrate, audio_bitrate)
}

pub fn codec_arguments_with_accel(
    target: FileFormat,
    video_bitrate: Option<u32>,
    audio_bitrate: Option<u32>,
    hw_accel: HardwareAccel,
    ffmpeg_path: &str,
) -> Vec<String> {
    let candidates = encoder_candidates_for(hw_accel, ffmpeg_path);
    codec_arguments_for_encoder(target, candidates[0], video_bitrate, audio_bitrate)
}

pub fn codec_arguments_for_encoder(
    target: FileFormat,
    v_codec: &str,
    video_bitrate: Option<u32>,
    audio_bitrate: Option<u32>,
) -> Vec<String> {
    let preset_args: &[&str] = match v_codec {
        "libx264" => &["-preset", "medium"],
        "h264_nvenc" => &["-preset", "p4"],
        _ => &[],
    };
    let mut args: Vec<String> = match target {
        FileFormat::Mp4 | FileFormat::M4v => {
            let mut v = vec!["-c:v", v_codec];
            v.extend_from_slice(preset_args);
            v.extend_from_slice(&["-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", "+faststart", "-f", "mp4"]);
            v
        }
        FileFormat::Ts => {
            let mut v = vec!["-c:v", v_codec];
            v.extend_from_slice(preset_args);
            v.extend_from_slice(&["-pix_fmt", "yuv420p", "-c:a", "aac", "-f", "mpegts"]);
            v
        }
        FileFormat::Mov => {
            let mut v = vec!["-c:v", v_codec];
            v.extend_from_slice(preset_args);
            v.extend_from_slice(&["-pix_fmt", "yuv420p", "-c:a", "aac", "-f", "mov"]);
            v
        }
        FileFormat::Mkv => {
            let mut v = vec!["-c:v", v_codec];
            v.extend_from_slice(preset_args);
            v.extend_from_slice(&["-pix_fmt", "yuv420p", "-c:a", "aac", "-f", "matroska"]);
            v
        }
        FileFormat::Webm => vec![
            "-c:v", "libvpx-vp9", "-b:v", "0", "-crf", "32", "-row-mt", "1", "-c:a", "libopus", "-f", "webm",
        ],
        FileFormat::Avi => vec![
            "-c:v", "mpeg4", "-vtag", "xvid", "-q:v", "4", "-c:a", "libmp3lame", "-f", "avi",
        ],
        FileFormat::Wmv => vec![
            "-c:v", "wmv2", "-q:v", "4", "-c:a", "wmav2", "-f", "asf",
        ],
        FileFormat::Flv => vec![
            "-c:v", "flv", "-q:v", "4", "-c:a", "libmp3lame", "-ar", "44100", "-f", "flv",
        ],
        FileFormat::ThreeGp => vec![
            "-c:v", "mpeg4", "-q:v", "5", "-c:a", "aac", "-ar", "44100", "-f", "3gp",
        ],
        FileFormat::Ogv => vec![
            "-c:v", "libtheora", "-q:v", "6", "-c:a", "libvorbis", "-q:a", "4", "-f", "ogg",
        ],
        _ => vec![],
    }
    .into_iter()
    .map(String::from)
    .collect();

    if let Some(vbr) = video_bitrate {
        if !matches!(target, FileFormat::Webm | FileFormat::Avi | FileFormat::Wmv | FileFormat::Flv | FileFormat::ThreeGp | FileFormat::Ogv) {
            args.extend([
                "-b:v".into(),
                vbr.to_string(),
                "-maxrate".into(),
                (((vbr as f64) * 1.4) as u32).to_string(),
                "-bufsize".into(),
                (vbr * 2).to_string(),
            ]);
        }
    } else if uses_h264(target) {
        if v_codec == "libx264" {
            args.extend(["-crf".into(), "20".into()]);
        } else {
            args.extend(["-b:v".into(), "6000k".into()]);
        }
    }

    if let Some(abr) = audio_bitrate {
        if !matches!(target, FileFormat::Avi | FileFormat::Wmv | FileFormat::Ogv) {
            args.extend(["-b:a".into(), abr.to_string()]);
        }
    }
    args
}

/// Runs FFmpeg with the given base args and target codec, automatically falling back
/// across available hardware encoders down to `libx264` if a GPU encoder fails at runtime.
#[allow(clippy::too_many_arguments)]
pub fn run_with_hw_fallback(
    ffmpeg_path: &str,
    base_args: &[String],
    target: FileFormat,
    video_bitrate: Option<u32>,
    audio_bitrate: Option<u32>,
    destination: &Path,
    hw_accel: HardwareAccel,
    purpose: &str,
    duration: Option<f64>,
    cancel: &AtomicBool,
    on_progress: &dyn Fn(f64),
) -> Result<(), String> {
    let candidates = if uses_h264(target) {
        encoder_candidates_for(hw_accel, ffmpeg_path)
    } else {
        vec!["libx264"]
    };
    let dest_str = destination.to_string_lossy().to_string();
    let mut last_err = String::new();

    for (idx, encoder) in candidates.iter().enumerate() {
        let mut args = base_args.to_vec();
        args.extend(codec_arguments_for_encoder(target, encoder, video_bitrate, audio_bitrate));
        args.push(dest_str.clone());

        match ffmpeg::run_streaming(ffmpeg_path, &args, purpose, duration, cancel, on_progress) {
            Ok(()) => {
                if idx > 0 {
                    crate::updater::log_info("video", &format!("{purpose} succeeded using fallback encoder {encoder}"));
                }
                return Ok(());
            }
            Err(err) => {
                if cancel.load(Ordering::Relaxed) || idx + 1 >= candidates.len() {
                    return Err(err);
                }
                crate::updater::log_warn(
                    "video",
                    &format!(
                        "{purpose}: encoder {encoder} failed ({err}), falling back to {}",
                        candidates[idx + 1]
                    ),
                );
                let _ = std::fs::remove_file(destination);
                last_err = err;
            }
        }
    }
    Err(last_err)
}

pub fn ffmpeg_convert(
    ffmpeg_path: &str,
    source: &Path,
    destination: &Path,
    target: FileFormat,
    video_filters: &[String],
    video_bitrate: Option<u32>,
    audio_bitrate: Option<u32>,
    cancel: &AtomicBool,
    on_progress: &dyn Fn(f64),
) -> Result<(), String> {
    ffmpeg_convert_with_accel(
        ffmpeg_path,
        source,
        destination,
        target,
        video_filters,
        video_bitrate,
        audio_bitrate,
        HardwareAccel::Cpu,
        cancel,
        on_progress,
    )
}

pub fn ffmpeg_convert_with_accel(
    ffmpeg_path: &str,
    source: &Path,
    destination: &Path,
    target: FileFormat,
    video_filters: &[String],
    video_bitrate: Option<u32>,
    audio_bitrate: Option<u32>,
    hw_accel: HardwareAccel,
    cancel: &AtomicBool,
    on_progress: &dyn Fn(f64),
) -> Result<(), String> {
    let duration = ffmpeg::probe_duration(ffmpeg_path, source);

    if target == FileFormat::Gif {
        let mut filters = video_filters.to_vec();
        filters.extend([
            "fps=12".into(),
            "scale='min(640,iw)':-2:flags=lanczos".into(),
            "split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=5".into(),
        ]);
        let args = vec![
            "-i".into(),
            source.to_string_lossy().to_string(),
            "-vf".into(),
            filters.join(","),
            "-loop".into(),
            "0".into(),
            "-f".into(),
            "gif".into(),
            destination.to_string_lossy().to_string(),
        ];
        return ffmpeg::run_streaming(ffmpeg_path, &args, "Creating GIF", duration, cancel, on_progress);
    }

    if target == FileFormat::Webp {
        let mut args = vec![
            "-i".into(),
            source.to_string_lossy().to_string(),
        ];
        if !video_filters.is_empty() {
            args.extend(["-vf".into(), video_filters.join(",")]);
        }
        args.extend([
            "-c:v".into(),
            "libwebp".into(),
            "-loop".into(),
            "0".into(),
            "-lossless".into(),
            "0".into(),
            "-q:v".into(),
            "75".into(),
            "-an".into(),
            "-f".into(),
            "webp".into(),
            destination.to_string_lossy().to_string(),
        ]);
        return ffmpeg::run_streaming(ffmpeg_path, &args, "Converting to animated WEBP", duration, cancel, on_progress);
    }

    let mut base_args = vec![
        "-i".into(),
        source.to_string_lossy().to_string(),
        "-map_metadata".into(),
        "0".into(),
    ];
    let mut filters = video_filters.to_vec();
    if matches!(target, FileFormat::Mp4 | FileFormat::Mov | FileFormat::Mkv | FileFormat::Webm) {
        filters.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".into());
    }
    if !filters.is_empty() {
        base_args.push("-vf".into());
        base_args.push(filters.join(","));
    }

    run_with_hw_fallback(
        ffmpeg_path,
        &base_args,
        target,
        video_bitrate,
        audio_bitrate,
        destination,
        hw_accel,
        &format!("Converting to {}", target.display_name()),
        duration,
        cancel,
        on_progress,
    )
}

pub fn convert(req: &ConversionRequest<'_>, stage_path: &Path) -> Result<(), String> {
    if matches!(req.target, FileFormat::Mp3 | FileFormat::M4r) {
        return audio_engine::ffmpeg_convert(
            &req.settings.ffmpeg_path,
            req.source,
            stage_path,
            req.target,
            &[],
            None,
            req.cancel,
            req.on_progress,
        );
    }
    ffmpeg_convert_with_accel(
        &req.settings.ffmpeg_path,
        req.source,
        stage_path,
        req.target,
        &[],
        None,
        None,
        req.settings.hw_accel,
        req.cancel,
        req.on_progress,
    )
}
