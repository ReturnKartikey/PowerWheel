use crate::app::AppCore;
use crate::models::FileFormat;
use crate::operations::pdf_ops::{self, PdfPageRef, PdfSplitMode};
use crate::paths::{file_name, stripped_base_name, unique_directory, StagedOutput};
use crate::pdf_annotate::{self, AnnotationKind, PdfAnnotation};
use crate::settings::AppSettings;
use crate::ui::theme::Palette;
use crate::ui::tools::make_tool_dest;
use crate::ui::widgets::{
    badge_pill, card_frame, dynamic_image_to_texture, icon_button, secondary_button,
    segmented_toggle,
};
use egui::{Align, Color32, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2};
use image::DynamicImage;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

// -------- Annotate / Edit PDF (100% Pure Rust: hayro + lopdf!) --------

pub struct AnnotatePdfState {
    pub page_count: usize,
    pub current_page: usize,
    pub page_img: Arc<Mutex<Option<(usize, DynamicImage)>>>,
    pub page_tex: Option<(usize, TextureHandle)>,
    pub loading_page: Arc<Mutex<Option<usize>>>,
    pub tool: AnnotationKind,
    pub color: [u8; 3],
    pub stroke_width: f32,
    pub text_input: String,
    pub font_size: f32,
    pub annotations: Vec<PdfAnnotation>,
    pub redo_stack: Vec<PdfAnnotation>,
    pub active_points: Vec<(f32, f32)>,
    pub drag_start: Option<(f32, f32)>,
}

impl AnnotatePdfState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let count = files
            .first()
            .and_then(|f| pdf_ops::pdf_page_count(Path::new(f)).ok())
            .unwrap_or(1)
            .max(1);
        let st = Self {
            page_count: count,
            current_page: 0,
            page_img: Arc::new(Mutex::new(None)),
            page_tex: None,
            loading_page: Arc::new(Mutex::new(None)),
            tool: AnnotationKind::Pen,
            color: [244, 132, 78],
            stroke_width: 3.0,
            text_input: "Approved".into(),
            font_size: 16.0,
            annotations: vec![],
            redo_stack: vec![],
            active_points: vec![],
            drag_start: None,
        };
        if let Some(first) = files.first() {
            st.request_page(first.clone(), 0, core);
        }
        st
    }

    fn request_page(&self, path: String, idx: usize, core: &Arc<AppCore>) {
        if *crate::lock_or_recover(&self.loading_page) == Some(idx) {
            return;
        }
        *crate::lock_or_recover(&self.loading_page) = Some(idx);
        let img_arc = self.page_img.clone();
        let ld_arc = self.loading_page.clone();
        let core_c = core.clone();
        core.rt.spawn_blocking(move || {
            if let Ok(rendered) = pdf_ops::render_pdf_page(Path::new(&path), idx, 140.0) {
                *crate::lock_or_recover(&img_arc) = Some((idx, rendered));
            }
            *crate::lock_or_recover(&ld_arc) = None;
            core_c.request_repaint();
        });
    }
}

