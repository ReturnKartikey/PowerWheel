use egui::{Color32, ColorImage, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Vec2};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Returns exact Lucide 1.89 SVG inner primitives (viewBox 0 0 24 24) for `name`.
/// Shared by both `wheel_overlay` / `island_overlay` (resvg) and UI iconography.
pub fn svg_icon_elements(name: &str) -> &'static str {
    if let Some(svg) = crate::ui::lucide_data::lucide_svg_inner(name) {
        return svg;
    }
    match name {
        "waveform" | "audio" => {
            crate::ui::lucide_data::lucide_svg_inner("waveform").unwrap_or(r#"<circle cx="12" cy="12" r="9"/>"#)
        }
        _ => r#"<circle cx="12" cy="12" r="9"/>"#,
    }
}

fn lucide_texture_cache() -> &'static Mutex<HashMap<(String, u32), TextureHandle>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, u32), TextureHandle>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn get_or_rasterize_lucide(
    ctx: &egui::Context,
    name: &str,
    px: u32,
    stroke_width_24: f32,
) -> Option<TextureHandle> {
    let key = (format!("{name}:{:.1}", stroke_width_24), px);
    if let Ok(guard) = lucide_texture_cache().lock()
        && let Some(tex) = guard.get(&key) {
            return Some(tex.clone());
        }
    let inner = crate::ui::lucide_data::lucide_svg_inner(name)?;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="{px}" height="{px}" fill="none" stroke="#FFFFFF" stroke-width="{stroke_width_24:.2}" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"##
    );
    let mut rgba = crate::platform::wheel_overlay::render_svg_premul_rgba(&svg, px, px)?;
    crate::platform::wheel_overlay::rgba_premul_to_straight(&mut rgba);
    let img = ColorImage::from_rgba_unmultiplied([px as usize, px as usize], &rgba);
    let tex = ctx.load_texture(format!("lucide_{name}_{px}"), img, TextureOptions::LINEAR);
    if let Ok(mut guard) = lucide_texture_cache().lock() {
        guard.insert(key, tex.clone());
    }
    Some(tex)
}

