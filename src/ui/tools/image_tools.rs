use crate::app::AppCore;
use crate::engines::{self, image_engine};
use crate::models::{FileFormat, PhotoAdjustments, RectNorm, RedactionBox, RedactionStyle};
use crate::operations::image_ops::{self, CollageLayout, CollageOptions, FrameOptions, ResizeMode};
use crate::paths::{file_name, StagedOutput};
use crate::settings::AppSettings;
use crate::ui::theme::Palette;
use crate::ui::tools::{image_tool_output_format, make_tool_dest};
use crate::ui::widgets::{
    badge_pill, card_frame, draw_checkerboard, dynamic_image_to_texture, icon_button,
    secondary_button, segmented_toggle, toggle_switch,
};
use egui::{Align, Color32, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2};
use image::DynamicImage;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

fn spawn_load_image(
    path: String,
    max_edge: u32,
    core: &Arc<AppCore>,
    slot: Arc<Mutex<Option<DynamicImage>>>,
    dims: Arc<Mutex<(u32, u32)>>,
) {
    let ff = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
    let core_c = core.clone();
    core.rt.spawn_blocking(move || {
        if let Ok(full) = image_engine::load_image(Path::new(&path), None, &ff) {
            *crate::lock_or_recover(&dims) = (full.width(), full.height());
            let prev = if max_edge > 0 && full.width().max(full.height()) > max_edge {
                full.resize(max_edge, max_edge, image::imageops::FilterType::Triangle)
            } else {
                full
            };
            *crate::lock_or_recover(&slot) = Some(prev);
            core_c.request_repaint();
        }
    });
}

fn draw_image_stage(ui: &mut Ui, tex: Option<&TextureHandle>, p: &Palette, rect: Rect) -> Option<Rect> {
    ui.painter().rect_filled(rect, 8.0, p.stage_bg);
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(1.0, p.border), StrokeKind::Inside);
    let tex = tex?;
    let ts = tex.resolution_vec2();
    let s = ((rect.width() - 24.0) / ts.x.max(1.0)).min((rect.height() - 24.0) / ts.y.max(1.0));
    let ir = Rect::from_center_size(rect.center(), ts * s);
    draw_checkerboard(ui.painter(), ir);
    ui.painter().image(
        tex.id(),
        ir,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    Some(ir)
}

// -------- Edit Photo (17 adjustments + presets) --------

pub struct EditPhotoState {
    pub adj: PhotoAdjustments,
    pub base_img: Arc<Mutex<Option<DynamicImage>>>,
    pub base_cached: Option<DynamicImage>,
    pub tex: Option<TextureHandle>,
    pub dims: Arc<Mutex<(u32, u32)>>,
    pub dirty: bool,
    pub show_original: bool,
}

impl EditPhotoState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let base_img = Arc::new(Mutex::new(None));
        let dims = Arc::new(Mutex::new((0, 0)));
        if let Some(first) = files.first().cloned() {
            spawn_load_image(first, 820, core, base_img.clone(), dims.clone());
        }
        Self {
            adj: PhotoAdjustments::default(),
            base_img,
            base_cached: None,
            tex: None,
            dims,
            dirty: true,
            show_original: false,
        }
    }
}

