use crate::ui::icons::{paint_brand_mark, paint_icon};
use crate::ui::theme::{font_medium, font_semibold, Palette};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Response, Sense, Shadow,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand,
};
use image::DynamicImage;

/// Smooth deceleration curve approximating CSS `cubic-bezier(0.2, 0, 0, 1)`.
pub fn ease_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// Exact fast-start, silky-deceleration curve matching original `var(--ot-ease-out)` (`cubic-bezier(0.2, 0, 0, 1)`).
pub fn ease_out_quint(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powf(4.2)
}

/// Clickable accent text link with pointer hand cursor and hover underline (never I-beam).
pub fn clickable_link(ui: &mut Ui, p: &Palette, text: &str, font: FontId) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), p.accent_text);
    let desired = Vec2::new(galley.size().x, galley.size().y + 2.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let color = if resp.hovered() {
        p.accent_hover
    } else {
        p.accent_text
    };
    ui.painter().text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        color,
    );
    if resp.hovered() {
        ui.painter().line_segment(
            [
                Pos2::new(rect.left(), rect.bottom() - 1.0),
                Pos2::new(rect.right(), rect.bottom() - 1.0),
            ],
            Stroke::new(1.0, color),
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Primary accent button with leading Lucide icon (matching original Send Feedback CTA).
pub fn accent_button_icon(
    ui: &mut Ui,
    p: &Palette,
    icon: &str,
    label: &str,
    enabled: bool,
    min_width: f32,
) -> Response {
    let fid = font_semibold(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), fid.clone(), p.on_accent);
    let icon_sz = 14.0;
    let gap = 7.0;
    let desired = Vec2::new((galley.size().x + icon_sz + gap + 32.0).max(min_width), 34.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);
    let draw_rect = if enabled && resp.is_pointer_button_down_on() {
        rect.shrink2(Vec2::new(1.0, 1.0)).translate(Vec2::new(0.0, 0.5))
    } else {
        rect
    };
    let fill = if !enabled {
        Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 115)
    } else if resp.hovered() {
        p.accent_hover
    } else {
        p.accent
    };
    let fg = if !enabled {
        Color32::from_rgba_unmultiplied(p.on_accent.r(), p.on_accent.g(), p.on_accent.b(), 180)
    } else {
        p.on_accent
    };
    ui.painter().rect_filled(draw_rect, 6.0, fill);
    let content_w = icon_sz + gap + galley.size().x;
    let start_x = draw_rect.center().x - content_w * 0.5;
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(start_x + icon_sz * 0.5, draw_rect.center().y),
            Vec2::splat(icon_sz),
        ),
        icon,
        fg,
        1.7,
    );
    ui.painter().text(
        Pos2::new(start_x + icon_sz + gap, draw_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        fid,
        fg,
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Accent-filled segmented tabs matching original `Send Feedback` category picker.
pub fn accent_segmented_tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    let total_w: f32 = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap(label.to_string(), font_medium(12.5), p.ink)
                .size()
                .x
                + 24.0
        })
        .sum::<f32>()
        + (options.len().saturating_sub(1) as f32) * 2.0
        + 8.0;
    ui.allocate_ui(Vec2::new(total_w, 32.0), |ui| {
        egui::Frame::new()
            .fill(p.surface_low)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(3))
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for &(val, label) in options {
                        let active = *current == val;
                        let galley = ui.painter().layout_no_wrap(
                            label.to_string(),
                            font_medium(12.5),
                            if active { p.on_accent } else { p.ink_muted },
                        );
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(galley.size().x + 24.0, 26.0),
                            Sense::click(),
                        );
                        if active {
                            ui.painter().rect_filled(rect, 6.0, p.accent);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 6.0, p.card);
                        }
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            font_medium(12.5),
                            if active { p.on_accent } else if resp.hovered() { p.ink } else { p.ink_muted },
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() && !active {
                            *current = val;
                            changed = true;
                        }
                    }
                });
            });
    });
    changed
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    let units = ["B", "KB", "MB", "GB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < units.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if val >= 100.0 || idx == 0 {
        format!("{val:.0} {}", units[idx])
    } else {
        format!("{val:.1} {}", units[idx])
    }
}

