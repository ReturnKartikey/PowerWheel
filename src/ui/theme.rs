use crate::settings::{AppSettings, AppearanceMode};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, Style, Visuals};
use std::sync::Arc;

pub const FONT_MEDIUM: &str = "inter_medium";
pub const FONT_SEMIBOLD: &str = "inter_semibold";
/// Matches original PowerWheel's 244px sidebar & 16.5px root scale cleanly on 1080p displays.
pub const UI_ZOOM: f32 = 1.12;

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_MEDIUM.into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_SEMIBOLD.into()))
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_light: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub surface_low: Color32,
    pub surface_high: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub ink: Color32,
    pub ink_muted: Color32,
    pub ink_subtle: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub accent_hex: [u8; 7],
    pub success: Color32,
    pub success_bg: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub error: Color32,
    pub error_bg: Color32,
    pub stage_bg: Color32,
}

impl Palette {
    pub fn accent_hex_str(&self) -> &str {
        std::str::from_utf8(&self.accent_hex).unwrap_or("#f4844e")
    }

    pub fn from_settings(settings: &AppSettings) -> Self {
        let is_light = match settings.appearance_mode {
            AppearanceMode::Light => true,
            AppearanceMode::Dark => false,
            AppearanceMode::System => !crate::platform::win32_util::system_prefers_dark(),
        };
        let accent_rgb = if settings.sync_windows_accent {
            crate::settings::get_windows_accent_hex()
                .and_then(|h| parse_hex(&h))
                .unwrap_or([244, 132, 78])
        } else {
            [244, 132, 78]
        };
        Self::build(is_light, accent_rgb)
    }

    fn build(is_light: bool, [ar, ag, ab]: [u8; 3]) -> Self {
        let mix = |a: [u8; 3], b: [u8; 3], t: f32| -> Color32 {
            let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
            Color32::from_rgb(ch(a[0], b[0]), ch(a[1], b[1]), ch(a[2], b[2]))
        };
        let lum = |c: [u8; 3]| -> f32 {
            let f = |v: u8| {
                let s = v as f32 / 255.0;
                if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
        };

        let accent = Color32::from_rgb(ar, ag, ab);
        let accent_hover = mix([ar, ag, ab], [255, 255, 255], 0.14);
        let on_accent = if lum([ar, ag, ab]) > 0.36 {
            Color32::from_rgb(24, 23, 21)
        } else {
            Color32::WHITE
        };
        let mut hex_bytes = [0u8; 7];
        let hex_s = format!("#{ar:02x}{ag:02x}{ab:02x}");
        hex_bytes.copy_from_slice(hex_s.as_bytes());

        if is_light {
            Self {
                is_light: true,
                bg: Color32::from_rgb(244, 243, 240),
                sidebar: Color32::from_rgb(244, 243, 240),
                card: Color32::WHITE,
                surface_low: Color32::from_rgb(234, 232, 227),
                surface_high: Color32::from_rgb(224, 221, 214),
                border: Color32::from_rgb(214, 211, 203),
                border_subtle: Color32::from_rgb(230, 228, 221),
                ink: Color32::from_rgb(24, 23, 21),
                ink_muted: Color32::from_rgb(97, 94, 87),
                ink_subtle: Color32::from_rgb(139, 135, 126),
                accent,
                accent_hover,
                on_accent,
                accent_soft: mix([ar, ag, ab], [255, 255, 255], 0.88),
                accent_text: mix([ar, ag, ab], [24, 23, 21], 0.32),
                accent_hex: hex_bytes,
                success: Color32::from_rgb(18, 128, 59),
                success_bg: Color32::from_rgba_unmultiplied(16, 185, 129, 28),
                warning: Color32::from_rgb(180, 100, 10),
                warning_bg: Color32::from_rgba_unmultiplied(245, 158, 11, 30),
                error: Color32::from_rgb(215, 37, 37),
                error_bg: Color32::from_rgba_unmultiplied(239, 68, 68, 26),
                stage_bg: Color32::from_rgb(20, 20, 19),
            }
        } else {
            Self {
                is_light: false,
                bg: Color32::from_rgb(18, 18, 17),
                sidebar: Color32::from_rgb(18, 18, 17),
                card: Color32::from_rgb(26, 26, 24),
                surface_low: Color32::from_rgb(21, 21, 19),
                surface_high: Color32::from_rgb(36, 36, 33),
                border: Color32::from_rgb(44, 43, 39),
                border_subtle: Color32::from_rgb(33, 32, 29),
                ink: Color32::from_rgb(242, 240, 236),
                ink_muted: Color32::from_rgb(155, 151, 142),
                ink_subtle: Color32::from_rgb(110, 106, 98),
                accent,
                accent_hover,
                on_accent,
                accent_soft: mix([ar, ag, ab], [18, 18, 17], 0.84),
                accent_text: mix([ar, ag, ab], [255, 255, 255], 0.24),
                accent_hex: hex_bytes,
                success: Color32::from_rgb(34, 197, 94),
                success_bg: Color32::from_rgba_unmultiplied(16, 185, 129, 34),
                warning: Color32::from_rgb(251, 191, 36),
                warning_bg: Color32::from_rgba_unmultiplied(245, 158, 11, 32),
                error: Color32::from_rgb(239, 68, 68),
                error_bg: Color32::from_rgba_unmultiplied(239, 68, 68, 32),
                stage_bg: Color32::from_rgb(13, 13, 12),
            }
        }
    }
}

fn parse_hex(hex: &str) -> Option<[u8; 3]> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() < 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&clean[0..2], 16).ok()?,
        u8::from_str_radix(&clean[2..4], 16).ok()?,
        u8::from_str_radix(&clean[4..6], 16).ok()?,
    ])
}

