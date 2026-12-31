use super::*;
pub(super) fn render_general_tab(
    ui: &mut Ui,
    core: &Arc<AppCore>,
    state: &mut SettingsUiState,
    p: &Palette,
) {
    ui.label(egui::RichText::new("General").font(font_semibold(26.0)).color(p.ink));
    ui.label(
        egui::RichText::new("A few thoughtful defaults. A smoother day.")
            .size(13.0)
            .color(p.ink_muted),
    );
    render_hero_banner(ui, state, p, false);

    let mut cfg = crate::read_or_recover(&core.settings).clone();
    let mut dirty = false;

    section_heading(ui, p, "Output");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row_icon(ui, p, "folder", "Save converted files", "", |ui| {
            let prev = cfg.output_location;
            if custom_select(
                ui,
                p,
                "set_out_loc",
                &mut cfg.output_location,
                &[
                    (OutputLocation::BesideOriginal, "Next to the original"),
                    (OutputLocation::Downloads, "Downloads"),
                    (OutputLocation::Desktop, "Desktop"),
                    (OutputLocation::Custom, "Custom folder"),
                ],
                182.0,
            ) && cfg.output_location != prev
            {
                if cfg.output_location == OutputLocation::Custom
                    && cfg.custom_output_dir.trim().is_empty()
                {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("Choose output folder")
                        .pick_folder()
                    {
                        cfg.custom_output_dir = dir.to_string_lossy().to_string();
                    } else {
                        cfg.output_location = prev;
                    }
                }
                dirty = true;
            }
        });
        if cfg.output_location == OutputLocation::Custom {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(&mut cfg.custom_output_dir).hint_text("Choose output folderâ€¦").desired_width(340.0)).changed() {
                    dirty = true;
                }
                if secondary_button(ui, p, "Browseâ€¦", true).clicked()
                    && let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        cfg.custom_output_dir = dir.to_string_lossy().to_string();
                        dirty = true;
                    }
            });
        }
        row_divider(ui, p);
        setting_row_icon(ui, p, "external-link", "Reveal results in File Explorer", "", |ui| {
            if toggle_switch_labeled(ui, p, &mut cfg.reveal_in_explorer).changed() {
                dirty = true;
            }
        });
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "trash",
            "Delete original after conversion",
            "Move the source file to the Windows Recycle Bin once conversion succeeds.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.delete_original_after_conversion).changed() {
                    dirty = true;
                }
            },
        );
    });

    section_heading(ui, p, "Startup & system tray behavior");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row_icon(
            ui,
            p,
            "power",
            "Start automatically at login",
            "Launches silently in the Windows background system tray when you sign in.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.launch_at_login).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "minus",
            "Start minimized to system tray",
            "Keep the main window hidden on launch so only the tray icon appears.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.start_minimized_to_tray).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "panel",
            "Close window to system tray",
            "Clicking the close button keeps PowerWheel active in the background tray instead of quitting.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.minimize_to_tray_on_close).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "mouse-pointer-click",
            "Enable Explorer / Desktop drag wheels",
            "Drag selected files while holding your modifier shortcut to pop open the radial wheel.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.enable_drag_wheels).changed() {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        setting_row_icon(
            ui,
            p,
            "layers",
            "Windows Explorer right-click menu",
            "Add PowerWheel RS Convert and Tools options when right-clicking files or folders.",
            |ui| {
                if toggle_switch_labeled(ui, p, &mut cfg.explorer_context_menu).changed() {
                    dirty = true;
                }
            },
        );
    });

    section_heading(ui, p, "Drag trigger & modifiers");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        setting_row_icon(
            ui,
            p,
            "mouse-pointer-click",
            "Trigger behavior",
            "Hold Shift / Shift + Alt while dragging, or just press once to keep the wheel open.",
            |ui| {
                let prev = cfg.drag_trigger_mode;
                segmented_toggle(
                    ui,
                    p,
                    &mut cfg.drag_trigger_mode,
                    &[(DragTriggerMode::Hold, "Hold"), (DragTriggerMode::Press, "Press to keep")],
                );
                if cfg.drag_trigger_mode != prev {
                    dirty = true;
                }
            },
        );
        row_divider(ui, p);
        for (slot, icon, title, desc, binding) in [
            (
                HotkeySlot::Convert,
                "arrow-left-right",
                "Conversion wheel",
                "Quick format targets while dragging",
                &cfg.drag_hotkeys.convert,
            ),
            (
                HotkeySlot::Tools,
                "sliders",
                "Tools wheel (31 tools)",
                "Media, PDF & subtitle editors while dragging",
                &cfg.drag_hotkeys.tools,
            ),
        ] {
            let recording = state.recording_hotkey == Some(slot);
            setting_row_icon(ui, p, icon, title, desc, |ui| {
                let btn_lbl = if recording { "Cancel" } else { "Change" };
                if secondary_button(ui, p, btn_lbl, true).clicked() {
                    state.hotkey_error = None;
                    state.recording_hotkey = if recording { None } else { Some(slot) };
                }
                ui.add_space(6.0);
                let kbd_text = if recording {
                    "Press keysâ€¦ (Esc cancels)".into()
                } else {
                    format_binding(binding)
                };
                badge_pill(
                    ui,
                    &kbd_text,
                    if recording { p.accent_soft } else { p.surface_low },
                    if recording { p.accent_text } else { p.ink },
                );
            });
            row_divider(ui, p);
        }
        if let Some(ref err) = state.hotkey_error {
            ui.label(egui::RichText::new(err).size(11.5).color(p.error));
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            let hint = if cfg.drag_trigger_mode == DragTriggerMode::Press {
                "Press the shortcut once while dragging files to keep the wheel open until you drop or hit Esc."
            } else {
                "Click Change and press a modifier (Ctrl, Alt, Shift) or modifier + key combo. Hold it while dragging."
            };
            ui.label(egui::RichText::new(hint).size(11.5).color(p.ink_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if compact_button(ui, p, "Reset hotkeys", true).clicked() {
                    cfg.drag_hotkeys = DragHotkeys::default();
                    state.hotkey_error = None;
                    dirty = true;
                }
            });
        });
    });

    section_heading(ui, p, "Excluded applications");
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            paint_icon(ui.painter(), ir, "shield", p.ink_muted, 1.5);
            ui.label(
                egui::RichText::new("Drag shortcuts stay off when a drag starts in these apps (e.g. CorelDRAW, Photoshop).")
                    .size(12.0)
                    .color(p.ink_muted),
            );
        });
        ui.add_space(6.0);
        let mut to_remove = None;
        for (k, v) in &cfg.excluded_applications {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(v).font(font_medium(12.5)).color(p.ink));
                ui.label(egui::RichText::new(k).size(11.0).monospace().color(p.ink_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if compact_button(ui, p, "Remove", true).clicked() {
                        to_remove = Some(k.clone());
                    }
                });
            });
            ui.add_space(2.0);
        }
        if let Some(k) = to_remove {
            cfg.excluded_applications.remove(&k);
            dirty = true;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if secondary_button(ui, p, "Browse .exeâ€¦", true).clicked()
                && let Some(f) = rfd::FileDialog::new()
                    .add_filter("Application", &["exe"])
                    .pick_file()
                    && let Some(name) = f.file_name().map(|n| n.to_string_lossy().to_string()) {
                        let key = name.to_lowercase();
                        let label = f
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| name.clone());
                        cfg.excluded_applications.insert(key, label);
                        dirty = true;
                    }
            if secondary_button(ui, p, "Pick running appâ€¦", true).clicked() {
                state.running_apps = crate::platform::win32_util::list_running_apps();
                state.show_running_picker = !state.show_running_picker;
            }
            ui.add(egui::TextEdit::singleline(&mut state.custom_exe_input).hint_text("e.g. photoshop.exe").desired_width(150.0));
            if compact_button(ui, p, "Add", !state.custom_exe_input.trim().is_empty()).clicked() {
                let exe = state.custom_exe_input.trim().to_lowercase();
                if !exe.is_empty() {
                    cfg.excluded_applications.insert(exe.clone(), exe);
                    state.custom_exe_input.clear();
                    dirty = true;
                }
            }
        });
        if state.show_running_picker {
            ui.add_space(6.0);
            if state.running_apps.is_empty() {
                ui.label(egui::RichText::new("No other visible apps detected.").size(11.5).color(p.ink_muted));
            } else {
                ui.horizontal_wrapped(|ui| {
                    for (exe, title) in state.running_apps.iter().take(16) {
                        if compact_button(ui, p, &format!("+ {title}"), true).clicked() {
                            cfg.excluded_applications.insert(exe.clone(), title.clone());
                            state.show_running_picker = false;
                            dirty = true;
                        }
                    }
                });
            }
        }
    });

    if dirty {
        let _ = core.save_settings(cfg);
    }
}