pub fn ui_edit_photo(
    ui: &mut Ui,
    ctx: &egui::Context,
    _core: &Arc<AppCore>,
    _files: &[String],
    st: &mut EditPhotoState,
    p: &Palette,
) {
    if let Some(img) = crate::lock_or_recover(&st.base_img).take() {
        st.base_cached = Some(img);
        st.dirty = true;
    }
    if st.dirty
        && let Some(ref base) = st.base_cached {
            let rendered = if st.show_original {
                base.clone()
            } else {
                image_ops::adjust_image(base, &st.adj)
            };
            st.tex = Some(dynamic_image_to_texture(ctx, "edit_photo_prev", &rendered));
            st.dirty = false;
        }

    ui.horizontal(|ui| {
        let avail = ui.available_size();
        let side_w = 300.0;
        let stage_w = (avail.x - side_w - 14.0).max(260.0);
        let (stage_rect, _) = ui.allocate_exact_size(Vec2::new(stage_w, avail.y), Sense::hover());
        draw_image_stage(ui, st.tex.as_ref(), p, stage_rect);

        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.set_width(side_w);
            ui.horizontal_wrapped(|ui| {
                for (name, preset) in [
                    ("Reset", PhotoAdjustments::default()),
                    ("Vivid", PhotoAdjustments { contrast: 1.15, saturation: 1.32, vibrance: 0.25, clarity: 0.22, ..Default::default() }),
                    ("Warm", PhotoAdjustments { temperature: 5100.0, saturation: 1.1, exposure: 0.08, ..Default::default() }),
                    ("Cool", PhotoAdjustments { temperature: 8200.0, tint: -8.0, contrast: 1.06, ..Default::default() }),
                    ("B&W", PhotoAdjustments { monochrome: true, contrast: 1.22, clarity: 0.25, ..Default::default() }),
                    ("Vintage", PhotoAdjustments { sepia: 0.42, contrast: 0.94, grain: 0.22, vignette: 0.35, ..Default::default() }),
                ] {
                    if secondary_button(ui, p, name, true).clicked() {
                        st.adj = preset;
                        st.dirty = true;
                    }
                }
            });
            ui.add_space(6.0);
            if toggle_switch(ui, p, &mut st.show_original).changed() {
                st.dirty = true;
            }
            ui.label(egui::RichText::new("Compare original").size(11.5).color(p.ink_muted));
            ui.add_space(6.0);

            egui::ScrollArea::vertical()
                .id_salt("photo_adj_scroll")
                .max_height((avail.y - 90.0).max(160.0))
                .show(ui, |ui| {
                    let mut changed = false;
                    let mut sl = |label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(label).size(12.0).color(p.ink_muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add(egui::Slider::new(v, range)).changed() {
                                    changed = true;
                                }
                            });
                        });
                    };
                    sl("Exposure", &mut st.adj.exposure, -2.0..=2.0);
                    sl("Brightness", &mut st.adj.brightness, -0.5..=0.5);
                    sl("Contrast", &mut st.adj.contrast, 0.3..=2.0);
                    sl("Highlights", &mut st.adj.highlights, 0.3..=1.8);
                    sl("Shadows", &mut st.adj.shadows, -0.5..=1.0);
                    sl("Saturation", &mut st.adj.saturation, 0.0..=2.5);
                    sl("Vibrance", &mut st.adj.vibrance, -1.0..=1.5);
                    sl("Temperature", &mut st.adj.temperature, 3000.0..=10000.0);
                    sl("Tint", &mut st.adj.tint, -50.0..=50.0);
                    sl("Sharpness", &mut st.adj.sharpness, 0.0..=1.5);
                    sl("Clarity", &mut st.adj.clarity, 0.0..=1.5);
                    sl("Dehaze", &mut st.adj.dehaze, 0.0..=1.2);
                    sl("Denoise", &mut st.adj.noise_reduction, 0.0..=1.0);
                    sl("Grain", &mut st.adj.grain, 0.0..=1.0);
                    sl("Vignette", &mut st.adj.vignette, 0.0..=1.0);
                    sl("Sepia", &mut st.adj.sepia, 0.0..=1.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Monochrome").size(12.0).color(p.ink_muted));
                        if toggle_switch(ui, p, &mut st.adj.monochrome).changed() {
                            changed = true;
                        }
                    });
                    if changed {
                        st.dirty = true;
                    }
                });
        });
    });
}

pub fn run_edit_photo(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &EditPhotoState,
) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let out_fmt = image_tool_output_format(&src);
    let dest = make_tool_dest(cfg, &src, "edited", out_fmt.file_extension());
    let detail = file_name(&src);
    let adj = st.adj.clone();
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Editing photo",
        &detail,
        "sliders",
        Box::new(move |_, prog| {
            let orig = image_engine::load_image(&src, None, &cfg_c.ffmpeg_path)?;
            prog(0.4);
            let edited = image_ops::adjust_image(&orig, &adj);
            prog(0.75);
            let staged = StagedOutput::new(&dest)?;
            image_engine::write_image(&edited, &staged.stage_path, out_fmt, cfg_c.jpeg_quality, &cfg_c.ffmpeg_path)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Add a Background / Frame --------

pub struct FrameState {
    pub options: FrameOptions,
    pub base_img: Arc<Mutex<Option<DynamicImage>>>,
    pub base_cached: Option<DynamicImage>,
    pub tex: Option<TextureHandle>,
    pub dims: Arc<Mutex<(u32, u32)>>,
    pub dirty: bool,
}

impl FrameState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let base_img = Arc::new(Mutex::new(None));
        let dims = Arc::new(Mutex::new((0, 0)));
        if let Some(first) = files.first().cloned() {
            spawn_load_image(first, 560, core, base_img.clone(), dims.clone());
        }
        Self {
            options: FrameOptions {
                background_kind: "gradient".into(),
                color: "#1a1a18".into(),
                gradient_a: "#f4844e".into(),
                gradient_b: "#7c3aed".into(),
                gradient_angle: 135.0,
                background_image_path: None,
                background_blur: 24.0,
                aspect_ratio: None,
                padding: 0.12,
                corner_radius: 18.0,
                shadow: 24.0,
            },
            base_img,
            base_cached: None,
            tex: None,
            dims,
            dirty: true,
        }
    }
}