pub fn ui_annotate_pdf(
    ui: &mut Ui,
    ctx: &egui::Context,
    core: &Arc<AppCore>,
    files: &[String],
    st: &mut AnnotatePdfState,
    p: &Palette,
) {
    // Upload rendered PDF page image into GPU texture when ready
    let pending_tex = crate::lock_or_recover(&st.page_img).take();
    if let Some((idx, img)) = pending_tex
        && idx == st.current_page {
            let tex = dynamic_image_to_texture(ctx, &format!("pdf_ann_{idx}"), &img);
            st.page_tex = Some((idx, tex));
        }

    // Toolbar
    ui.horizontal_wrapped(|ui| {
        for (kind, lbl) in [
            (AnnotationKind::Pen, "Pen"),
            (AnnotationKind::Highlight, "Highlight"),
            (AnnotationKind::Rect, "Rectangle"),
            (AnnotationKind::Redact, "Redact"),
            (AnnotationKind::Text, "Text"),
            (AnnotationKind::Note, "Note"),
        ] {
            if ui.selectable_label(st.tool == kind, lbl).clicked() {
                st.tool = kind;
            }
        }
        ui.separator();
        for rgb in [
            [244u8, 132, 78],
            [239, 68, 68],
            [34, 197, 94],
            [59, 130, 246],
            [250, 204, 21],
            [24, 23, 21],
        ] {
            let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            ui.painter().circle_filled(rect.center(), 8.0, c);
            if st.color == rgb {
                ui.painter().circle_stroke(rect.center(), 9.5, Stroke::new(1.5, p.ink));
            }
            if resp.clicked() {
                st.color = rgb;
            }
        }
        ui.separator();
        if secondary_button(ui, p, "Undo", !st.annotations.is_empty()).clicked()
            && let Some(last) = st.annotations.pop() {
                st.redo_stack.push(last);
            }
        if secondary_button(ui, p, "Redo", !st.redo_stack.is_empty()).clicked()
            && let Some(item) = st.redo_stack.pop() {
                st.annotations.push(item);
            }
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if matches!(st.tool, AnnotationKind::Text | AnnotationKind::Note) {
            ui.label(egui::RichText::new("Text:").size(12.0).color(p.ink_muted));
            ui.add(egui::TextEdit::singleline(&mut st.text_input).desired_width(180.0));
            ui.add(egui::Slider::new(&mut st.font_size, 8.0..=48.0).suffix(" pt"));
        } else {
            ui.label(egui::RichText::new("Width:").size(12.0).color(p.ink_muted));
            ui.add(egui::Slider::new(&mut st.stroke_width, 1.0..=24.0).suffix(" px"));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if secondary_button(ui, p, "Next ›", st.current_page + 1 < st.page_count).clicked() {
                st.current_page += 1;
                if let Some(first) = files.first() {
                    st.request_page(first.clone(), st.current_page, core);
                }
            }
            badge_pill(
                ui,
                &format!("Page {} / {}", st.current_page + 1, st.page_count),
                p.surface_high,
                p.ink_muted,
            );
            if secondary_button(ui, p, "‹ Prev", st.current_page > 0).clicked() {
                st.current_page -= 1;
                if let Some(first) = files.first() {
                    st.request_page(first.clone(), st.current_page, core);
                }
            }
        });
    });

    ui.add_space(8.0);

    // Interactive PDF Canvas
    let avail = ui.available_size();
    let (stage_rect, _) = ui.allocate_exact_size(avail, Sense::hover());
    ui.painter().rect_filled(stage_rect, 8.0, p.stage_bg);
    ui.painter()
        .rect_stroke(stage_rect, 8.0, Stroke::new(1.0, p.border), StrokeKind::Inside);

    let Some((tex_page, tex)) = &st.page_tex else {
        ui.painter().text(
            stage_rect.center(),
            egui::Align2::CENTER_CENTER,
            "Rendering PDF page in pure Rust (hayro)…",
            egui::FontId::proportional(13.5),
            p.ink_muted,
        );
        return;
    };
    let _ = tex_page;

    let ts = tex.resolution_vec2();
    let scale = ((stage_rect.width() - 28.0) / ts.x.max(1.0))
        .min((stage_rect.height() - 28.0) / ts.y.max(1.0));
    let draw_sz = ts * scale;
    let img_rect = Rect::from_center_size(stage_rect.center(), draw_sz);
    ui.painter().image(
        tex.id(),
        img_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    let canvas_resp = ui.interact(img_rect, ui.scope_id().with("pdf_ann_canvas"), Sense::click_and_drag());
    let to_norm = |pos: Pos2| -> (f32, f32) {
        (
            ((pos.x - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0),
            ((pos.y - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0),
        )
    };
    let from_norm = |nx: f32, ny: f32| -> Pos2 {
        Pos2::new(
            img_rect.left() + nx * img_rect.width(),
            img_rect.top() + ny * img_rect.height(),
        )
    };

    // Handle drawing / stamping
    match st.tool {
        AnnotationKind::Pen | AnnotationKind::Highlight => {
            if canvas_resp.dragged()
                && let Some(pos) = canvas_resp.interact_pointer_pos() {
                    let pt = to_norm(pos);
                    if st
                        .active_points
                        .last()
                        .map(|p| (p.0 - pt.0).hypot(p.1 - pt.1) > 0.004)
                        .unwrap_or(true)
                    {
                        st.active_points.push(pt);
                    }
                }
            if canvas_resp.drag_stopped() && st.active_points.len() >= 2 {
                let pts = std::mem::take(&mut st.active_points);
                st.redo_stack.clear();
                st.annotations.push(PdfAnnotation {
                    id: Uuid::new_v4().to_string(),
                    page_index: st.current_page,
                    kind: st.tool,
                    points: pts,
                    rect: (0.0, 0.0, 0.0, 0.0),
                    color: st.color,
                    stroke_width: if st.tool == AnnotationKind::Highlight {
                        st.stroke_width.max(12.0)
                    } else {
                        st.stroke_width
                    },
                    opacity: if st.tool == AnnotationKind::Highlight { 0.35 } else { 1.0 },
                    text: String::new(),
                    font_size: st.font_size,
                });
            }
        }
        AnnotationKind::Rect | AnnotationKind::Redact => {
            if canvas_resp.drag_started() {
                st.drag_start = canvas_resp.interact_pointer_pos().map(to_norm);
            }
            if canvas_resp.drag_stopped()
                && let (Some(a), Some(b)) = (st.drag_start.take(), canvas_resp.interact_pointer_pos().map(to_norm)) {
                    let rx = a.0.min(b.0);
                    let ry = a.1.min(b.1);
                    let rw = (b.0 - a.0).abs();
                    let rh = (b.1 - a.1).abs();
                    if rw > 0.01 && rh > 0.01 {
                        st.redo_stack.clear();
                        st.annotations.push(PdfAnnotation {
                            id: Uuid::new_v4().to_string(),
                            page_index: st.current_page,
                            kind: st.tool,
                            points: vec![],
                            rect: (rx, ry, rw, rh),
                            color: if st.tool == AnnotationKind::Redact { [0, 0, 0] } else { st.color },
                            stroke_width: st.stroke_width,
                            opacity: 1.0,
                            text: String::new(),
                            font_size: st.font_size,
                        });
                    }
                }
        }
        AnnotationKind::Text | AnnotationKind::Note => {
            if canvas_resp.clicked()
                && let Some(pos) = canvas_resp.interact_pointer_pos() {
                    let (nx, ny) = to_norm(pos);
                    st.redo_stack.clear();
                    st.annotations.push(PdfAnnotation {
                        id: Uuid::new_v4().to_string(),
                        page_index: st.current_page,
                        kind: st.tool,
                        points: vec![],
                        rect: (nx, ny, 0.22, 0.07),
                        color: st.color,
                        stroke_width: 1.0,
                        opacity: 1.0,
                        text: st.text_input.clone(),
                        font_size: st.font_size,
                    });
                }
        }
    }

    // Paint existing annotations on this page
    for ann in &st.annotations {
        if ann.page_index != st.current_page {
            continue;
        }
        let col = Color32::from_rgba_unmultiplied(
            ann.color[0],
            ann.color[1],
            ann.color[2],
            (ann.opacity * 255.0).round() as u8,
        );
        match ann.kind {
            AnnotationKind::Pen | AnnotationKind::Highlight => {
                let pts: Vec<Pos2> = ann.points.iter().map(|&(x, y)| from_norm(x, y)).collect();
                ui.painter().add(egui::Shape::line(pts, Stroke::new(ann.stroke_width * scale, col)));
            }
            AnnotationKind::Rect => {
                let r = Rect::from_min_max(
                    from_norm(ann.rect.0, ann.rect.1),
                    from_norm(ann.rect.0 + ann.rect.2, ann.rect.1 + ann.rect.3),
                );
                ui.painter().rect_stroke(r, 0.0, Stroke::new(ann.stroke_width * scale, col), StrokeKind::Middle);
            }
            AnnotationKind::Redact => {
                let r = Rect::from_min_max(
                    from_norm(ann.rect.0, ann.rect.1),
                    from_norm(ann.rect.0 + ann.rect.2, ann.rect.1 + ann.rect.3),
                );
                ui.painter().rect_filled(r, 0.0, col);
            }
            AnnotationKind::Text => {
                ui.painter().text(
                    from_norm(ann.rect.0, ann.rect.1),
                    egui::Align2::LEFT_TOP,
                    &ann.text,
                    egui::FontId::proportional((ann.font_size * scale).max(9.0)),
                    col,
                );
            }
            AnnotationKind::Note => {
                let r = Rect::from_min_max(
                    from_norm(ann.rect.0, ann.rect.1),
                    from_norm(ann.rect.0 + ann.rect.2, ann.rect.1 + ann.rect.3),
                );
                ui.painter().rect_filled(r, 4.0, Color32::from_rgb(255, 242, 166));
                ui.painter().rect_stroke(r, 4.0, Stroke::new(1.0, Color32::from_rgb(217, 173, 26)), StrokeKind::Inside);
                ui.painter().text(
                    r.left_top() + Vec2::new(6.0, 5.0),
                    egui::Align2::LEFT_TOP,
                    &ann.text,
                    egui::FontId::proportional(11.5),
                    Color32::from_rgb(24, 23, 21),
                );
            }
        }
    }

    // Active drag stroke preview
    if !st.active_points.is_empty() {
        let col = Color32::from_rgba_unmultiplied(
            st.color[0],
            st.color[1],
            st.color[2],
            if st.tool == AnnotationKind::Highlight { 95 } else { 255 },
        );
        let pts: Vec<Pos2> = st.active_points.iter().map(|&(x, y)| from_norm(x, y)).collect();
        ui.painter().add(egui::Shape::line(pts, Stroke::new(st.stroke_width * scale, col)));
    }
    if let (Some(a), Some(cur)) = (st.drag_start, canvas_resp.interact_pointer_pos().map(to_norm)) {
        let r = Rect::from_min_max(
            from_norm(a.0.min(cur.0), a.1.min(cur.1)),
            from_norm(a.0.max(cur.0), a.1.max(cur.1)),
        );
        if st.tool == AnnotationKind::Redact {
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(180));
        } else {
            ui.painter().rect_stroke(
                r,
                0.0,
                Stroke::new(2.0, Color32::from_rgb(st.color[0], st.color[1], st.color[2])),
                StrokeKind::Inside,
            );
        }
    }
}

pub fn run_annotate_pdf(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &AnnotatePdfState,
) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let dest = make_tool_dest(cfg, &src, "annotated", "pdf");
    let detail = file_name(&src);
    let anns = st.annotations.clone();
    core.runner.enqueue(
        "Editing PDF",
        &detail,
        "pen-tool",
        Box::new(move |_, prog| {
            let staged = StagedOutput::new(&dest)?;
            pdf_annotate::apply_annotations_to_pdf(&src, &anns, &staged.stage_path)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Merge PDFs (+ Images) --------

pub struct MergePdfState {
    pub items: Vec<(String, usize)>, // path, page count
}

impl MergePdfState {
    pub fn new(files: &[String]) -> Self {
        let items = files
            .iter()
            .map(|p| {
                let count = if FileFormat::detect(Path::new(p)) == Some(FileFormat::Pdf) {
                    pdf_ops::pdf_page_count(Path::new(p)).unwrap_or(1)
                } else {
                    1
                };
                (p.clone(), count)
            })
            .collect();
        Self { items }
    }
}

pub fn ui_merge_pdf(ui: &mut Ui, st: &mut MergePdfState, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Merge Order (PDFs & Images)").size(15.0).color(p.ink));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if secondary_button(ui, p, "+ Add files", true).clicked()
                && let Some(picked) = rfd::FileDialog::new()
                    .add_filter("PDF & Images", &["pdf", "png", "jpg", "jpeg", "webp"])
                    .pick_files()
                {
                    for f in picked {
                        let s = f.to_string_lossy().to_string();
                        let count = if FileFormat::detect(&f) == Some(FileFormat::Pdf) {
                            pdf_ops::pdf_page_count(&f).unwrap_or(1)
                        } else {
                            1
                        };
                        st.items.push((s, count));
                    }
                }
        });
    });
    ui.add_space(8.0);
    let mut swap = None;
    let mut remove = None;
    let len = st.items.len();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, (path, pages)) in st.items.iter().enumerate() {
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    badge_pill(ui, &format!("#{}", i + 1), p.surface_high, p.ink_muted);
                    ui.label(egui::RichText::new(file_name(Path::new(path))).color(p.ink));
                    badge_pill(ui, &format!("{pages} pg"), p.accent_soft, p.accent_text);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, p, "close", 24.0, "Remove").clicked() {
                            remove = Some(i);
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
        st.items.swap(a, b);
    }
    if let Some(i) = remove {
        st.items.remove(i);
    }
}

