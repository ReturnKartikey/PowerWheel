use super::*;
pub(super) fn render_modal(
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
            "Changelog Â· v2.0.0",
            "Synced with GitHub Releases Â· ReturnKartikey/PowerWheel",
        ),
        ModalKind::Feedback => (
            "Send Feedback",
            "Share ideas, bug reports, or questions directly with Kartikey",
        ),
        ModalKind::Privacy => (
            "Privacy Policy",
            "Your files stay on your PC â€” always.",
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
                                ("Custom & Resizable Wheel: ", "Resize the Explorer wheel (280â€“560px) and choose which formats, tools, and actions appear."),
                                ("Faster Organize PDF: ", "Instant pure-Rust hayro thumbnail rendering with direct reordering and PDF annotations."),
                                ("Windows Accent & Auto-Updates: ", "Optional Windows accent color sync and seamless Stable/Beta GitHub updates."),
                            ] {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.label(egui::RichText::new("â€¢  ").color(p.ink_muted).size(13.0));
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
                                                egui::RichText::new("Write your feedback or steps to reproduceâ€¦")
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
                                "PowerWheel RS v{} ({}/{}) Â· Screen: {} Â· FFmpeg: {:?}",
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
                                            "PowerWheel RS v2.0.0 â€” Release Notes\n\nâ€¢ 100% Pure Rust rewrite (Edition 2024, eframe 0.38.1, wgpu 30)\nâ€¢ Native Windows Segoe UI Regular/SemiBold typography & Lucide 1.89 icons\nâ€¢ Native Win11 DWM rounded corners & UpdateLayeredWindow overlays\nâ€¢ Pure-Rust PDF Editor & Annotator (hayro + lopdf, zero PDF.js)\nâ€¢ All 31 interactive media, image, audio & PDF tools\nâ€¢ Branded NSIS installer & uninstaller (11.47 MB, zero WebView2)".into()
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