pub fn ui_frame_image(
    ui: &mut Ui,
    ctx: &egui::Context,
    core: &Arc<AppCore>,
    _files: &[String],
    st: &mut FrameState,
    p: &Palette,
) {
    if let Some(img) = crate::lock_or_recover(&st.base_img).take() {
        st.base_cached = Some(img);
        st.dirty = true;
    }
    if st.dirty
        && let Some(ref base) = st.base_cached {
            let ff = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
            if let Ok(framed) = image_ops::frame_image(base, &st.options, &ff) {
                st.tex = Some(dynamic_image_to_texture(ctx, "frame_prev", &framed));
            }
            st.dirty = false;
        }
    ui.horizontal(|ui| {
        let avail = ui.available_size();
        let side_w = 290.0;
        let (stage_rect, _) =
            ui.allocate_exact_size(Vec2::new((avail.x - side_w - 14.0).max(240.0), avail.y), Sense::hover());
        draw_image_stage(ui, st.tex.as_ref(), p, stage_rect);

        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.set_width(side_w);
            let mut kind_idx = match st.options.background_kind.as_str() {
                "color" => 0,
                "image" => 2,
                _ => 1,
            };
            if segmented_toggle(ui, p, &mut kind_idx, &[(0, "Color"), (1, "Gradient"), (2, "Blur")]) {
                st.options.background_kind = match kind_idx {
                    0 => "color",
                    2 => "image",
                    _ => "gradient",
                }
                .into();
                st.dirty = true;
            }
            ui.add_space(8.0);
            if st.options.background_kind == "gradient" {
                ui.horizontal_wrapped(|ui| {
                    for (name, a, b) in [
                        ("Citrus", "#f4844e", "#ec4899"),
                        ("Sunset", "#f97316", "#7c3aed"),
                        ("Ocean", "#06b6d4", "#2563eb"),
                        ("Mint", "#10b981", "#0f766e"),
                        ("Noir", "#27272a", "#09090b"),
                    ] {
                        if secondary_button(ui, p, name, true).clicked() {
                            st.options.gradient_a = a.into();
                            st.options.gradient_b = b.into();
                            st.dirty = true;
                        }
                    }
                });
                ui.add_space(4.0);
                if ui.add(egui::Slider::new(&mut st.options.gradient_angle, 0.0..=360.0).text("Angle")).changed() {
                    st.dirty = true;
                }
            } else if st.options.background_kind == "color" {
                if ui.add(egui::TextEdit::singleline(&mut st.options.color)).changed() {
                    st.dirty = true;
                }
            } else if ui.add(egui::Slider::new(&mut st.options.background_blur, 0.0..=60.0).text("Blur")).changed() {
                st.dirty = true;
            }
            ui.add_space(8.0);
            if ui.add(egui::Slider::new(&mut st.options.padding, 0.0..=0.35).text("Padding")).changed() {
                st.dirty = true;
            }
            if ui.add(egui::Slider::new(&mut st.options.corner_radius, 0.0..=64.0).text("Radius")).changed() {
                st.dirty = true;
            }
            if ui.add(egui::Slider::new(&mut st.options.shadow, 0.0..=60.0).text("Shadow")).changed() {
                st.dirty = true;
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Aspect Ratio").size(12.0).color(p.ink_muted));
            ui.horizontal_wrapped(|ui| {
                for (lbl, ar) in [
                    ("Orig", None),
                    ("1:1", Some(1.0)),
                    ("4:3", Some(4.0 / 3.0)),
                    ("16:9", Some(16.0 / 9.0)),
                    ("9:16", Some(9.0 / 16.0)),
                ] {
                    if secondary_button(ui, p, lbl, true).clicked() {
                        st.options.aspect_ratio = ar;
                        st.dirty = true;
                    }
                }
            });
        });
    });
}

pub fn run_frame_image(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &FrameState,
) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let out_fmt = if st.options.background_kind == "color" {
        image_tool_output_format(&src)
    } else {
        FileFormat::Png
    };
    let dest = make_tool_dest(cfg, &src, "framed", out_fmt.file_extension());
    let detail = file_name(&src);
    let opts = st.options.clone();
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Adding background",
        &detail,
        "frame",
        Box::new(move |_, prog| {
            let orig = image_engine::load_image(&src, None, &cfg_c.ffmpeg_path)?;
            prog(0.4);
            let framed = image_ops::frame_image(&orig, &opts, &cfg_c.ffmpeg_path)?;
            prog(0.75);
            let staged = StagedOutput::new(&dest)?;
            image_engine::write_image(&framed, &staged.stage_path, out_fmt, cfg_c.jpeg_quality, &cfg_c.ffmpeg_path)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Crop Image (Interactive drag box!) --------

pub struct CropImageState {
    pub base_img: Arc<Mutex<Option<DynamicImage>>>,
    pub tex: Option<TextureHandle>,
    pub dims: Arc<Mutex<(u32, u32)>>,
    pub rect_norm: [f32; 4], // x, y, w, h
    pub drag_start: Option<(f32, f32)>,
}

impl CropImageState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let base_img = Arc::new(Mutex::new(None));
        let dims = Arc::new(Mutex::new((1000, 1000)));
        if let Some(first) = files.first().cloned() {
            spawn_load_image(first, 1024, core, base_img.clone(), dims.clone());
        }
        Self {
            base_img,
            tex: None,
            dims,
            rect_norm: [0.1, 0.1, 0.8, 0.8],
            drag_start: None,
        }
    }
}

