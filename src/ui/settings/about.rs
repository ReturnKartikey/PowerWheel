use super::*;
pub(super) fn render_about_tab(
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
                .unwrap_or("Zero telemetry â€” checks only when requested."),
            |ui| {
                if accent_button(ui, p, if checking { "Checkingâ€¦" } else { "Check for updates" }, !checking, 148.0).clicked() {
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
            &format!("Release notes Â· v{}", env!("CARGO_PKG_VERSION")),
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
                format!("Static local binary Â· Zero cloud uploads ({} encoders)", health.encoders.len())
            } else {
                "Required for video & audio tools â€” one-click local install".into()
            };
            setting_row_icon(ui, p, "cpu", "FFmpeg local engine", &desc, |ui| {
                if health.status == "ready" {
                    let ver = health.version.as_deref().unwrap_or("ready").split('-').next().unwrap_or("ready");
                    ui.label(egui::RichText::new(format!("{ver}-x64")).size(12.0).monospace().color(p.ink_muted));
                } else if secondary_button(ui, p, "Configureâ€¦", true).clicked() {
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
                    "PowerWheel RS v{} ({}/{})\nRust edition 2024 Â· eframe 0.38.1 Â· wgpu 30\nScreen: {}\nFFmpeg: {:?}",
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
            "GNU GPL-3.0-only Â· Pure-Rust PowerWheel RS. Includes FFmpeg, Inter, Lucide & Rust crate notices.",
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