pub fn format_timecode(seconds: f64, tenths: bool) -> String {
    let clamped = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    let hrs = (clamped / 3600.0).floor() as u64;
    let mins = ((clamped % 3600.0) / 60.0).floor() as u64;
    let secs = clamped % 60.0;
    let sec_str = if tenths {
        format!("{:04.1}", secs)
    } else {
        format!("{:02}", secs.floor() as u64)
    };
    if hrs > 0 {
        format!("{hrs}:{mins:02}:{sec_str}")
    } else {
        format!("{mins}:{sec_str}")
    }
}

pub fn format_size_delta(input: Option<u64>, output: Option<u64>) -> Option<(String, bool)> {
    let i = input?;
    let o = output?;
    if i == 0 || o == 0 {
        return None;
    }
    let pct = (((o as f64 - i as f64) / i as f64) * 100.0).round() as i64;
    let sign = if pct > 0 { "+" } else { "" };
    Some((
        format!("{} → {} ({sign}{pct}%)", format_bytes(i), format_bytes(o)),
        o < i,
    ))
}

pub fn estimate_compressed_size(
    total_bytes: u64,
    strong: bool,
    resize_long_edge: u32,
    target_bytes: Option<u64>,
    is_pdf: bool,
) -> Option<String> {
    if total_bytes == 0 {
        return None;
    }
    let mut low = if strong {
        if is_pdf { 0.28 } else { 0.25 }
    } else if is_pdf {
        0.45
    } else {
        0.40
    };
    let mut high = if strong {
        if is_pdf { 0.58 } else { 0.55 }
    } else if is_pdf {
        0.80
    } else {
        0.75
    };
    if resize_long_edge > 0 && resize_long_edge <= 1280 {
        low *= 0.72;
        high *= 0.75;
    } else if resize_long_edge > 0 && resize_long_edge <= 1600 {
        low *= 0.85;
        high *= 0.88;
    }
    let low_b = ((total_bytes as f64 * low).round() as u64).max(1024);
    let high_b = ((total_bytes as f64 * high).round() as u64).max(low_b);
    if let Some(cap) = target_bytes
        && cap > 0 {
            return Some(format!("Target ≤ {}", format_bytes(cap)));
        }
    Some(format!("~{}–{}", format_bytes(low_b), format_bytes(high_b)))
}

pub fn dynamic_image_to_texture(
    ctx: &egui::Context,
    name: &str,
    img: &DynamicImage,
) -> TextureHandle {
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    ctx.load_texture(name, color_image, TextureOptions::LINEAR)
}

pub fn rgba_to_texture(
    ctx: &egui::Context,
    name: &str,
    rgba: &[u8],
    w: u32,
    h: u32,
) -> TextureHandle {
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba);
    ctx.load_texture(name, color_image, TextureOptions::LINEAR)
}

pub fn draw_checkerboard(painter: &egui::Painter, rect: Rect) {
    let tile = 12.0;
    let c1 = Color32::from_rgb(43, 45, 49);
    let c2 = Color32::from_rgb(54, 57, 63);
    painter.rect_filled(rect, 0.0, c1);
    let mut y = rect.min.y;
    let mut row = 0usize;
    while y < rect.max.y {
        let mut x = rect.min.x;
        let mut col = row % 2;
        while x < rect.max.x {
            if col % 2 == 1 {
                let r = Rect::from_min_max(
                    Pos2::new(x, y),
                    Pos2::new((x + tile).min(rect.max.x), (y + tile).min(rect.max.y)),
                );
                painter.rect_filled(r, 0.0, c2);
            }
            x += tile;
            col += 1;
        }
        y += tile;
        row += 1;
    }
}