pub fn ui_crop_image(
    ui: &mut Ui,
    ctx: &egui::Context,
    st: &mut CropImageState,
    p: &Palette,
) {
    if let Some(img) = crate::lock_or_recover(&st.base_img).take() {
        st.tex = Some(dynamic_image_to_texture(ctx, "crop_img_prev", &img));
    }
    let (iw, ih) = *crate::lock_or_recover(&st.dims);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Drag on image to select crop region").size(13.0).color(p.ink_muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let cw = (st.rect_norm[2] * iw as f32).round() as u32;
            let ch = (st.rect_norm[3] * ih as f32).round() as u32;
            badge_pill(ui, &format!("{cw} × {ch} px"), p.accent_soft, p.accent_text);
            for (lbl, ar) in [("16:9", 16.0f32 / 9.0), ("4:3", 4.0 / 3.0), ("1:1", 1.0)] {
                if secondary_button(ui, p, lbl, true).clicked() {
                    let img_ar = iw.max(1) as f32 / ih.max(1) as f32;
                    let (w, h) = if img_ar > ar { (ar / img_ar, 1.0) } else { (1.0, img_ar / ar) };
                    st.rect_norm = [(1.0 - w) * 0.5, (1.0 - h) * 0.5, w, h];
                }
            }
            if secondary_button(ui, p, "Reset", true).clicked() {
                st.rect_norm = [0.0, 0.0, 1.0, 1.0];
            }
        });
    });
    ui.add_space(8.0);
    let (stage_rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    if let Some(ir) = draw_image_stage(ui, st.tex.as_ref(), p, stage_rect) {
        interactive_rect_overlay(ui, ir, &mut st.rect_norm, &mut st.drag_start, p.accent, "crop_drag");
    }
}

pub fn interactive_rect_overlay(
    ui: &mut Ui,
    ir: Rect,
    norm: &mut [f32; 4],
    drag_start: &mut Option<(f32, f32)>,
    accent: Color32,
    salt: &str,
) {
    let resp = ui.interact(ir, ui.scope_id().with(salt), Sense::drag());
    let to_norm = |pos: Pos2| {
        (
            ((pos.x - ir.left()) / ir.width()).clamp(0.0, 1.0),
            ((pos.y - ir.top()) / ir.height()).clamp(0.0, 1.0),
        )
    };
    if resp.drag_started() {
        *drag_start = resp.interact_pointer_pos().map(to_norm);
    }
    if resp.dragged()
        && let (Some(a), Some(b)) = (*drag_start, resp.interact_pointer_pos().map(to_norm)) {
            let x = a.0.min(b.0);
            let y = a.1.min(b.1);
            let w = (b.0 - a.0).abs().max(0.02);
            let h = (b.1 - a.1).abs().max(0.02);
            *norm = [x, y, w.min(1.0 - x), h.min(1.0 - y)];
        }
    if resp.drag_stopped() {
        *drag_start = None;
    }

    let sel = Rect::from_min_size(
        Pos2::new(ir.left() + norm[0] * ir.width(), ir.top() + norm[1] * ir.height()),
        Vec2::new(norm[2] * ir.width(), norm[3] * ir.height()),
    );
    // Dim outside crop
    let dim = Color32::from_black_alpha(135);
    ui.painter().rect_filled(Rect::from_min_max(ir.min, Pos2::new(ir.max.x, sel.top())), 0.0, dim);
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(ir.min.x, sel.bottom()), ir.max), 0.0, dim);
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(ir.min.x, sel.top()), Pos2::new(sel.left(), sel.bottom())), 0.0, dim);
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(sel.right(), sel.top()), Pos2::new(ir.max.x, sel.bottom())), 0.0, dim);
    // Rule-of-thirds grid
    for f in [1.0 / 3.0, 2.0 / 3.0] {
        let gx = sel.left() + sel.width() * f;
        let gy = sel.top() + sel.height() * f;
        ui.painter().line_segment([Pos2::new(gx, sel.top()), Pos2::new(gx, sel.bottom())], Stroke::new(1.0, Color32::from_white_alpha(90)));
        ui.painter().line_segment([Pos2::new(sel.left(), gy), Pos2::new(sel.right(), gy)], Stroke::new(1.0, Color32::from_white_alpha(90)));
    }
    ui.painter().rect_stroke(sel, 0.0, Stroke::new(2.0, accent), StrokeKind::Inside);
    for corner in [sel.left_top(), sel.right_top(), sel.left_bottom(), sel.right_bottom()] {
        ui.painter().circle_filled(corner, 5.0, accent);
    }
}

pub fn run_crop_image(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &CropImageState,
) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let out_fmt = image_tool_output_format(&src);
    let dest = make_tool_dest(cfg, &src, "cropped", out_fmt.file_extension());
    let detail = file_name(&src);
    let rn = st.rect_norm;
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Cropping",
        &detail,
        "crop",
        Box::new(move |_, prog| {
            let orig = image_engine::load_image(&src, None, &cfg_c.ffmpeg_path)?;
            let x = (rn[0] * orig.width() as f32).round() as u32;
            let y = (rn[1] * orig.height() as f32).round() as u32;
            let w = (rn[2] * orig.width() as f32).round().max(1.0) as u32;
            let h = (rn[3] * orig.height() as f32).round().max(1.0) as u32;
            prog(0.5);
            let cropped = image_ops::crop_image(&orig, x, y, w, h)?;
            let staged = StagedOutput::new(&dest)?;
            image_engine::write_image(&cropped, &staged.stage_path, out_fmt, cfg_c.jpeg_quality, &cfg_c.ffmpeg_path)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Redact Photo --------

pub struct RedactImageState {
    pub base_img: Arc<Mutex<Option<DynamicImage>>>,
    pub base_cached: Option<DynamicImage>,
    pub tex: Option<TextureHandle>,
    pub dims: Arc<Mutex<(u32, u32)>>,
    pub boxes: Vec<RedactionBox>,
    pub style: RedactionStyle,
    pub drag_start: Option<(f32, f32)>,
    pub dirty: bool,
}

impl RedactImageState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let base_img = Arc::new(Mutex::new(None));
        let dims = Arc::new(Mutex::new((1000, 1000)));
        if let Some(first) = files.first().cloned() {
            spawn_load_image(first, 900, core, base_img.clone(), dims.clone());
        }
        Self {
            base_img,
            base_cached: None,
            tex: None,
            dims,
            boxes: vec![],
            style: RedactionStyle::Blur,
            drag_start: None,
            dirty: true,
        }
    }
}