/// Renders exact **Lucide 1.89** SVG icons rasterized crisply via `resvg` and cached on the GPU
/// with zero-cost fragment shader tinting. Keeps razor-sharp 1px geometric Windows 11 caption glyphs
/// for `minus`, `square`, `restore`, and `close`.
pub fn paint_icon(painter: &Painter, rect: Rect, name: &str, color: Color32, stroke_width: f32) {
    let s = Stroke::new(stroke_width, color);
    let c = rect.center();
    let w = rect.width().min(rect.height());
    let u = w / 24.0;
    let p = |x: f32, y: f32| Pos2::new(c.x + (x - 12.0) * u, c.y + (y - 12.0) * u);
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));

    // Exact Windows 11 caption button glyphs matching Win/src/components/WindowTitlebar.tsx
    // Rasterized verbatim via resvg for crisp anti-aliased subpixel corners & balanced geometry.
    let caption_svg: Option<&'static str> = match name {
        "minus" => Some(r#"<path d="M1 5h8" stroke-width="1.15" stroke-linecap="round"/>"#),
        "square" => Some(
            r#"<rect x="1.5" y="1.5" width="7" height="7" rx="0.8" fill="none" stroke-width="1.15"/>"#,
        ),
        "restore" => Some(
            r#"<rect x="1.5" y="3" width="5.5" height="5.5" rx="0.6" fill="none" stroke-width="1.1"/><path d="M3 3V1.8c0-.2.2-.3.4-.3h4.8c.2 0 .3.1.3.3v4.8c0 .2-.1.4-.3.4H7" fill="none" stroke-width="1.1"/>"#,
        ),
        "close" | "x" if w <= 13.5 => Some(
            r#"<path d="M1.5 1.5l7 7M8.5 1.5l-7 7" stroke-width="1.15" stroke-linecap="round"/>"#,
        ),
        _ => None,
    };
    if let Some(inner) = caption_svg {
        let ppp = painter.ctx().pixels_per_point().max(1.0);
        let px = (w * ppp).round().clamp(16.0, 48.0) as u32;
        let key = (format!("cap_{name}"), px);
        let tex_opt = lucide_texture_cache()
            .lock()
            .ok()
            .and_then(|g| g.get(&key).cloned())
            .or_else(|| {
                let svg = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="{px}" height="{px}" fill="none" stroke="#FFFFFF">{inner}</svg>"##
                );
                let mut rgba = crate::platform::wheel_overlay::render_svg_premul_rgba(&svg, px, px)?;
                crate::platform::wheel_overlay::rgba_premul_to_straight(&mut rgba);
                let img = ColorImage::from_rgba_unmultiplied([px as usize, px as usize], &rgba);
                let tex = painter
                    .ctx()
                    .load_texture(format!("cap_{name}_{px}"), img, TextureOptions::LINEAR);
                if let Ok(mut g) = lucide_texture_cache().lock() {
                    g.insert(key, tex.clone());
                }
                Some(tex)
            });
        if let Some(tex) = tex_opt {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(tex.id(), rect, uv, color);
            return;
        }
    }

    // Real Lucide 1.89 SVG rasterized via resvg at crisp physical DPI resolution
    let ppp = painter.ctx().pixels_per_point().max(1.0);
    let desired_px = (w * ppp).round().max(16.0) as u32;
    let bucket_px = if desired_px <= 24 {
        24
    } else if desired_px <= 32 {
        32
    } else if desired_px <= 48 {
        48
    } else {
        64
    };
    let lucide_sw = (stroke_width * 1.25).clamp(1.6, 2.2);
    if let Some(tex) = get_or_rasterize_lucide(painter.ctx(), name, bucket_px, lucide_sw) {
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(tex.id(), rect, uv, color);
        return;
    }

    // Fallback primitive only if an unmapped icon name is requested
    match name {
        "settings" => {
            painter.circle_stroke(p(12.0, 12.0), 3.4 * u, s);
            painter.circle_stroke(p(12.0, 12.0), 7.2 * u, s);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p0 = p(12.0 + a.cos() * 7.2, 12.0 + a.sin() * 7.2);
                let p1 = p(12.0 + a.cos() * 9.8, 12.0 + a.sin() * 9.8);
                painter.line_segment([p0, p1], s);
            }
        }
        "paintbrush" | "appearance" => {
            painter.line_segment([p(14.5, 4.5), p(19.5, 9.5)], s);
            painter.line_segment([p(18.0, 3.0), p(21.0, 6.0)], s);
            painter.line_segment([p(19.5, 9.5), p(11.0, 18.0)], s);
            painter.line_segment([p(14.5, 4.5), p(6.0, 13.0)], s);
            painter.circle_stroke(p(6.5, 17.5), 3.2 * u, s);
        }
        "refresh" => {
            let pts: Vec<Pos2> = (0..18)
                .map(|i| {
                    let a = -0.6 + (i as f32) * 0.25;
                    p(12.0 + a.cos() * 8.0, 12.0 + a.sin() * 8.0)
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment([p(18.0, 4.0), p(19.0, 8.5)], s);
            painter.line_segment([p(14.5, 8.5), p(19.0, 8.5)], s);
        }
        "info" => {
            painter.circle_stroke(p(12.0, 12.0), 9.0 * u, s);
            painter.line_segment([p(12.0, 11.0), p(12.0, 16.5)], s);
            painter.circle_filled(p(12.0, 7.6), 1.15 * u, color);
        }
        "search" => {
            painter.circle_stroke(p(10.5, 10.5), 6.5 * u, s);
            painter.line_segment([p(15.2, 15.2), p(20.5, 20.5)], s);
        }
        "upload" => {
            painter.line_segment([p(12.0, 15.5), p(12.0, 4.0)], s);
            painter.line_segment([p(7.0, 9.0), p(12.0, 4.0)], s);
            painter.line_segment([p(17.0, 9.0), p(12.0, 4.0)], s);
            painter.line_segment([p(4.0, 17.5), p(4.0, 20.0)], s);
            painter.line_segment([p(4.0, 20.0), p(20.0, 20.0)], s);
            painter.line_segment([p(20.0, 20.0), p(20.0, 17.5)], s);
        }
        "folder" | "folder-open" => {
            painter.add(egui::Shape::closed_line(
                vec![
                    p(3.0, 6.0),
                    p(9.0, 6.0),
                    p(11.0, 8.5),
                    p(21.0, 8.5),
                    p(21.0, 19.0),
                    p(3.0, 19.0),
                ],
                s,
            ));
        }
        "plus" => {
            painter.line_segment([p(12.0, 5.0), p(12.0, 19.0)], s);
            painter.line_segment([p(5.0, 12.0), p(19.0, 12.0)], s);
        }
        "close" | "x" => {
            painter.line_segment([p(6.5, 6.5), p(17.5, 17.5)], s);
            painter.line_segment([p(17.5, 6.5), p(6.5, 17.5)], s);
        }
        "minus" => {
            painter.line_segment([p(5.5, 12.0), p(18.5, 12.0)], s);
        }
        "square" => {
            painter.rect_stroke(r(5.5, 5.5, 18.5, 18.5), 1.0 * u, s, egui::StrokeKind::Inside);
        }
        "restore" => {
            painter.rect_stroke(r(5.0, 8.5, 15.5, 19.0), 1.0 * u, s, egui::StrokeKind::Inside);
            painter.line_segment([p(8.5, 5.5), p(19.0, 5.5)], s);
            painter.line_segment([p(19.0, 5.5), p(19.0, 15.5)], s);
        }
        "chevron-down" => {
            painter.line_segment([p(6.0, 9.0), p(12.0, 15.0)], s);
            painter.line_segment([p(12.0, 15.0), p(18.0, 9.0)], s);
        }
        "check" => {
            painter.line_segment([p(5.0, 12.5), p(10.0, 17.5)], s);
            painter.line_segment([p(10.0, 17.5), p(19.5, 7.0)], s);
        }
        "check-circle" => {
            painter.circle_stroke(p(12.0, 12.0), 9.0 * u, s);
            painter.line_segment([p(8.0, 12.2), p(10.8, 15.0)], s);
            painter.line_segment([p(10.8, 15.0), p(16.2, 9.2)], s);
        }
        "alert" => {
            painter.add(egui::Shape::closed_line(
                vec![p(12.0, 3.5), p(21.0, 19.5), p(3.0, 19.5)],
                s,
            ));
            painter.line_segment([p(12.0, 9.5), p(12.0, 14.0)], s);
            painter.circle_filled(p(12.0, 16.8), 1.0 * u, color);
        }
        "sliders" => {
            painter.line_segment([p(4.0, 6.5), p(20.0, 6.5)], s);
            painter.line_segment([p(4.0, 12.0), p(20.0, 12.0)], s);
            painter.line_segment([p(4.0, 17.5), p(20.0, 17.5)], s);
            painter.circle_filled(p(9.0, 6.5), 2.0 * u, color);
            painter.circle_filled(p(15.5, 12.0), 2.0 * u, color);
            painter.circle_filled(p(10.5, 17.5), 2.0 * u, color);
        }
        "crop" => {
            painter.line_segment([p(6.5, 2.5), p(6.5, 17.5)], s);
            painter.line_segment([p(6.5, 17.5), p(21.5, 17.5)], s);
            painter.line_segment([p(2.5, 6.5), p(17.5, 6.5)], s);
            painter.line_segment([p(17.5, 6.5), p(17.5, 21.5)], s);
        }
        "maximize" => {
            painter.line_segment([p(14.0, 4.0), p(20.0, 4.0)], s);
            painter.line_segment([p(20.0, 4.0), p(20.0, 10.0)], s);
            painter.line_segment([p(20.0, 4.0), p(13.5, 10.5)], s);
            painter.line_segment([p(10.0, 20.0), p(4.0, 20.0)], s);
            painter.line_segment([p(4.0, 20.0), p(4.0, 14.0)], s);
            painter.line_segment([p(4.0, 20.0), p(10.5, 13.5)], s);
        }
        "compress" => {
            painter.line_segment([p(4.0, 14.0), p(10.0, 14.0)], s);
            painter.line_segment([p(10.0, 14.0), p(10.0, 20.0)], s);
            painter.line_segment([p(10.0, 14.0), p(3.5, 20.5)], s);
            painter.line_segment([p(20.0, 10.0), p(14.0, 10.0)], s);
            painter.line_segment([p(14.0, 10.0), p(14.0, 4.0)], s);
            painter.line_segment([p(14.0, 10.0), p(20.5, 3.5)], s);
        }
        "frame" => {
            painter.line_segment([p(3.0, 6.5), p(21.0, 6.5)], s);
            painter.line_segment([p(3.0, 17.5), p(21.0, 17.5)], s);
            painter.line_segment([p(6.5, 3.0), p(6.5, 21.0)], s);
            painter.line_segment([p(17.5, 3.0), p(17.5, 21.0)], s);
        }
        "eye-off" | "video-off" => {
            painter.rect_stroke(r(4.0, 7.0, 20.0, 17.0), 3.0 * u, s, egui::StrokeKind::Inside);
            painter.line_segment([p(3.0, 3.0), p(21.0, 21.0)], s);
        }
        "rotate-cw" => {
            let pts: Vec<Pos2> = (0..18)
                .map(|i| {
                    let a = -0.55 + (i as f32) * 0.28;
                    p(12.0 + a.cos() * 7.8, 12.0 + a.sin() * 7.8)
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment([p(19.0, 4.0), p(19.5, 9.0)], s);
            painter.line_segment([p(14.5, 8.8), p(19.5, 9.0)], s);
        }
        "tag" | "shield" => {
            painter.add(egui::Shape::closed_line(
                vec![
                    p(12.0, 3.0),
                    p(19.5, 6.0),
                    p(18.5, 14.0),
                    p(12.0, 21.0),
                    p(5.5, 14.0),
                    p(4.5, 6.0),
                ],
                s,
            ));
        }
        "scissors" => {
            painter.circle_stroke(p(6.5, 6.5), 2.8 * u, s);
            painter.circle_stroke(p(6.5, 17.5), 2.8 * u, s);
            painter.line_segment([p(8.5, 8.5), p(20.0, 19.0)], s);
            painter.line_segment([p(8.5, 15.5), p(20.0, 5.0)], s);
        }
        "split" => {
            painter.line_segment([p(12.0, 21.0), p(12.0, 13.0)], s);
            painter.line_segment([p(12.0, 13.0), p(5.0, 5.0)], s);
            painter.line_segment([p(12.0, 13.0), p(19.0, 5.0)], s);
            painter.line_segment([p(4.0, 9.5), p(5.0, 5.0)], s);
            painter.line_segment([p(5.0, 5.0), p(9.5, 5.0)], s);
            painter.line_segment([p(14.5, 5.0), p(19.0, 5.0)], s);
            painter.line_segment([p(19.0, 5.0), p(20.0, 9.5)], s);
        }
        "gauge" => {
            let pts: Vec<Pos2> = (0..13)
                .map(|i| {
                    let a = std::f32::consts::PI * (0.85 + (i as f32) * 1.3 / 12.0);
                    p(12.0 + a.cos() * 8.5, 13.5 + a.sin() * 8.5)
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment([p(12.0, 13.5), p(16.5, 8.5)], s);
        }
        "camera" | "film" => {
            painter.rect_stroke(r(3.0, 6.0, 21.0, 19.0), 2.5 * u, s, egui::StrokeKind::Inside);
            painter.circle_stroke(p(12.0, 12.5), 3.3 * u, s);
        }
        "waveform" | "audio" => {
            for (x, h) in [(5.0, 4.0), (9.0, 10.0), (13.0, 14.0), (17.0, 8.0), (20.5, 3.0)] {
                painter.line_segment([p(x, 12.0 - h * 0.5), p(x, 12.0 + h * 0.5)], s);
            }
        }
        "volume-x" => {
            painter.add(egui::Shape::closed_line(
                vec![p(3.5, 9.5), p(7.0, 9.5), p(11.0, 5.5), p(11.0, 18.5), p(7.0, 14.5), p(3.5, 14.5)],
                s,
            ));
            painter.line_segment([p(15.0, 9.0), p(20.5, 15.0)], s);
            painter.line_segment([p(20.5, 9.0), p(15.0, 15.0)], s);
        }
        "sparkles" => {
            let star = |cx: f32, cy: f32, rad: f32| {
                painter.line_segment([p(cx - rad, cy), p(cx + rad, cy)], s);
                painter.line_segment([p(cx, cy - rad), p(cx, cy + rad)], s);
            };
            star(12.0, 12.0, 7.0);
            star(18.5, 5.5, 2.5);
        }
        "headphones" => {
            let pts: Vec<Pos2> = (0..13)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 + (i as f32) / 12.0);
                    p(12.0 + a.cos() * 8.0, 13.0 + a.sin() * 8.0)
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
            painter.rect_stroke(r(3.5, 13.0, 7.0, 19.5), 1.5 * u, s, egui::StrokeKind::Inside);
            painter.rect_stroke(r(17.0, 13.0, 20.5, 19.5), 1.5 * u, s, egui::StrokeKind::Inside);
        }
        "layers" => {
            painter.add(egui::Shape::closed_line(
                vec![p(12.0, 3.0), p(21.0, 8.0), p(12.0, 13.0), p(3.0, 8.0)],
                s,
            ));
            painter.line_segment([p(3.0, 12.5), p(12.0, 17.5)], s);
            painter.line_segment([p(12.0, 17.5), p(21.0, 12.5)], s);
            painter.line_segment([p(3.0, 16.5), p(12.0, 21.5)], s);
            painter.line_segment([p(12.0, 21.5), p(21.0, 16.5)], s);
        }
        "pen-tool" => {
            painter.line_segment([p(4.0, 20.0), p(9.0, 19.0)], s);
            painter.line_segment([p(4.0, 20.0), p(5.0, 15.0)], s);
            painter.line_segment([p(5.0, 15.0), p(16.0, 4.0)], s);
            painter.line_segment([p(9.0, 19.0), p(20.0, 8.0)], s);
            painter.line_segment([p(16.0, 4.0), p(20.0, 8.0)], s);
        }
        "file-text" | "file-plus" | "files" => {
            painter.add(egui::Shape::closed_line(
                vec![p(6.0, 3.0), p(14.5, 3.0), p(19.0, 7.5), p(19.0, 21.0), p(6.0, 21.0)],
                s,
            ));
            painter.line_segment([p(9.5, 13.0), p(15.5, 13.0)], s);
            painter.line_segment([p(9.5, 16.5), p(14.0, 16.5)], s);
        }
        "layout-grid" => {
            painter.rect_stroke(r(3.5, 3.5, 10.5, 10.5), 1.5 * u, s, egui::StrokeKind::Inside);
            painter.rect_stroke(r(13.5, 3.5, 20.5, 10.5), 1.5 * u, s, egui::StrokeKind::Inside);
            painter.rect_stroke(r(3.5, 13.5, 10.5, 20.5), 1.5 * u, s, egui::StrokeKind::Inside);
            painter.rect_stroke(r(13.5, 13.5, 20.5, 20.5), 1.5 * u, s, egui::StrokeKind::Inside);
        }
        "copy" => {
            painter.rect_stroke(r(9.0, 9.0, 20.0, 20.0), 2.0 * u, s, egui::StrokeKind::Inside);
            painter.line_segment([p(5.0, 15.0), p(4.0, 4.0)], s);
            painter.line_segment([p(4.0, 4.0), p(15.0, 5.0)], s);
        }
        "hash" => {
            painter.line_segment([p(4.0, 9.0), p(20.0, 9.0)], s);
            painter.line_segment([p(4.0, 15.0), p(20.0, 15.0)], s);
            painter.line_segment([p(10.0, 3.5), p(8.0, 20.5)], s);
            painter.line_segment([p(16.0, 3.5), p(14.0, 20.5)], s);
        }
        "trash" => {
            painter.line_segment([p(4.0, 7.0), p(20.0, 7.0)], s);
            painter.line_segment([p(9.0, 4.0), p(15.0, 4.0)], s);
            painter.rect_stroke(r(6.0, 7.0, 18.0, 20.5), 1.5 * u, s, egui::StrokeKind::Inside);
            painter.line_segment([p(10.0, 11.0), p(10.0, 17.0)], s);
            painter.line_segment([p(14.0, 11.0), p(14.0, 17.0)], s);
        }
        "external-link" => {
            painter.line_segment([p(14.0, 4.0), p(20.0, 4.0)], s);
            painter.line_segment([p(20.0, 4.0), p(20.0, 10.0)], s);
            painter.line_segment([p(10.0, 14.0), p(20.0, 4.0)], s);
            painter.line_segment([p(18.0, 13.0), p(18.0, 20.0)], s);
            painter.line_segment([p(18.0, 20.0), p(4.0, 20.0)], s);
            painter.line_segment([p(4.0, 20.0), p(4.0, 6.0)], s);
            painter.line_segment([p(4.0, 6.0), p(11.0, 6.0)], s);
        }
        "download" => {
            painter.line_segment([p(12.0, 4.0), p(12.0, 15.0)], s);
            painter.line_segment([p(7.5, 10.5), p(12.0, 15.0)], s);
            painter.line_segment([p(16.5, 10.5), p(12.0, 15.0)], s);
            painter.line_segment([p(4.0, 19.5), p(20.0, 19.5)], s);
        }
        "clock" => {
            painter.circle_stroke(p(12.0, 12.0), 8.8 * u, s);
            painter.line_segment([p(12.0, 7.0), p(12.0, 12.0)], s);
            painter.line_segment([p(12.0, 12.0), p(15.5, 14.5)], s);
        }
        "link" => {
            painter.rect_stroke(r(3.5, 9.0, 13.0, 15.0), 3.0 * u, s, egui::StrokeKind::Inside);
            painter.rect_stroke(r(11.0, 9.0, 20.5, 15.0), 3.0 * u, s, egui::StrokeKind::Inside);
        }
        "pin" => {
            painter.circle_stroke(p(12.0, 8.0), 4.0 * u, s);
            painter.line_segment([p(12.0, 12.0), p(12.0, 21.0)], s);
        }
        "arrow-up" => {
            painter.line_segment([p(12.0, 19.0), p(12.0, 5.0)], s);
            painter.line_segment([p(7.0, 10.0), p(12.0, 5.0)], s);
            painter.line_segment([p(17.0, 10.0), p(12.0, 5.0)], s);
        }
        "arrow-down" => {
            painter.line_segment([p(12.0, 5.0), p(12.0, 19.0)], s);
            painter.line_segment([p(7.0, 14.0), p(12.0, 19.0)], s);
            painter.line_segment([p(17.0, 14.0), p(12.0, 19.0)], s);
        }
        "power" => {
            painter.line_segment([p(12.0, 3.0), p(12.0, 11.5)], s);
            let pts: Vec<Pos2> = (0..18)
                .map(|i| {
                    let a = -1.05 + (i as f32) * 0.30;
                    p(12.0 + a.cos() * 7.6, 12.5 + a.sin() * 7.6)
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
        }
        "panel" => {
            painter.rect_stroke(r(3.5, 4.0, 20.5, 20.0), 2.5 * u, s, egui::StrokeKind::Inside);
            painter.line_segment([p(3.5, 9.5), p(20.5, 9.5)], s);
        }
        "cpu" => {
            painter.rect_stroke(r(6.0, 6.0, 18.0, 18.0), 2.0 * u, s, egui::StrokeKind::Inside);
            painter.rect_stroke(r(9.5, 9.5, 14.5, 14.5), 1.0 * u, s, egui::StrokeKind::Inside);
            for t in [9.0, 12.0, 15.0] {
                painter.line_segment([p(t, 2.5), p(t, 6.0)], s);
                painter.line_segment([p(t, 18.0), p(t, 21.5)], s);
                painter.line_segment([p(2.5, t), p(6.0, t)], s);
                painter.line_segment([p(18.0, t), p(21.5, t)], s);
            }
        }
        "palette" => {
            painter.circle_stroke(p(12.0, 12.0), 9.0 * u, s);
            for (cx, cy) in [(8.5, 10.0), (12.0, 7.5), (15.5, 10.0), (14.5, 14.5)] {
                painter.circle_filled(p(cx, cy), 1.3 * u, color);
            }
        }
        "volume" => {
            painter.add(egui::Shape::closed_line(
                vec![p(3.5, 9.5), p(7.0, 9.5), p(11.0, 5.5), p(11.0, 18.5), p(7.0, 14.5), p(3.5, 14.5)],
                s,
            ));
            let arc1: Vec<Pos2> = (-4..=4).map(|i| { let a = i as f32 * 0.22; p(12.0 + a.cos() * 4.5, 12.0 + a.sin() * 4.5) }).collect();
            let arc2: Vec<Pos2> = (-4..=4).map(|i| { let a = i as f32 * 0.20; p(12.0 + a.cos() * 7.8, 12.0 + a.sin() * 7.8) }).collect();
            painter.add(egui::Shape::line(arc1, s));
            painter.add(egui::Shape::line(arc2, s));
        }
        "megaphone" => {
            painter.add(egui::Shape::closed_line(
                vec![p(3.5, 10.0), p(10.0, 10.0), p(18.5, 5.0), p(18.5, 17.5), p(10.0, 13.5), p(3.5, 13.5)],
                s,
            ));
            painter.line_segment([p(7.0, 13.5), p(8.5, 19.5)], s);
        }
        "mail" => {
            painter.rect_stroke(r(3.0, 5.5, 21.0, 18.5), 2.0 * u, s, egui::StrokeKind::Inside);
            painter.line_segment([p(3.5, 6.5), p(12.0, 13.0)], s);
            painter.line_segment([p(20.5, 6.5), p(12.0, 13.0)], s);
        }
        "droplet" => {
            painter.add(egui::Shape::closed_line(
                vec![p(12.0, 3.0), p(18.0, 12.0), p(18.0, 16.5), p(12.0, 20.5), p(6.0, 16.5), p(6.0, 12.0)],
                s,
            ));
        }
        _ => {
            painter.circle_stroke(c, w * 0.25, s);
        }
    }
    let _ = Vec2::ZERO;
}

/// Exact glowing gradient heart SVG from `Win/src/components/SettingsWindow.tsx`
/// (`MADE WITH ♥ BY KARTIKEY`).
pub fn paint_kartikey_heart(painter: &Painter, rect: Rect) {
    let ppp = painter.ctx().pixels_per_point().max(1.0);
    let pw = (rect.width() * ppp).round().max(24.0) as u32;
    let ph = (rect.height() * ppp).round().max(22.0) as u32;
    let key = ("kartikey_heart".to_string(), pw);
    let tex_opt = lucide_texture_cache()
        .lock()
        .ok()
        .and_then(|g| g.get(&key).cloned())
        .or_else(|| {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 22" width="{pw}" height="{ph}"><defs><linearGradient id="kh" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#ff6b9d"/><stop offset="100%" stop-color="#ec2c73"/></linearGradient></defs><path d="M12 20.6C12 20.6 2 14.1 2 7.2C2 3.9 4.6 1.4 7.7 1.4C9.6 1.4 11.2 2.4 12 3.8C12.8 2.4 14.4 1.4 16.3 1.4C19.4 1.4 22 3.9 22 7.2C22 14.1 12 20.6 12 20.6Z" fill="url(#kh)"/></svg>"##
            );
            let mut rgba = crate::platform::wheel_overlay::render_svg_premul_rgba(&svg, pw, ph)?;
            crate::platform::wheel_overlay::rgba_premul_to_straight(&mut rgba);
            let img = ColorImage::from_rgba_unmultiplied([pw as usize, ph as usize], &rgba);
            let tex = painter
                .ctx()
                .load_texture(format!("kh_{pw}"), img, TextureOptions::LINEAR);
            if let Ok(mut g) = lucide_texture_cache().lock() {
                g.insert(key, tex.clone());
            }
            Some(tex)
        });
    // Soft rose ambient glow matching drop-shadow-[0_2px_6px_rgba(244,63,94,0.35)]
    painter.circle_filled(
        rect.center() + Vec2::new(0.0, 1.5),
        rect.width() * 0.62,
        Color32::from_rgba_unmultiplied(244, 63, 94, 34),
    );
    painter.circle_filled(
        rect.center() + Vec2::new(0.0, 1.0),
        rect.width() * 0.42,
        Color32::from_rgba_unmultiplied(244, 63, 94, 36),
    );
    if let Some(tex) = tex_opt {
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

/// Exact replica of original PowerWheel `BrandLogo`: white rounded squircle,
/// crisp black 8-spoke wheel, and vibrant `#FF5E1A` top-right quadrant.
pub fn paint_brand_mark(painter: &Painter, rect: Rect, _accent: Color32) {
    let w = rect.width().min(rect.height());
    let bg_rect = Rect::from_center_size(rect.center(), Vec2::splat(w * 0.94));
    let cr = w * 0.22;
    painter.rect_filled(bg_rect, cr, Color32::WHITE);
    painter.rect_stroke(
        bg_rect,
        cr,
        Stroke::new((w * 0.025).max(0.6), Color32::from_rgb(214, 211, 203)),
        egui::StrokeKind::Inside,
    );
    paint_eight_spoke_wheel(painter, rect.center(), w * 0.30, w * 0.075, w * 0.032, w * 0.025);
}

/// Exact replica of original PowerWheel `BrandHeroTile` (172×96 white rounded-top card
/// with smooth bottom fade mask and centered crisp 8-spoke wheel).
pub fn paint_brand_hero_tile(painter: &Painter, rect: Rect, bg_color: Color32) {
    painter.rect_filled(rect, egui::CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, Color32::WHITE);
    let r_outer = rect.height() * 0.285;
    let r_inner = r_outer * 0.243;
    let wheel_center = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.45);
    paint_eight_spoke_wheel(painter, wheel_center, r_outer, r_inner, 2.5, 1.9);

    // Smooth hardware-interpolated vertical gradient fade matching BrandArtwork.tsx (60% -> 100%)
    let fade_top = rect.top() + rect.height() * 0.60;
    let transparent = Color32::from_rgba_unmultiplied(bg_color.r(), bg_color.g(), bg_color.b(), 0);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(Pos2::new(rect.left() - 0.5, fade_top), transparent);
    mesh.colored_vertex(Pos2::new(rect.right() + 0.5, fade_top), transparent);
    mesh.colored_vertex(Pos2::new(rect.right() + 0.5, rect.bottom() + 0.5), bg_color);
    mesh.colored_vertex(Pos2::new(rect.left() - 0.5, rect.bottom() + 0.5), bg_color);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_eight_spoke_wheel(
    painter: &Painter,
    c: Pos2,
    r_outer: f32,
    r_inner: f32,
    ring_stroke: f32,
    spoke_stroke: f32,
) {
    let ink = Color32::from_rgb(24, 23, 21);
    let orange = Color32::from_rgb(255, 94, 26); // #FF5E1A exact original

    // Filled top-right quadrant (from -90 deg to 0 deg)
    let mut quad_pts = Vec::with_capacity(20);
    let segs = 12;
    for i in 0..=segs {
        let a = -std::f32::consts::FRAC_PI_2 + (std::f32::consts::FRAC_PI_2) * (i as f32 / segs as f32);
        quad_pts.push(Pos2::new(c.x + a.cos() * r_outer, c.y + a.sin() * r_outer));
    }
    for i in (0..=segs).rev() {
        let a = -std::f32::consts::FRAC_PI_2 + (std::f32::consts::FRAC_PI_2) * (i as f32 / segs as f32);
        quad_pts.push(Pos2::new(c.x + a.cos() * r_inner, c.y + a.sin() * r_inner));
    }
    painter.add(egui::Shape::convex_polygon(quad_pts, orange, Stroke::NONE));

    // 8 crisp spokes
    for i in 0..8 {
        let a = (i as f32) * std::f32::consts::FRAC_PI_4;
        painter.line_segment(
            [
                Pos2::new(c.x + a.cos() * r_inner, c.y + a.sin() * r_inner),
                Pos2::new(c.x + a.cos() * r_outer, c.y + a.sin() * r_outer),
            ],
            Stroke::new(spoke_stroke, ink),
        );
    }

    // Outer & inner rings
    painter.circle_stroke(c, r_outer, Stroke::new(ring_stroke, ink));
    painter.circle_stroke(c, r_inner, Stroke::new(ring_stroke, ink));
}