/// Seamless 56px Windows 11-style caption bar matching the original PowerWheel header.
/// Returns `true` if the user clicked the close button.
pub fn titlebar<R>(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    subtitle: Option<&str>,
    center_content: impl FnOnce(&mut Ui) -> R,
    right_extra: impl FnOnce(&mut Ui),
) -> (bool, R) {
    let mut close_clicked = false;
    let bar_h = 56.0;
    let is_max = ui
        .ctx()
        .input(|i| i.viewport().maximized.unwrap_or(false));

    let (bar_rect, bar_resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), bar_h),
        Sense::click_and_drag(),
    );
    ui.painter().rect_filled(bar_rect, 0.0, p.bg);

    if bar_resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if bar_resp.double_clicked_by(egui::PointerButton::Primary) {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!is_max));
    }

    // Left: 24x24 BrandLogo + 15px Title + Optional Subtitle
    let icon_rect = Rect::from_center_size(
        Pos2::new(bar_rect.left() + 28.0, bar_rect.center().y),
        Vec2::splat(24.0),
    );
    paint_brand_mark(ui.painter(), icon_rect, p.accent);
    let title_pos = Pos2::new(bar_rect.left() + 50.0, bar_rect.center().y);
    let title_galley = ui.painter().layout_no_wrap(
        title.to_string(),
        font_medium(15.0),
        p.ink,
    );
    let title_w = title_galley.size().x;
    ui.painter().galley(
        Pos2::new(title_pos.x, title_pos.y - title_galley.size().y * 0.5),
        title_galley,
        p.ink,
    );
    if let Some(sub) = subtitle
        && !sub.is_empty() {
            ui.painter().text(
                Pos2::new(title_pos.x + title_w + 10.0, bar_rect.center().y),
                Align2::LEFT_CENTER,
                "/",
                FontId::proportional(13.0),
                p.border,
            );
            ui.painter().text(
                Pos2::new(title_pos.x + title_w + 22.0, bar_rect.center().y),
                Align2::LEFT_CENTER,
                sub,
                FontId::proportional(13.0),
                p.ink_muted,
            );
        }

    // Center slot — horizontal wrapper prevents bordered pill Frames from stretching to 400px
    let center_rect = Rect::from_center_size(bar_rect.center(), Vec2::new(420.0, 40.0));
    let mut center_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(center_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let inner_w = center_ui.available_width();
    if title == "PowerWheel" {
        // Mathematically center the Convert / Tools segmented pill
        let convert_w = ui
            .painter()
            .layout_no_wrap("Convert".into(), font_medium(13.0), p.ink)
            .size()
            .x
            + 28.0;
        let tools_w = ui
            .painter()
            .layout_no_wrap("Tools".into(), font_medium(13.0), p.ink)
            .size()
            .x
            + 28.0;
        let pill_w = convert_w + tools_w + 8.0;
        center_ui.add_space(((inner_w - pill_w) * 0.5).max(0.0));
    } else {
        center_ui.add_space(((inner_w - 260.0) * 0.5).max(0.0));
    }
    let center_out = center_content(&mut center_ui);

    // Right caption controls (48px each, close 50px)
    let btn_w = 48.0;
    let close_w = 50.0;
    let right_x = bar_rect.right();
    let close_rect = Rect::from_min_max(
        Pos2::new(right_x - close_w, bar_rect.top()),
        Pos2::new(right_x, bar_rect.bottom()),
    );
    let max_rect = Rect::from_min_max(
        Pos2::new(close_rect.left() - btn_w, bar_rect.top()),
        Pos2::new(close_rect.left(), bar_rect.bottom()),
    );
    let min_rect = Rect::from_min_max(
        Pos2::new(max_rect.left() - btn_w, bar_rect.top()),
        Pos2::new(max_rect.left(), bar_rect.bottom()),
    );

    let extra_rect = Rect::from_min_max(
        Pos2::new(min_rect.left() - 56.0, bar_rect.top() + 8.0),
        Pos2::new(min_rect.left() - 6.0, bar_rect.bottom() - 8.0),
    );
    let mut extra_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(extra_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    right_extra(&mut extra_ui);

    let min_resp = ui.interact(min_rect, ui.scope_id().with("cap_min"), Sense::click());
    if min_resp.hovered() {
        ui.painter().rect_filled(min_rect, 0.0, p.surface_high);
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(min_rect.center(), Vec2::splat(12.0)),
        "minus",
        if min_resp.hovered() { p.ink } else { p.ink_muted },
        1.15,
    );
    if min_resp.clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }

    let max_resp = ui.interact(max_rect, ui.scope_id().with("cap_max"), Sense::click());
    if max_resp.hovered() {
        ui.painter().rect_filled(max_rect, 0.0, p.surface_high);
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(max_rect.center(), Vec2::splat(12.0)),
        if is_max { "restore" } else { "square" },
        if max_resp.hovered() { p.ink } else { p.ink_muted },
        1.15,
    );
    if max_resp.clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!is_max));
    }

    let close_resp = ui.interact(close_rect, ui.scope_id().with("cap_close"), Sense::click());
    if close_resp.hovered() {
        ui.painter()
            .rect_filled(close_rect, 0.0, Color32::from_rgb(196, 43, 28));
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(close_rect.center(), Vec2::splat(12.0)),
        "close",
        if close_resp.hovered() {
            Color32::WHITE
        } else {
            p.ink_muted
        },
        1.15,
    );
    if close_resp.clicked() {
        close_clicked = true;
    }

    (close_clicked, center_out)
}