pub fn ui_redact_image(
    ui: &mut Ui,
    ctx: &egui::Context,
    _core: &Arc<AppCore>,
    _files: &[String],
    st: &mut RedactImageState,
    p: &Palette,
) {
    if let Some(img) = crate::lock_or_recover(&st.base_img).take() {
        st.base_cached = Some(img);
        st.dirty = true;
    }
    if st.dirty
        && let Some(ref base) = st.base_cached {
            let preview = if st.boxes.is_empty() {
                base.clone()
            } else {
                image_ops::redact_image(base, &st.boxes)
            };
            st.tex = Some(dynamic_image_to_texture(ctx, "redact_img_prev", &preview));
            st.dirty = false;
        }
    ui.horizontal(|ui| {
        let mut style_i = match st.style {
            RedactionStyle::Solid => 0,
            RedactionStyle::Blur => 1,
            RedactionStyle::Pixelate => 2,
        };
        if segmented_toggle(ui, p, &mut style_i, &[(0, "Solid"), (1, "Blur"), (2, "Pixelate")]) {
            st.style = match style_i {
                0 => RedactionStyle::Solid,
                2 => RedactionStyle::Pixelate,
                _ => RedactionStyle::Blur,
            };
        }
        badge_pill(ui, &format!("{} region(s)", st.boxes.len()), p.surface_high, p.ink_muted);
        if secondary_button(ui, p, "Undo", !st.boxes.is_empty()).clicked() {
            st.boxes.pop();
            st.dirty = true;
        }
        if secondary_button(ui, p, "Clear", !st.boxes.is_empty()).clicked() {
            st.boxes.clear();
            st.dirty = true;
        }
    });
    ui.add_space(8.0);
    let (stage_rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    if let Some(ir) = draw_image_stage(ui, st.tex.as_ref(), p, stage_rect) {
        let resp = ui.interact(ir, ui.scope_id().with("redact_draw"), Sense::drag());
        let to_norm = |pos: Pos2| {
            (
                ((pos.x - ir.left()) / ir.width()).clamp(0.0, 1.0),
                ((pos.y - ir.top()) / ir.height()).clamp(0.0, 1.0),
            )
        };
        if resp.drag_started() {
            st.drag_start = resp.interact_pointer_pos().map(to_norm);
        }
        if let (Some(a), Some(cur)) = (st.drag_start, resp.interact_pointer_pos().map(to_norm)) {
            let r = Rect::from_min_max(
                Pos2::new(ir.left() + a.0.min(cur.0) * ir.width(), ir.top() + a.1.min(cur.1) * ir.height()),
                Pos2::new(ir.left() + a.0.max(cur.0) * ir.width(), ir.top() + a.1.max(cur.1) * ir.height()),
            );
            ui.painter().rect_stroke(r, 0.0, Stroke::new(2.0, p.accent), StrokeKind::Inside);
        }
        if resp.drag_stopped()
            && let (Some(a), Some(b)) = (st.drag_start.take(), resp.interact_pointer_pos().map(to_norm)) {
                let w = (b.0 - a.0).abs();
                let h = (b.1 - a.1).abs();
                if w > 0.015 && h > 0.015 {
                    st.boxes.push(RedactionBox {
                        id: Uuid::new_v4().to_string(),
                        rect: RectNorm {
                            x: a.0.min(b.0) as f64,
                            y: a.1.min(b.1) as f64,
                            width: w as f64,
                            height: h as f64,
                        },
                        style: st.style,
                        color: "#000000".into(),
                        start: 0.0,
                        end: None,
                        label: format!("Region {}", st.boxes.len() + 1),
                    });
                    st.dirty = true;
                }
            }
    }
}

pub fn run_redact_image(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &RedactImageState,
) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let out_fmt = image_tool_output_format(&src);
    let dest = make_tool_dest(cfg, &src, "redacted", out_fmt.file_extension());
    let detail = file_name(&src);
    let boxes = st.boxes.clone();
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Redacting",
        &detail,
        "eye-off",
        Box::new(move |_, prog| {
            let orig = image_engine::load_image(&src, None, &cfg_c.ffmpeg_path)?;
            prog(0.45);
            let out = image_ops::redact_image(&orig, &boxes);
            let staged = StagedOutput::new(&dest)?;
            image_engine::write_image(&out, &staged.stage_path, out_fmt, cfg_c.jpeg_quality, &cfg_c.ffmpeg_path)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Resize Images --------

pub struct ResizeState {
    pub mode: ResizeMode,
    pub long_edge: u32,
    pub percent: u32,
    pub width: u32,
    pub height: u32,
    pub lock_aspect: bool,
    pub count: usize,
}

impl ResizeState {
    pub fn new(files: &[String], _core: &Arc<AppCore>) -> Self {
        Self {
            mode: ResizeMode::LongEdge,
            long_edge: 1920,
            percent: 50,
            width: 1920,
            height: 1080,
            lock_aspect: true,
            count: files.len(),
        }
    }
}

pub fn ui_resize_image(ui: &mut Ui, st: &mut ResizeState, p: &Palette) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut idx = match st.mode {
            ResizeMode::LongEdge => 0,
            ResizeMode::Percent => 1,
            ResizeMode::Exact => 2,
        };
        if segmented_toggle(ui, p, &mut idx, &[(0, "Long edge"), (1, "Percent"), (2, "Exact W × H")]) {
            st.mode = match idx {
                1 => ResizeMode::Percent,
                2 => ResizeMode::Exact,
                _ => ResizeMode::LongEdge,
            };
        }
        ui.add_space(12.0);
        match st.mode {
            ResizeMode::LongEdge => {
                ui.add(egui::Slider::new(&mut st.long_edge, 64..=8192).suffix(" px").text("Longest side"));
                ui.horizontal_wrapped(|ui| {
                    for v in [640, 1080, 1280, 1920, 2560, 3840] {
                        if secondary_button(ui, p, &format!("{v}px"), true).clicked() {
                            st.long_edge = v;
                        }
                    }
                });
            }
            ResizeMode::Percent => {
                ui.add(egui::Slider::new(&mut st.percent, 5..=400).suffix("%").text("Scale"));
            }
            ResizeMode::Exact => {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut st.width).range(16..=16384).prefix("W: ").suffix(" px"));
                    ui.add(egui::DragValue::new(&mut st.height).range(16..=16384).prefix("H: ").suffix(" px"));
                    toggle_switch(ui, p, &mut st.lock_aspect);
                    ui.label(egui::RichText::new("Lock aspect").color(p.ink_muted));
                });
            }
        }
        ui.add_space(8.0);
        badge_pill(ui, &format!("Applies to {} image(s)", st.count), p.surface_high, p.ink_muted);
    });
}