pub fn run_merge_pdf(core: &Arc<AppCore>, cfg: &AppSettings, st: &MergePdfState) {
    if st.items.is_empty() {
        return;
    }
    let paths: Vec<PathBuf> = st.items.iter().map(|(p, _)| PathBuf::from(p)).collect();
    let first = paths[0].clone();
    let dest = make_tool_dest(cfg, &first, "merged", "pdf");
    let detail = format!("{} files", paths.len());
    let ff = cfg.ffmpeg_path.clone();
    core.runner.enqueue(
        "Merging",
        &detail,
        "files",
        Box::new(move |_, prog| {
            let staged = StagedOutput::new(&dest)?;
            pdf_ops::merge_pdfs_and_images(&paths, &ff, &staged.stage_path)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Organize PDF Pages (hayro thumbnails!) --------

pub struct OrganizePdfState {
    pub pages: Vec<PdfPageRef>,
    pub thumbs_raw: Arc<Mutex<Vec<(usize, DynamicImage)>>>,
    pub thumb_tex: Vec<Option<TextureHandle>>,
    pub loading: Arc<Mutex<bool>>,
}

impl OrganizePdfState {
    pub fn new(files: &[String], core: &Arc<AppCore>) -> Self {
        let mut pages = Vec::new();
        for f in files {
            let count = pdf_ops::pdf_page_count(Path::new(f)).unwrap_or(0);
            for idx in 0..count {
                pages.push(PdfPageRef {
                    id: Uuid::new_v4().to_string(),
                    source_index: idx,
                    rotation: 0,
                    source_path: f.clone(),
                });
            }
        }
        let thumbs_raw = Arc::new(Mutex::new(Vec::new()));
        let loading = Arc::new(Mutex::new(true));
        let raw_c = thumbs_raw.clone();
        let ld_c = loading.clone();
        let pages_c = pages.clone();
        let core_c = core.clone();
        core.rt.spawn_blocking(move || {
            for (i, pr) in pages_c.iter().enumerate() {
                if let Ok(img) = pdf_ops::render_pdf_page(Path::new(&pr.source_path), pr.source_index, 40.0) {
                    let thumb = img.resize(180, 220, image::imageops::FilterType::Triangle);
                    crate::lock_or_recover(&raw_c).push((i, thumb));
                    core_c.request_repaint();
                }
            }
            *crate::lock_or_recover(&ld_c) = false;
            core_c.request_repaint();
        });
        let len = pages.len();
        Self {
            pages,
            thumbs_raw,
            thumb_tex: vec![None; len],
            loading,
        }
    }
}

pub fn ui_organize_pdf(
    ui: &mut Ui,
    ctx: &egui::Context,
    st: &mut OrganizePdfState,
    p: &Palette,
) {
    let incoming: Vec<(usize, DynamicImage)> = std::mem::take(&mut *crate::lock_or_recover(&st.thumbs_raw));
    for (idx, img) in incoming {
        if idx < st.thumb_tex.len() {
            st.thumb_tex[idx] = Some(dynamic_image_to_texture(ctx, &format!("org_pdf_{idx}"), &img));
        }
    }

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Organize Pages").size(15.0).color(p.ink));
        badge_pill(ui, &format!("{} pages", st.pages.len()), p.surface_high, p.ink_muted);
        if *crate::lock_or_recover(&st.loading) {
            ui.label(egui::RichText::new("Rendering thumbnails…").size(11.5).color(p.accent_text));
        }
    });
    ui.add_space(8.0);

    let mut swap = None;
    let mut rotate = None;
    let mut delete = None;
    let len = st.pages.len();

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for i in 0..len {
                let pr = &st.pages[i];
                card_frame(p).show(ui, |ui| {
                    ui.set_width(142.0);
                    ui.vertical_centered(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::new(124.0, 152.0), Sense::hover());
                        ui.painter().rect_filled(ir, 5.0, p.stage_bg);
                        if let Some(Some(tex)) = st.thumb_tex.get(i) {
                            let ts = tex.resolution_vec2();
                            let s = (ir.width() / ts.x.max(1.0)).min(ir.height() / ts.y.max(1.0));
                            let r = Rect::from_center_size(ir.center(), ts * s);
                            ui.painter().image(
                                tex.id(),
                                r,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                        ui.label(
                            egui::RichText::new(format!("Page {} ({}°)", pr.source_index + 1, pr.rotation))
                                .size(11.5)
                                .color(p.ink),
                        );
                        ui.horizontal(|ui| {
                            if i > 0 && icon_button(ui, p, "arrow-left", 24.0, "Move left").clicked() {
                                swap = Some((i, i - 1));
                            }
                            if i + 1 < len && icon_button(ui, p, "arrow-right", 24.0, "Move right").clicked() {
                                swap = Some((i, i + 1));
                            }
                            if icon_button(ui, p, "rotate-cw", 24.0, "Rotate 90°").clicked() {
                                rotate = Some(i);
                            }
                            if len > 1 && icon_button(ui, p, "close", 24.0, "Delete page").clicked() {
                                delete = Some(i);
                            }
                        });
                    });
                });
            }
        });
    });

    if let Some((a, b)) = swap {
        st.pages.swap(a, b);
        if a < st.thumb_tex.len() && b < st.thumb_tex.len() {
            st.thumb_tex.swap(a, b);
        }
    }
    if let Some(i) = rotate {
        st.pages[i].rotation = (st.pages[i].rotation + 90).rem_euclid(360);
    }
    if let Some(i) = delete {
        st.pages.remove(i);
        if i < st.thumb_tex.len() {
            st.thumb_tex.remove(i);
        }
    }
}