/// Immediate tactile toggle switch with smooth animated knob matching screenshot-3.png.
pub fn toggle_switch(ui: &mut Ui, p: &Palette, on: &mut bool) -> Response {
    let desired = Vec2::new(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let off_bg = if p.is_light { Color32::from_rgb(224, 221, 214) } else { Color32::from_rgb(42, 41, 38) };
    let bg = lerp_color(off_bg, p.accent, t);
    let border = if *on { p.accent } else { p.ink_subtle };
    ui.painter().rect_filled(rect, 11.0, bg);
    ui.painter()
        .rect_stroke(rect, 11.0, Stroke::new(1.0, border), StrokeKind::Inside);

    let knob_x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    let knob_r = if resp.is_pointer_button_down_on() { 7.5 } else { 8.0 };
    let knob_col = if *on {
        p.on_accent
    } else if p.is_light {
        Color32::WHITE
    } else {
        Color32::from_rgb(168, 164, 155)
    };
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), knob_r, knob_col);
    resp
}

/// Toggle switch with leading `On` / `Off` label matching original SettingsWindow.
pub fn toggle_switch_labeled(ui: &mut Ui, p: &Palette, on: &mut bool) -> Response {
    let resp = toggle_switch(ui, p, on);
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(if *on { "On" } else { "Off" })
            .size(12.0)
            .color(if *on { p.ink_muted } else { p.ink_subtle }),
    );
    resp
}

/// Clean bordered search input with trailing magnifying glass icon.
pub struct SearchInputResponse {
    pub changed: bool,
    pub cleared: bool,
    pub enter_pressed: bool,
    pub escape_pressed: bool,
    pub focused: bool,
    pub response: Response,
}

pub fn search_input(ui: &mut Ui, p: &Palette, text: &mut String, hint: &str, width: f32) -> SearchInputResponse {
    search_input_with_id(ui, p, text, hint, width, ui.make_persistent_id(hint), false)
}