pub fn run_resize_image(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &ResizeState,
) {
    let files = files.to_vec();
    let total = files.len();
    let detail = format!("{total} image{}", if total == 1 { "" } else { "s" });
    let (mode, edge, pct, w, h, lock) = (st.mode, st.long_edge, st.percent, st.width, st.height, st.lock_aspect);
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Resizing",
        &detail,
        "maximize",
        Box::new(move |cancel, prog| {
            let mut outputs = Vec::new();
            for (idx, raw) in files.iter().enumerate() {
                engines::check_cancel(cancel)?;
                let src = PathBuf::from(raw);
                let out_fmt = image_tool_output_format(&src);
                let dest = make_tool_dest(&cfg_c, &src, "resized", out_fmt.file_extension());
                let orig = image_engine::load_image(&src, None, &cfg_c.ffmpeg_path)?;
                let resized = image_ops::resize_image(&orig, mode, edge, pct, w, h, lock)?;
                let staged = StagedOutput::new(&dest)?;
                image_engine::write_image(&resized, &staged.stage_path, out_fmt, cfg_c.jpeg_quality, &cfg_c.ffmpeg_path)?;
                outputs.push(staged.publish()?);
                prog((idx + 1) as f64 / total.max(1) as f64);
            }
            Ok(outputs)
        }),
    );
}

// -------- Rotate & Flip --------

pub struct RotateImageState {
    pub quarter_turns: i32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub base_img: Arc<Mutex<Option<DynamicImage>>>,
    pub base_cached: Option<DynamicImage>,
    pub tex: Option<TextureHandle>,
    pub dirty: bool,
}

impl RotateImageState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let base_img = Arc::new(Mutex::new(None));
        let dims = Arc::new(Mutex::new((0, 0)));
        if let Some(first) = files.first().cloned() {
            spawn_load_image(first, 640, core, base_img.clone(), dims);
        }
        Self {
            quarter_turns: 1,
            flip_h: false,
            flip_v: false,
            base_img,
            base_cached: None,
            tex: None,
            dirty: true,
        }
    }
}

