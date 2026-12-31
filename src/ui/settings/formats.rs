use super::*;
pub(super) fn render_formats_tab(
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
                    "ready" => (p.success_bg, p.success, format!("Ready Â· v{}", health.version.as_deref().unwrap_or("?"))),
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
                    if secondary_button(ui, p, "Browse ffmpeg.exeâ€¦", true).clicked()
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
            *crate::lock_or_recover(&dl_arc) = Some((0.02, "Starting downloadâ€¦".into()));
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