/// Loads native Windows **Segoe UI** static font weights (`segoeui.ttf` Regular 400 and
/// `seguisb.ttf` SemiBold 600) so `powerwheel-rs` matches the exact glyphs WebView2 renders
/// on Windows 11 when `Inter` is not installed on the system.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let mut reg_key: Option<String> = None;
    let mut semi_key: Option<String> = None;

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_regular".to_owned(), Arc::new(FontData::from_owned(bytes)));
        reg_key = Some("segoe_regular".to_owned());
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf") {
        fonts
            .font_data
            .insert("segoe_semibold".to_owned(), Arc::new(FontData::from_owned(bytes)));
        semi_key = Some("segoe_semibold".to_owned());
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts
            .font_data
            .insert("segoe_bold".to_owned(), Arc::new(FontData::from_owned(bytes)));
    }

    // Fallback to bundled Inter only when Windows Segoe UI is unavailable (e.g. non-Windows)
    #[cfg(not(windows))]
    {
        if reg_key.is_none() {
            fonts.font_data.insert(
                "inter_regular".to_owned(),
                Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Inter-Regular.ttf"))),
            );
            reg_key = Some("inter_regular".to_owned());
        }
        if semi_key.is_none() {
            fonts.font_data.insert(
                "inter_semibold".to_owned(),
                Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"))),
            );
            semi_key = Some("inter_semibold".to_owned());
        }
    }

    let fallback_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let reg = reg_key.unwrap_or_else(|| {
        fallback_prop
            .first()
            .cloned()
            .unwrap_or_else(|| "Ubuntu-Light".to_owned())
    });
    let semi = semi_key.unwrap_or_else(|| reg.clone());

    let mut reg_list = vec![reg.clone()];
    reg_list.extend(fallback_prop.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, reg_list);

    // Medium maps cleanly to Segoe UI SemiBold (matches crisp WebView2 headings & labels)
    let mut med_list = vec![semi.clone(), reg.clone()];
    med_list.extend(fallback_prop.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name(FONT_MEDIUM.into()), med_list);

    let mut semi_list = vec![semi, reg];
    semi_list.extend(fallback_prop);
    fonts
        .families
        .insert(FontFamily::Name(FONT_SEMIBOLD.into()), semi_list);

    let mono_candidates = [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "win_mono".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply_palette(ctx: &egui::Context, p: &Palette) {
    if (ctx.zoom_factor() - UI_ZOOM).abs() > 0.001 {
        ctx.set_zoom_factor(UI_ZOOM);
    }
    let mut style: Style = (*ctx.global_style()).clone();
    let mut vis = if p.is_light { Visuals::light() } else { Visuals::dark() };

    vis.panel_fill = p.bg;
    vis.window_fill = p.card;
    vis.extreme_bg_color = p.stage_bg;
    vis.faint_bg_color = p.surface_low;
    vis.window_stroke = Stroke::new(1.0, p.border);
    vis.window_corner_radius = CornerRadius::same(10);
    vis.menu_corner_radius = CornerRadius::same(8);
    vis.popup_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if p.is_light { 28 } else { 110 }),
    };

    vis.selection.bg_fill = p.accent_soft;
    vis.selection.stroke = Stroke::new(1.0, p.accent);
    vis.hyperlink_color = p.accent_text;

    vis.widgets.noninteractive.bg_fill = p.card;
    vis.widgets.noninteractive.weak_bg_fill = p.card;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.ink);
    vis.widgets.noninteractive.corner_radius = CornerRadius::same(5);

    vis.widgets.inactive.bg_fill = p.surface_high;
    vis.widgets.inactive.weak_bg_fill = p.card;
    vis.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0, p.ink);
    vis.widgets.inactive.corner_radius = CornerRadius::same(5);

    vis.widgets.hovered.bg_fill = p.surface_high;
    vis.widgets.hovered.weak_bg_fill = p.surface_low;
    vis.widgets.hovered.bg_stroke = Stroke::new(1.0, p.ink_subtle);
    vis.widgets.hovered.fg_stroke = Stroke::new(1.0, p.ink);
    vis.widgets.hovered.corner_radius = CornerRadius::same(5);

    vis.widgets.active.bg_fill = p.accent_soft;
    vis.widgets.active.weak_bg_fill = p.accent_soft;
    vis.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    vis.widgets.active.fg_stroke = Stroke::new(1.0, p.ink);
    vis.widgets.active.corner_radius = CornerRadius::same(5);

    vis.widgets.open.bg_fill = p.surface_high;
    vis.widgets.open.bg_stroke = Stroke::new(1.0, p.accent);
    vis.widgets.open.fg_stroke = Stroke::new(1.0, p.ink);
    vis.widgets.open.corner_radius = CornerRadius::same(5);

    style.visuals = vis;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(14);
    style.spacing.slider_width = 160.0;
    style.animation_time = 0.16;

    // Sleek 6px floating translucent scrollbar matching Win/src/index.css
    let mut scroll = egui::style::ScrollStyle::floating();
    scroll.bar_width = 6.0;
    scroll.handle_min_length = 34.0;
    scroll.bar_inner_margin = 2.0;
    scroll.bar_outer_margin = 3.0;
    scroll.floating_width = 6.0;
    scroll.floating_allocated_width = 0.0;
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.0;
    scroll.interact_background_opacity = 0.0;
    scroll.dormant_handle_opacity = 0.28;
    scroll.active_handle_opacity = 0.55;
    scroll.interact_handle_opacity = 0.78;
    style.spacing.scroll = scroll;

    // Crisp typography scale (no font weights below 400).
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
    style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.0));

    ctx.set_global_style(style);
}

/// Boosts mouse-wheel scroll deltas so scrolling feels crisp & effortless like Chromium.
pub fn boost_scroll_wheel(ctx: &egui::Context) {
    ctx.input_mut(|i| {
        for ev in &mut i.events {
            if let egui::Event::MouseWheel { unit, delta, .. } = ev {
                match unit {
                    egui::MouseWheelUnit::Line => *delta *= 2.4,
                    egui::MouseWheelUnit::Point => *delta *= 1.6,
                    egui::MouseWheelUnit::Page => {}
                }
            }
        }
    });
}