pub fn ui_rotate_image(
    ui: &mut Ui,
    ctx: &egui::Context,
    st: &mut RotateImageState,
    p: &Palette,
) {
    if let Some(img) = crate::lock_or_recover(&st.base_img).take() {
        st.base_cached = Some(img);
        st.dirty = true;
    }
    if st.dirty
        && let Some(ref base) = st.base_cached {
            let rotated = image_ops::rotate_and_flip(base, st.quarter_turns, st.flip_h, st.flip_v);
            st.tex = Some(dynamic_image_to_texture(ctx, "rot_img_prev", &rotated));
            st.dirty = false;
        }
    ui.horizontal(|ui| {
        if secondary_button(ui, p, "↺ 90° Left", true).clicked() {
            st.quarter_turns = (st.quarter_turns + 3) % 4;
            st.dirty = true;
        }
        if secondary_button(ui, p, "↻ 90° Right", true).clicked() {
            st.quarter_turns = (st.quarter_turns + 1) % 4;
            st.dirty = true;
        }
        if secondary_button(ui, p, "180°", true).clicked() {
            st.quarter_turns = (st.quarter_turns + 2) % 4;
            st.dirty = true;
        }
        if secondary_button(ui, p, if st.flip_h { "Flip H ✓" } else { "Flip H" }, true).clicked() {
            st.flip_h = !st.flip_h;
            st.dirty = true;
        }
        if secondary_button(ui, p, if st.flip_v { "Flip V ✓" } else { "Flip V" }, true).clicked() {
            st.flip_v = !st.flip_v;
            st.dirty = true;
        }
        badge_pill(ui, &format!("{}°", st.quarter_turns * 90), p.surface_high, p.ink_muted);
    });
    ui.add_space(8.0);
    let (stage_rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    draw_image_stage(ui, st.tex.as_ref(), p, stage_rect);
}

pub fn run_rotate_image(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &RotateImageState,
) {
    let files = files.to_vec();
    let total = files.len();
    let detail = format!("{total} image{}", if total == 1 { "" } else { "s" });
    let (q, fh, fv) = (st.quarter_turns, st.flip_h, st.flip_v);
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Rotating",
        &detail,
        "rotate-cw",
        Box::new(move |cancel, prog| {
            let mut outputs = Vec::new();
            for (idx, raw) in files.iter().enumerate() {
                engines::check_cancel(cancel)?;
                let src = PathBuf::from(raw);
                let out_fmt = image_tool_output_format(&src);
                let dest = make_tool_dest(&cfg_c, &src, "rotated", out_fmt.file_extension());
                let orig = image_engine::load_image(&src, None, &cfg_c.ffmpeg_path)?;
                let rotated = image_ops::rotate_and_flip(&orig, q, fh, fv);
                let staged = StagedOutput::new(&dest)?;
                image_engine::write_image(&rotated, &staged.stage_path, out_fmt, cfg_c.jpeg_quality, &cfg_c.ffmpeg_path)?;
                outputs.push(staged.publish()?);
                prog((idx + 1) as f64 / total.max(1) as f64);
            }
            Ok(outputs)
        }),
    );
}

// -------- Create PDF from Images --------

pub struct CreatePdfState {
    pub files: Vec<String>,
    pub page_mode: usize, // 0 = fit, 1 = letter, 2 = A4
}

impl CreatePdfState {
    pub fn new(files: &[String]) -> Self {
        Self {
            files: files.to_vec(),
            page_mode: 0,
        }
    }
}

pub fn ui_create_pdf(ui: &mut Ui, st: &mut CreatePdfState, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Page size:").color(p.ink_muted));
        segmented_toggle(ui, p, &mut st.page_mode, &[(0, "Fit image"), (1, "Letter"), (2, "A4")]);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if secondary_button(ui, p, "+ Add images", true).clicked()
                && let Some(picked) = rfd::FileDialog::new()
                    .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "tiff"])
                    .pick_files()
                {
                    for f in picked {
                        st.files.push(f.to_string_lossy().to_string());
                    }
                }
        });
    });
    ui.add_space(8.0);
    let mut swap = None;
    let mut rm = None;
    let len = st.files.len();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, path) in st.files.iter().enumerate() {
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    badge_pill(ui, &format!("#{}", i + 1), p.surface_high, p.ink_muted);
                    ui.label(egui::RichText::new(file_name(Path::new(path))).color(p.ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, p, "close", 24.0, "Remove").clicked() {
                            rm = Some(i);
                        }
                        if i + 1 < len && icon_button(ui, p, "arrow-down", 24.0, "Move down").clicked() {
                            swap = Some((i, i + 1));
                        }
                        if i > 0 && icon_button(ui, p, "arrow-up", 24.0, "Move up").clicked() {
                            swap = Some((i, i - 1));
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
    });
    if let Some((a, b)) = swap {
        st.files.swap(a, b);
    }
    if let Some(i) = rm {
        st.files.remove(i);
    }
}