pub fn search_input_with_id(
    ui: &mut Ui,
    p: &Palette,
    text: &mut String,
    hint: &str,
    width: f32,
    id: egui::Id,
    request_focus: bool,
) -> SearchInputResponse {
    let height = 34.0;
    let (rect, outer_resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let ctx = ui.ctx().clone();
    let is_focused = ctx.memory(|m| m.has_focus(id));
    let is_hovered = outer_resp.hovered()
        || ctx.input(|i| i.pointer.hover_pos().is_some_and(|pos| rect.contains(pos)));

    // Paint single crisp border + subtle translucent halo (no harsh double egui outline)
    let fill = if is_focused { p.card } else if is_hovered { lerp_color(p.card, p.surface_low, 0.35) } else { p.card };
    let border_col = if is_focused {
        p.accent
    } else if is_hovered {
        lerp_color(p.border, p.ink_muted, 0.38)
    } else {
        p.border
    };
    if is_focused {
        let halo_col = Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 38);
        ui.painter().rect_stroke(
            rect.expand(1.5),
            8.5,
            Stroke::new(3.0, halo_col),
            StrokeKind::Inside,
        );
    }
    ui.painter().rect_filled(rect, 7.0, fill);
    ui.painter().rect_stroke(
        rect,
        7.0,
        Stroke::new(1.0, border_col),
        StrokeKind::Inside,
    );

    // Right slot: clickable clear (×) button when typing, magnifying glass icon when empty
    let right_slot = Rect::from_center_size(Pos2::new(rect.right() - 16.0, rect.center().y), Vec2::splat(20.0));
    let has_text = !text.is_empty();
    let mut cleared = false;

    // Text input rect with generous left padding so caret never hugs the border or placeholder
    let text_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0, rect.top() + 5.0),
        Pos2::new(rect.right() - 32.0, rect.bottom() - 5.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(text_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    // Disable egui's built-in thick orange TextEdit focus ring completely
    {
        let visuals = child.visuals_mut();
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.hovered.bg_stroke = Stroke::NONE;
        visuals.widgets.active.bg_stroke = Stroke::NONE;
        visuals.selection.stroke = Stroke::NONE;
        visuals.text_cursor.stroke = Stroke::new(1.4, p.ink);
    }

    let edit_resp = child.add(
        egui::TextEdit::singleline(text)
            .id(id)
            .frame(egui::Frame::NONE)
            .font(FontId::proportional(13.0))
            .text_color(p.ink)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new(hint).color(p.ink_muted).size(13.0))
            .desired_width(text_rect.width()),
    );

    if request_focus || (outer_resp.clicked() && !has_text) {
        edit_resp.request_focus();
    } else if outer_resp.clicked() && !right_slot.contains(outer_resp.interact_pointer_pos().unwrap_or_default()) {
        edit_resp.request_focus();
    }

    if has_text {
        let clear_resp = ui.interact(right_slot, id.with("clear_btn"), Sense::click());
        let icon_col = if clear_resp.hovered() { p.ink } else { p.ink_muted };
        if clear_resp.hovered() {
            ui.painter().rect_filled(right_slot, 5.0, p.surface_high);
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        paint_icon(
            ui.painter(),
            Rect::from_center_size(right_slot.center(), Vec2::splat(13.0)),
            "x",
            icon_col,
            1.7,
        );
        if clear_resp.clicked() {
            text.clear();
            cleared = true;
            edit_resp.request_focus();
        }
    } else {
        let icon_col = if is_focused { p.accent_text } else { p.ink_muted };
        paint_icon(
            ui.painter(),
            Rect::from_center_size(right_slot.center(), Vec2::splat(14.0)),
            "search",
            icon_col,
            1.5,
        );
    }

    let focused_now = edit_resp.has_focus() || is_focused;
    let enter_pressed = focused_now && ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let escape_pressed = focused_now && ctx.input(|i| i.key_pressed(egui::Key::Escape));

    SearchInputResponse {
        changed: edit_resp.changed() || cleared,
        cleared,
        enter_pressed,
        escape_pressed,
        focused: focused_now,
        response: edit_resp,
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Primary accent button with tactile press scaling and hover tint.
pub fn accent_button(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    enabled: bool,
    min_width: f32,
) -> Response {
    let fid = font_semibold(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), fid.clone(), p.on_accent);
    let desired = Vec2::new((galley.size().x + 36.0).max(min_width), 36.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);
    let draw_rect = if enabled && resp.is_pointer_button_down_on() {
        rect.shrink2(Vec2::new(1.0, 1.0)).translate(Vec2::new(0.0, 0.5))
    } else {
        rect
    };
    let fill = if !enabled {
        p.surface_high
    } else if resp.hovered() {
        p.accent_hover
    } else {
        p.accent
    };
    let fg = if !enabled { p.ink_subtle } else { p.on_accent };
    ui.painter().rect_filled(draw_rect, 7.0, fill);
    ui.painter().text(
        draw_rect.center(),
        Align2::CENTER_CENTER,
        label,
        fid,
        fg,
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn secondary_button_icon(
    ui: &mut Ui,
    p: &Palette,
    icon: &str,
    label: &str,
    enabled: bool,
) -> Response {
    let fid = font_medium(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), fid.clone(), p.ink);
    let icon_sz = 14.0;
    let gap = 8.0;
    let desired = Vec2::new(galley.size().x + icon_sz + gap + 28.0, 34.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);
    let draw_rect = if enabled && resp.is_pointer_button_down_on() {
        rect.translate(Vec2::new(0.0, 0.5))
    } else {
        rect
    };
    let fill = if enabled && resp.hovered() {
        p.surface_high
    } else {
        p.card
    };
    let border = if enabled && resp.hovered() {
        p.ink_subtle
    } else {
        p.border
    };
    ui.painter().rect_filled(draw_rect, 6.0, fill);
    ui.painter()
        .rect_stroke(draw_rect, 6.0, Stroke::new(1.0, border), StrokeKind::Inside);
    let content_w = icon_sz + gap + galley.size().x;
    let start_x = draw_rect.center().x - content_w * 0.5;
    let fg = if enabled { p.ink } else { p.ink_subtle };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(start_x + icon_sz * 0.5, draw_rect.center().y),
            Vec2::splat(icon_sz),
        ),
        icon,
        if enabled { p.ink_muted } else { p.ink_subtle },
        1.6,
    );
    ui.painter().text(
        Pos2::new(start_x + icon_sz + gap, draw_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        fid,
        fg,
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn compact_button(ui: &mut Ui, p: &Palette, label: &str, enabled: bool) -> Response {
    let fid = font_medium(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), fid.clone(), p.ink);
    let desired = Vec2::new(galley.size().x + 22.0, 26.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);
    let draw_rect = if enabled && resp.is_pointer_button_down_on() {
        rect.translate(Vec2::new(0.0, 0.5))
    } else {
        rect
    };
    let fill = if enabled && resp.hovered() {
        p.surface_high
    } else {
        p.card
    };
    let border = if enabled && resp.hovered() {
        p.ink_subtle
    } else {
        p.border
    };
    ui.painter().rect_filled(draw_rect, 6.0, fill);
    ui.painter()
        .rect_stroke(draw_rect, 6.0, Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().text(
        draw_rect.center(),
        Align2::CENTER_CENTER,
        label,
        fid,
        if enabled { p.ink } else { p.ink_subtle },
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn secondary_button(ui: &mut Ui, p: &Palette, label: &str, enabled: bool) -> Response {
    let fid = font_medium(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), fid.clone(), p.ink);
    let desired = Vec2::new(galley.size().x + 24.0, 32.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);
    let draw_rect = if enabled && resp.is_pointer_button_down_on() {
        rect.translate(Vec2::new(0.0, 0.5))
    } else {
        rect
    };
    let fill = if enabled && resp.hovered() {
        p.surface_high
    } else {
        p.card
    };
    let border = if enabled && resp.hovered() {
        p.ink_subtle
    } else {
        p.border
    };
    ui.painter().rect_filled(draw_rect, 6.0, fill);
    ui.painter()
        .rect_stroke(draw_rect, 6.0, Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().text(
        draw_rect.center(),
        Align2::CENTER_CENTER,
        label,
        fid,
        if enabled { p.ink } else { p.ink_subtle },
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn icon_button(
    ui: &mut Ui,
    p: &Palette,
    icon: &str,
    size: f32,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, p.surface_high);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(size * 0.52)),
        icon,
        if resp.hovered() { p.ink } else { p.ink_muted },
        1.5,
    );
    resp.on_hover_text(tooltip)
}

pub fn card_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .shadow(Shadow {
            offset: [0, 1],
            blur: 3,
            spread: 0,
            color: Color32::from_black_alpha(if p.is_light { 10 } else { 42 }),
        })
        .inner_margin(egui::Margin::symmetric(18, 14))
}

/// Custom dropdown select matching `Win/src/components/CustomSelect.tsx`:
/// crisp single border, vector Lucide `chevron-down`, and `check` mark next to selected item.
pub fn custom_select<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    current: &mut T,
    options: &[(T, &str)],
    min_width: f32,
) -> bool {
    let mut changed = false;
    let cur_label = options
        .iter()
        .find(|(v, _)| *v == *current)
        .map(|(_, l)| *l)
        .unwrap_or("");
    let fid = font_medium(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(cur_label.to_string(), fid.clone(), p.ink);
    let desired_w = (galley.size().x + 42.0).max(min_width);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(desired_w, 34.0), Sense::click());
    let pop_id = ui.make_persistent_id(id_salt);
    let is_open = egui::Popup::is_id_open(ui.ctx(), pop_id);
    let fill = if resp.hovered() || is_open {
        p.surface_high
    } else {
        p.card
    };
    let border = if is_open {
        p.accent
    } else if resp.hovered() {
        p.ink_subtle
    } else {
        p.border
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    ui.painter()
        .rect_stroke(rect, 7.0, Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().text(
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        cur_label,
        fid,
        p.ink,
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.right() - 14.0, rect.center().y + 0.5),
            Vec2::splat(14.0),
        ),
        "chevron-down",
        p.ink_muted,
        1.6,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // Note: `Popup::from_toggle_button_response(&resp)` already toggles on click —
    // calling `Popup::toggle_id` manually here caused a double-toggle no-op!
    egui::Popup::from_toggle_button_response(&resp)
        .id(pop_id)
        .show(|ui| {
            ui.set_width(desired_w.max(176.0));
            for &(val, label) in options {
                let selected = *current == val;
                let (row_r, row_resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                if selected {
                    ui.painter().rect_filled(row_r, 6.0, p.accent_soft);
                } else if row_resp.hovered() {
                    ui.painter().rect_filled(row_r, 6.0, p.surface_high);
                }
                ui.painter().text(
                    Pos2::new(row_r.left() + 10.0, row_r.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    if selected { font_medium(12.5) } else { FontId::proportional(12.5) },
                    if selected { p.accent_text } else { p.ink },
                );
                if selected {
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(
                            Pos2::new(row_r.right() - 14.0, row_r.center().y),
                            Vec2::splat(14.0),
                        ),
                        "check",
                        p.accent_text,
                        1.8,
                    );
                }
                if row_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if row_resp.clicked() {
                    if *current != val {
                        *current = val;
                        changed = true;
                    }
                    egui::Popup::close_id(ui.ctx(), pop_id);
                }
            }
        });
    changed
}

pub fn badge_pill(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(11.0).color(fg));
        });
}

pub fn segmented_toggle<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    let total_w: f32 = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap(label.to_string(), font_medium(13.0), p.ink)
                .size()
                .x
                + 28.0
        })
        .sum::<f32>()
        + (options.len().saturating_sub(1) as f32) * 2.0
        + 6.0;
    ui.allocate_ui(Vec2::new(total_w, 30.0), |ui| {
        egui::Frame::new()
            .fill(p.surface_low)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(3))
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for &(val, label) in options {
                        let active = *current == val;
                        let galley = ui.painter().layout_no_wrap(
                            label.to_string(),
                            font_medium(13.0),
                            if active { p.ink } else { p.ink_muted },
                        );
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(galley.size().x + 28.0, 24.0),
                            Sense::click(),
                        );
                        if active {
                            ui.painter().rect_filled(rect, 6.0, p.surface_high);
                            ui.painter().rect_stroke(
                                rect,
                                6.0,
                                Stroke::new(1.0, p.border),
                                StrokeKind::Inside,
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 6.0, p.card);
                        }
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            font_medium(13.0),
                            if active { p.ink } else { p.ink_muted },
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() && !active {
                            *current = val;
                            changed = true;
                        }
                    }
                });
            });
    });
    changed
}
