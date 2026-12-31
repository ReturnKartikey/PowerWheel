use super::*;
pub(super) fn render_appearance_tab(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut SettingsUiState,
    p: &Palette,
) {
    ui.label(egui::RichText::new("Appearance").font(font_semibold(26.0)).color(p.ink));
    ui.label(
        egui::RichText::new("Make your workspace feel like yours.")
            .size(13.0)
            .color(p.ink_muted),
    );
    ui.add_space(12.0);

    let mut cfg = crate::read_or_recover(&core.settings).clone();
    let mut dirty = false;

    section_heading(ui, p, "Theme & accent");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row(ui, p, "Theme", "Choose System, Light, or Dark appearance.", |ui| {
            let prev = cfg.appearance_mode;
            segmented_toggle(
                ui,
                p,
                &mut cfg.appearance_mode,
                &[
                    (AppearanceMode::System, "System"),
                    (AppearanceMode::Light, "Light"),
                    (AppearanceMode::Dark, "Dark"),
                ],
            );
            if cfg.appearance_mode != prev {
                dirty = true;
            }
        });
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "palette",
            "Sync with Windows accent color",
            "Match buttons, toggles, wheels, and highlights to your Windows personalization color.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.sync_windows_accent).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "panel",
            "Progress indicator",
            "Off, corner status card, or animated top-center pill.",
            |ui| {
                let mut cur = if !cfg.show_progress_island {
                    ProgressIndicatorOption::Off
                } else if cfg.progress_style == ProgressStyle::Card {
                    ProgressIndicatorOption::Card
                } else {
                    ProgressIndicatorOption::Pill
                };
                let prev = cur;
                segmented_toggle(
                    ui,
                    p,
                    &mut cur,
                    &[
                        (ProgressIndicatorOption::Off, "Off"),
                        (ProgressIndicatorOption::Card, "Corner card"),
                        (ProgressIndicatorOption::Pill, "Top pill"),
                    ],
                );
                if cur != prev {
                    match cur {
                        ProgressIndicatorOption::Off => cfg.show_progress_island = false,
                        ProgressIndicatorOption::Card => {
                            cfg.show_progress_island = true;
                            cfg.progress_style = ProgressStyle::Card;
                        }
                        ProgressIndicatorOption::Pill => {
                            cfg.show_progress_island = true;
                            cfg.progress_style = ProgressStyle::Pill;
                        }
                    }
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "droplet",
            "Island surface",
            "Solid matte obsidian or translucent glass notch material.",
            |ui| {
                let prev = cfg.notch_surface;
                segmented_toggle(
                    ui,
                    p,
                    &mut cfg.notch_surface,
                    &[(NotchSurface::Black, "Obsidian"), (NotchSurface::Glass, "Glass")],
                );
                if cfg.notch_surface != prev {
                    dirty = true;
                }
            },
        );
    });

    section_heading(ui, p, "Radial drag wheel");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 230.0).max(260.0));
                setting_row(ui, p, "Wheel style", "", |ui| {
                    let prev = cfg.wheel_style;
                    segmented_toggle(
                        ui,
                        p,
                        &mut cfg.wheel_style,
                        &[
                            (WheelStyle::PrecisionDial, "Precision dial"),
                            (WheelStyle::RoundedPetals, "Rounded petals"),
                        ],
                    );
                    if cfg.wheel_style != prev {
                        dirty = true;
                    }
                });
                row_divider(ui, p);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Wheel size").font(font_medium(13.5)).color(p.ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if cfg.wheel_size != 380 && compact_button(ui, p, "Reset", true).clicked() {
                            cfg.wheel_size = 380;
                            dirty = true;
                        }
                        let mut sz = cfg.wheel_size as i32;
                        if ui
                            .add(egui::Slider::new(&mut sz, 280..=560).suffix(" px"))
                            .changed()
                        {
                            cfg.wheel_size = sz as u32;
                            dirty = true;
                        }
                    });
                });
                row_divider(ui, p);
                setting_row(
                    ui,
                    p,
                    "Show hub hints & file count",
                    "Display active selection pill and release prompt inside the wheel.",
                    |ui| {
                        if toggle_switch_labeled(ui, p, &mut cfg.show_wheel_hints).changed() {
                            dirty = true;
                        }
                    },
                );
                row_divider(ui, p);
                setting_row(
                    ui,
                    p,
                    "Wheel hover sound",
                    "Play a subtle click sound when hovering over options inside the wheel.",
                    |ui| {
                        if toggle_switch_labeled(ui, p, &mut cfg.wheel_hover_sound).changed() {
                            dirty = true;
                        }
                    },
                );
                row_divider(ui, p);
                setting_row(
                    ui,
                    p,
                    "Reduce motion",
                    "Minimize spring transitions on the radial wheel and progress island.",
                    |ui| {
                        if toggle_switch_labeled(ui, p, &mut cfg.reduce_motion).changed() {
                            dirty = true;
                        }
                    },
                );
            });

            // Live interactive pure-Rust SVG wheel preview (real hover, sound, size & pin order!)
            let base_formats = [
                FileFormat::Webp,
                FileFormat::Png,
                FileFormat::Jpg,
                FileFormat::Pdf,
                FileFormat::Avif,
                FileFormat::Tiff,
            ];
            let visible_formats: Vec<FileFormat> = base_formats
                .iter()
                .copied()
                .filter(|f| !cfg.hidden_wheel_formats.iter().any(|h| h == f.key()))
                .collect();
            let ordered_formats = apply_wheel_order(
                if visible_formats.is_empty() {
                    vec![FileFormat::Webp]
                } else {
                    visible_formats
                },
                &cfg.pinned_wheel_formats,
                |f: &FileFormat| f.key(),
            );
            let sample: Vec<RadialItem> = ordered_formats
                .into_iter()
                .take(8)
                .map(RadialItem::from_format)
                .collect();

            // True 1:2 proportional scale reflecting the actual Wheel size (280px -> 140px, 380px -> 190px, 560px -> 280px)
            let display_sz = (cfg.wheel_size as f32 * 0.5).clamp(140.0, 280.0);

            ui.vertical_centered(|ui| {
                let (wheel_rect, wheel_resp) =
                    ui.allocate_exact_size(Vec2::splat(display_sz), Sense::click());

                // Hit-test cursor position against actual wheel geometry
                let new_hover = wheel_resp.hover_pos().and_then(|pos| {
                    let dx = (pos.x - wheel_rect.center().x) as f64;
                    let dy = (pos.y - wheel_rect.center().y) as f64;
                    wedge_index_at_size(dx, dy, sample.len(), display_sz as f64)
                });
                if new_hover != state.wheel_preview_hovered {
                    if new_hover.is_some() && cfg.wheel_hover_sound {
                        core.audio.play_hover_tick();
                    }
                    state.wheel_preview_hovered = new_hover;
                }
                if new_hover.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if wheel_resp.clicked() && cfg.wheel_hover_sound && new_hover.is_some() {
                    core.audio.play_hover_tick();
                }

                let active_idx = state
                    .wheel_preview_hovered
                    .filter(|&i| i < sample.len());
                let hub_label = active_idx
                    .and_then(|i| sample.get(i))
                    .map(|it| it.label.as_str())
                    .unwrap_or("Convert");

                let order_sig = sample
                    .iter()
                    .map(|it| it.id.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                let cache_key = format!(
                    "{:?}-{}-{}-{}-{:?}-{order_sig}",
                    cfg.wheel_style,
                    cfg.show_wheel_hints,
                    p.is_light,
                    p.accent_hex_str(),
                    active_idx,
                );
                let tex = if let Some(existing) = state.wheel_preview_cache.get(&cache_key) {
                    existing.clone()
                } else if let Some((rgba, w, h)) = render_wheel_preview_rgba(
                    &sample,
                    active_idx,
                    hub_label,
                    cfg.wheel_style,
                    cfg.show_wheel_hints,
                    p.is_light,
                    p.accent_hex_str(),
                    240,
                ) {
                    let t = rgba_to_texture(
                        ui.ctx(),
                        &format!("settings_wheel_prev_{}", state.wheel_preview_cache.len()),
                        &rgba,
                        w,
                        h,
                    );
                    if state.wheel_preview_cache.len() > 32 {
                        state.wheel_preview_cache.clear();
                    }
                    state.wheel_preview_cache.insert(cache_key, t.clone());
                    t
                } else {
                    return;
                };
                ui.painter().image(
                    tex.id(),
                    wheel_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                ui.add_space(4.0);
                let caption = if let Some(idx) = active_idx {
                    format!("Preview: {} Â· {} px", sample[idx].label, cfg.wheel_size)
                } else {
                    format!("Hover wheel to test Â· {} px", cfg.wheel_size)
                };
                ui.label(
                    egui::RichText::new(caption)
                        .size(11.0)
                        .color(if active_idx.is_some() { p.accent_text } else { p.ink_subtle }),
                );
            });
        });
    });

    section_heading(ui, p, "Customize wheel items");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        segmented_toggle(
            ui,
            p,
            &mut state.wheel_customize_formats,
            &[(true, "Formats"), (false, "Tools")],
        );
        ui.add_space(8.0);
        if state.wheel_customize_formats {
            ui.horizontal_wrapped(|ui| {
                for &fmt in &[
                    FileFormat::Jpg, FileFormat::Png, FileFormat::Webp, FileFormat::Avif,
                    FileFormat::Heic, FileFormat::Tiff, FileFormat::Bmp, FileFormat::Ico,
                    FileFormat::Pdf, FileFormat::Docx, FileFormat::Txt, FileFormat::Mp4,
                    FileFormat::Mp3, FileFormat::Wav, FileFormat::Flac, FileFormat::Gif,
                ] {
                    let key = fmt.key().to_string();
                    let hidden = cfg.hidden_wheel_formats.contains(&key);
                    let pinned = cfg.pinned_wheel_formats.contains(&key);
                    let text = if hidden {
                        format!("{} (hidden)", fmt.display_name())
                    } else if pinned {
                        format!("â˜… {}", fmt.display_name())
                    } else {
                        fmt.display_name().to_string()
                    };
                    if ui.selectable_label(pinned && !hidden, text).clicked() {
                        if hidden {
                            cfg.hidden_wheel_formats.retain(|h| h != &key);
                        } else if pinned {
                            cfg.pinned_wheel_formats.retain(|x| x != &key);
                            cfg.hidden_wheel_formats.push(key);
                        } else {
                            cfg.pinned_wheel_formats.push(key);
                        }
                        dirty = true;
                    }
                }
            });
            ui.label(
                egui::RichText::new("Click to cycle: Normal â†’ â˜… Pinned first â†’ Hidden.")
                    .size(11.0)
                    .color(p.ink_subtle),
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                for &tool in ToolID::ALL {
                    let key = tool.key().to_string();
                    let hidden = cfg.hidden_wheel_tools.contains(&key);
                    let pinned = cfg.pinned_wheel_tools.contains(&key);
                    let text = if hidden {
                        format!("{} (hidden)", tool.title())
                    } else if pinned {
                        format!("â˜… {}", tool.title())
                    } else {
                        tool.title().to_string()
                    };
                    if ui.selectable_label(pinned && !hidden, text).clicked() {
                        if hidden {
                            cfg.hidden_wheel_tools.retain(|h| h != &key);
                        } else if pinned {
                            cfg.pinned_wheel_tools.retain(|x| x != &key);
                            cfg.hidden_wheel_tools.push(key);
                        } else {
                            cfg.pinned_wheel_tools.push(key);
                        }
                        dirty = true;
                    }
                }
            });
        }
    });

    if dirty {
        let _ = core.save_settings(cfg);
    }
}