pub fn run_organize_pdf(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &OrganizePdfState,
) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let dest = make_tool_dest(cfg, &src, "organized", "pdf");
    let detail = file_name(&src);
    let pages = st.pages.clone();
    core.runner.enqueue(
        "Organizing",
        &detail,
        "layers",
        Box::new(move |_, prog| {
            let staged = StagedOutput::new(&dest)?;
            pdf_ops::assemble_pages(&pages, &staged.stage_path)?;
            prog(1.0);
            Ok(vec![staged.publish()?])
        }),
    );
}

// -------- Split PDF --------

pub struct SplitPdfState {
    pub mode: PdfSplitMode,
    pub every: usize,
    pub ranges: String,
    pub page_count: usize,
}

impl SplitPdfState {
    pub fn new(files: &[String]) -> Self {
        let count = files
            .first()
            .and_then(|f| pdf_ops::pdf_page_count(Path::new(f)).ok())
            .unwrap_or(1);
        Self {
            mode: PdfSplitMode::EveryPage,
            every: 2,
            ranges: "1-2, 3-4".into(),
            page_count: count,
        }
    }
}

pub fn ui_split_pdf(ui: &mut Ui, st: &mut SplitPdfState, p: &Palette) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Split Mode").size(14.0).color(p.ink));
            badge_pill(ui, &format!("{} pages", st.page_count), p.surface_high, p.ink_muted);
        });
        ui.add_space(8.0);
        let mut mode_idx = match st.mode {
            PdfSplitMode::EveryPage => 0,
            PdfSplitMode::EveryN => 1,
            PdfSplitMode::Ranges => 2,
        };
        segmented_toggle(
            ui,
            p,
            &mut mode_idx,
            &[(0, "Every page"), (1, "Every N pages"), (2, "Custom ranges")],
        );
        st.mode = match mode_idx {
            1 => PdfSplitMode::EveryN,
            2 => PdfSplitMode::Ranges,
            _ => PdfSplitMode::EveryPage,
        };
        ui.add_space(10.0);
        match st.mode {
            PdfSplitMode::EveryPage => {
                ui.label(
                    egui::RichText::new(format!("Exports {} separate single-page PDF files.", st.page_count))
                        .color(p.ink_muted),
                );
            }
            PdfSplitMode::EveryN => {
                let mut n = st.every as i32;
                ui.add(egui::Slider::new(&mut n, 1..=st.page_count.max(1) as i32).text("Pages per file"));
                st.every = n.max(1) as usize;
            }
            PdfSplitMode::Ranges => {
                ui.label(egui::RichText::new("Page ranges (e.g. 1-3, 5, 8-10):").color(p.ink_muted));
                ui.add(egui::TextEdit::singleline(&mut st.ranges).desired_width(320.0));
            }
        }
    });
}

pub fn run_split_pdf(
    core: &Arc<AppCore>,
    cfg: &AppSettings,
    files: &[String],
    st: &SplitPdfState,
) {
    let Some(first) = files.first() else { return };
    let src = PathBuf::from(first);
    let out_dir = cfg.output_location.resolve_dir(&src, &cfg.custom_output_dir);
    let base = stripped_base_name(&file_name(&src));
    let folder = unique_directory(&out_dir, &format!("{base} pages"));
    let detail = file_name(&src);
    let mode = st.mode;
    let every = st.every;
    let ranges = st.ranges.clone();
    core.runner.enqueue(
        "Splitting",
        &detail,
        "split",
        Box::new(move |_, prog| {
            let out = pdf_ops::split_pdf(&src, mode, every, &ranges, &folder)?;
            prog(1.0);
            Ok(out)
        }),
    );
}