pub fn run_create_pdf(core: &Arc<AppCore>, cfg: &AppSettings, st: &CreatePdfState) {
    if st.files.is_empty() {
        return;
    }
    let files = st.files.clone();
    let first = PathBuf::from(&files[0]);
    let suffix = if files.len() > 1 { "combined" } else { "" };
    let dest = make_tool_dest(cfg, &first, suffix, "pdf");
    let detail = format!("{} image{}", files.len(), if files.len() == 1 { "" } else { "s" });
    let page_size = match st.page_mode {
        1 => Some((612.0, 792.0)),
        2 => Some((595.28, 841.89)),
        _ => None,
    };
    let ff = cfg.ffmpeg_path.clone();
    core.runner.enqueue(
        "Creating PDF",
        &detail,
        "file-text",
        Box::new(move |cancel, prog| {
            let mut imgs = Vec::with_capacity(files.len());
            for (i, raw) in files.iter().enumerate() {
                engines::check_cancel(cancel)?;
                imgs.push(image_engine::load_image(Path::new(raw), None, &ff)?);
                prog((i + 1) as f64 / files.len() as f64 * 0.5);
            }
            let staged = StagedOutput::new(&dest)?;
            image_engine::write_images_pdf(&imgs, page_size, 36.0, &staged.stage_path, &|p| {
                prog(0.5 + p * 0.5);
            })?;
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Create Collage --------

pub struct CollageState {
    pub files: Vec<String>,
    pub options: CollageOptions,
    pub loaded: Arc<Mutex<Option<Vec<DynamicImage>>>>,
    pub cached: Vec<DynamicImage>,
    pub tex: Option<TextureHandle>,
    pub dirty: bool,
}

impl CollageState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let loaded = Arc::new(Mutex::new(None));
        let l_c = loaded.clone();
        let files_c = files.to_vec();
        let ff = crate::read_or_recover(&core.settings).ffmpeg_path.clone();
        let core_c = core.clone();
        core.rt.spawn_blocking(move || {
            let mut imgs = Vec::new();
            for f in files_c {
                if let Ok(i) = image_engine::load_image(Path::new(&f), Some(420), &ff) {
                    imgs.push(i);
                }
            }
            *crate::lock_or_recover(&l_c) = Some(imgs);
            core_c.request_repaint();
        });
        Self {
            files: files.to_vec(),
            options: CollageOptions {
                layout: CollageLayout::Grid,
                width: 1920,
                height: 1080,
                spacing: 24.0,
                corner_radius: 16.0,
                background: "#121211".into(),
            },
            loaded,
            cached: vec![],
            tex: None,
            dirty: true,
        }
    }
}

pub fn ui_collage(
    ui: &mut Ui,
    ctx: &egui::Context,
    _core: &Arc<AppCore>,
    st: &mut CollageState,
    p: &Palette,
) {
    if let Some(imgs) = crate::lock_or_recover(&st.loaded).take() {
        st.cached = imgs;
        st.dirty = true;
    }
    if st.dirty && !st.cached.is_empty() {
        let mut prev_opts = st.options.clone();
        let max_d = prev_opts.width.max(prev_opts.height).max(1) as f64;
        let sc = (640.0 / max_d).min(1.0);
        prev_opts.width = ((prev_opts.width as f64 * sc).round() as u32).max(64);
        prev_opts.height = ((prev_opts.height as f64 * sc).round() as u32).max(64);
        prev_opts.spacing *= sc;
        prev_opts.corner_radius *= sc;
        if let Ok(out) = image_ops::create_collage(&st.cached, &prev_opts) {
            st.tex = Some(dynamic_image_to_texture(ctx, "collage_prev", &out));
        }
        st.dirty = false;
    }

    ui.horizontal(|ui| {
        let avail = ui.available_size();
        let side_w = 270.0;
        let (sr, _) = ui.allocate_exact_size(Vec2::new((avail.x - side_w - 14.0).max(240.0), avail.y), Sense::hover());
        draw_image_stage(ui, st.tex.as_ref(), p, sr);
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.set_width(side_w);
            let mut l_idx = match st.options.layout {
                CollageLayout::Grid => 0,
                CollageLayout::Row => 1,
                CollageLayout::Column => 2,
                CollageLayout::Featured => 3,
            };
            if segmented_toggle(ui, p, &mut l_idx, &[(0, "Grid"), (1, "Row"), (2, "Col"), (3, "Hero")]) {
                st.options.layout = match l_idx {
                    1 => CollageLayout::Row,
                    2 => CollageLayout::Column,
                    3 => CollageLayout::Featured,
                    _ => CollageLayout::Grid,
                };
                st.dirty = true;
            }
            ui.add_space(8.0);
            if ui.add(egui::Slider::new(&mut st.options.spacing, 0.0..=80.0).text("Spacing")).changed() {
                st.dirty = true;
            }
            if ui.add(egui::Slider::new(&mut st.options.corner_radius, 0.0..=60.0).text("Radius")).changed() {
                st.dirty = true;
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Background hex:").size(12.0).color(p.ink_muted));
            if ui.add(egui::TextEdit::singleline(&mut st.options.background)).changed() {
                st.dirty = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut st.options.width).range(256..=6000).prefix("W: "));
                ui.add(egui::DragValue::new(&mut st.options.height).range(256..=6000).prefix("H: "));
            });
        });
    });
}

pub fn run_collage(core: &Arc<AppCore>, cfg: &AppSettings, st: &CollageState) {
    if st.files.is_empty() {
        return;
    }
    let files = st.files.clone();
    let first = PathBuf::from(&files[0]);
    let dest = make_tool_dest(cfg, &first, "collage", "jpg");
    let detail = format!("{} images", files.len());
    let opts = st.options.clone();
    let cfg_c = cfg.clone();
    core.runner.enqueue(
        "Creating collage",
        &detail,
        "layout-grid",
        Box::new(move |cancel, prog| {
            let mut imgs = Vec::with_capacity(files.len());
            for (i, raw) in files.iter().enumerate() {
                engines::check_cancel(cancel)?;
                imgs.push(image_engine::load_image(Path::new(raw), Some(4000), &cfg_c.ffmpeg_path)?);
                prog((i + 1) as f64 / files.len() as f64 * 0.5);
            }
            let collage = image_ops::create_collage(&imgs, &opts)?;
            prog(0.8);
            let staged = StagedOutput::new(&dest)?;
            image_engine::write_image(&collage, &staged.stage_path, FileFormat::Jpg, cfg_c.jpeg_quality, &cfg_c.ffmpeg_path)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}
