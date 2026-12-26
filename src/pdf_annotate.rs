use crate::operations::pdf_ops::load_lopdf;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Object, Stream};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnnotationKind {
    Pen,
    Highlight,
    Rect,
    Redact,
    Text,
    Note,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfAnnotation {
    pub id: String,
    pub page_index: usize,
    pub kind: AnnotationKind,
    /// Normalized page coordinates (0..=1, origin top-left).
    pub points: Vec<(f32, f32)>,
    /// Normalized bounding box for Rect/Redact/Text/Note (x, y, w, h, top-left origin).
    pub rect: (f32, f32, f32, f32),
    pub color: [u8; 3],
    pub stroke_width: f32,
    pub opacity: f32,
    pub text: String,
    pub font_size: f32,
}

fn pdf_color(c: [u8; 3]) -> Vec<Object> {
    vec![
        Object::Real(c[0] as f64 / 255.0),
        Object::Real(c[1] as f64 / 255.0),
        Object::Real(c[2] as f64 / 255.0),
    ]
}

fn parse_mediabox(doc: &lopdf::Document, page_id: lopdf::ObjectId) -> (f64, f64, f64, f64) {
    let mut cur = Some(page_id);
    while let Some(id) = cur {
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        if let Ok(obj) = dict.get(b"MediaBox").and_then(|o| o.as_array())
            && obj.len() == 4 {
                let to_f = |o: &Object| -> f64 {
                    match o {
                        Object::Integer(i) => *i as f64,
                        Object::Real(r) => *r,
                        _ => 0.0,
                    }
                };
                return (to_f(&obj[0]), to_f(&obj[1]), to_f(&obj[2]), to_f(&obj[3]));
            }
        cur = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    (0.0, 0.0, 612.0, 792.0)
}

fn escape_pdf_str(s: &str) -> Vec<u8> {
    // WinAnsi-safe ASCII fallback (non-ASCII replaced cleanly with '?')
    s.chars()
        .map(|c| {
            let b = c as u32;
            if (0x20..=0x7E).contains(&b) {
                b as u8
            } else if c == '\n' {
                b' '
            } else {
                b'?'
            }
        })
        .collect()
}

/// Applies pure-Rust annotations directly into the PDF page content streams and saves to `dest`.
pub fn apply_annotations_to_pdf(
    source: &Path,
    annotations: &[PdfAnnotation],
    dest: &Path,
) -> Result<(), String> {
    let mut doc = load_lopdf(source)?;
    let pages = doc.get_pages();

    // Ensure Helvetica standard Type1 font is available when any Text/Note annotation exists.
    let mut font_id_opt = None;
    if annotations
        .iter()
        .any(|a| matches!(a.kind, AnnotationKind::Text | AnnotationKind::Note))
    {
        let mut font_dict = Dictionary::new();
        font_dict.set("Type", "Font");
        font_dict.set("Subtype", "Type1");
        font_dict.set("BaseFont", "Helvetica");
        font_id_opt = Some(doc.add_object(font_dict));
    }

    // Group annotations by page index.
    let mut by_page: std::collections::BTreeMap<usize, Vec<&PdfAnnotation>> =
        std::collections::BTreeMap::new();
    for ann in annotations {
        by_page.entry(ann.page_index).or_default().push(ann);
    }

    for (page_idx, page_anns) in by_page {
        let Some((&_page_num, &page_id)) = pages.iter().nth(page_idx) else {
            continue;
        };
        let (x0, y0, x1, y1) = parse_mediabox(&doc, page_id);
        let pw = (x1 - x0).max(1.0);
        let ph = (y1 - y0).max(1.0);

        let mut ops: Vec<Operation> = Vec::new();
        let mut extgstates: Vec<(String, f64)> = Vec::new();
        let mut needs_font = false;

        for (i, ann) in page_anns.iter().enumerate() {
            ops.push(Operation::new("q", vec![]));

            // Alpha graphics state if translucent
            if ann.opacity < 0.99 {
                let gs_name = format!("PWRGS{i}");
                extgstates.push((gs_name.clone(), (ann.opacity as f64).clamp(0.05, 1.0)));
                ops.push(Operation::new("gs", vec![Object::Name(gs_name.into_bytes())]));
            }

            let to_pdf = |nx: f32, ny: f32| -> (f64, f64) {
                (x0 + nx as f64 * pw, y0 + (1.0 - ny as f64) * ph)
            };

            match ann.kind {
                AnnotationKind::Pen | AnnotationKind::Highlight => {
                    if ann.points.len() >= 2 {
                        let w = if ann.kind == AnnotationKind::Highlight {
                            (ann.stroke_width as f64).max(8.0)
                        } else {
                            (ann.stroke_width as f64).max(1.0)
                        };
                        ops.push(Operation::new("RG", pdf_color(ann.color)));
                        ops.push(Operation::new("w", vec![Object::Real(w)]));
                        ops.push(Operation::new("J", vec![Object::Integer(1)])); // round cap
                        ops.push(Operation::new("j", vec![Object::Integer(1)])); // round join
                        let (sx, sy) = to_pdf(ann.points[0].0, ann.points[0].1);
                        ops.push(Operation::new("m", vec![Object::Real(sx), Object::Real(sy)]));
                        for &(px, py) in &ann.points[1..] {
                            let (tx, ty) = to_pdf(px, py);
                            ops.push(Operation::new("l", vec![Object::Real(tx), Object::Real(ty)]));
                        }
                        ops.push(Operation::new("S", vec![]));
                    }
                }
                AnnotationKind::Rect => {
                    let (rx, ry, rw, rh) = ann.rect;
                    let (px, py_top) = to_pdf(rx, ry);
                    let w = (rw as f64 * pw).max(1.0);
                    let h = (rh as f64 * ph).max(1.0);
                    ops.push(Operation::new("RG", pdf_color(ann.color)));
                    ops.push(Operation::new("w", vec![Object::Real((ann.stroke_width as f64).max(1.5))]));
                    ops.push(Operation::new(
                        "re",
                        vec![
                            Object::Real(px),
                            Object::Real(py_top - h),
                            Object::Real(w),
                            Object::Real(h),
                        ],
                    ));
                    ops.push(Operation::new("S", vec![]));
                }
                AnnotationKind::Redact => {
                    let (rx, ry, rw, rh) = ann.rect;
                    let (px, py_top) = to_pdf(rx, ry);
                    let w = (rw as f64 * pw).max(1.0);
                    let h = (rh as f64 * ph).max(1.0);
                    ops.push(Operation::new("rg", pdf_color(ann.color)));
                    ops.push(Operation::new(
                        "re",
                        vec![
                            Object::Real(px),
                            Object::Real(py_top - h),
                            Object::Real(w),
                            Object::Real(h),
                        ],
                    ));
                    ops.push(Operation::new("f", vec![]));
                }
                AnnotationKind::Text => {
                    if !ann.text.trim().is_empty() {
                        needs_font = true;
                        let (px, py) = to_pdf(ann.rect.0, ann.rect.1);
                        let fs = (ann.font_size as f64).clamp(6.0, 96.0);
                        ops.push(Operation::new("rg", pdf_color(ann.color)));
                        ops.push(Operation::new("BT", vec![]));
                        ops.push(Operation::new(
                            "Tf",
                            vec![Object::Name(b"PWRF1".to_vec()), Object::Real(fs)],
                        ));
                        ops.push(Operation::new(
                            "Td",
                            vec![Object::Real(px), Object::Real(py - fs)],
                        ));
                        ops.push(Operation::new(
                            "Tj",
                            vec![Object::String(
                                escape_pdf_str(&ann.text),
                                lopdf::StringFormat::Literal,
                            )],
                        ));
                        ops.push(Operation::new("ET", vec![]));
                    }
                }
                AnnotationKind::Note => {
                    needs_font = true;
                    let (rx, ry, rw, rh) = ann.rect;
                    let (px, py_top) = to_pdf(rx, ry);
                    let w = (rw as f64 * pw).max(90.0);
                    let h = (rh as f64 * ph).max(32.0);
                    // Sticky note background
                    ops.push(Operation::new(
                        "rg",
                        vec![Object::Real(1.0), Object::Real(0.95), Object::Real(0.65)],
                    ));
                    ops.push(Operation::new(
                        "RG",
                        vec![Object::Real(0.85), Object::Real(0.68), Object::Real(0.1)],
                    ));
                    ops.push(Operation::new("w", vec![Object::Real(0.8)]));
                    ops.push(Operation::new(
                        "re",
                        vec![
                            Object::Real(px),
                            Object::Real(py_top - h),
                            Object::Real(w),
                            Object::Real(h),
                        ],
                    ));
                    ops.push(Operation::new("B", vec![]));
                    // Note text
                    if !ann.text.trim().is_empty() {
                        let fs = (ann.font_size as f64).clamp(8.0, 24.0);
                        ops.push(Operation::new("rg", pdf_color([24, 23, 21])));
                        ops.push(Operation::new("BT", vec![]));
                        ops.push(Operation::new(
                            "Tf",
                            vec![Object::Name(b"PWRF1".to_vec()), Object::Real(fs)],
                        ));
                        ops.push(Operation::new(
                            "Td",
                            vec![Object::Real(px + 6.0), Object::Real(py_top - fs - 6.0)],
                        ));
                        ops.push(Operation::new(
                            "Tj",
                            vec![Object::String(
                                escape_pdf_str(&ann.text),
                                lopdf::StringFormat::Literal,
                            )],
                        ));
                        ops.push(Operation::new("ET", vec![]));
                    }
                }
            }

            ops.push(Operation::new("Q", vec![]));
        }

        if ops.is_empty() {
            continue;
        }

        // Attach ExtGState & Font into page Resources dictionary
        let mut gs_ids: Vec<(String, lopdf::ObjectId)> = Vec::new();
        for (name, alpha) in extgstates {
            let mut gs = Dictionary::new();
            gs.set("Type", "ExtGState");
            gs.set("ca", Object::Real(alpha));
            gs.set("CA", Object::Real(alpha));
            let id = doc.add_object(gs);
            gs_ids.push((name, id));
        }

        if needs_font || !gs_ids.is_empty() {
            let mut res_dict = doc
                .get_dictionary(page_id)
                .ok()
                .and_then(|d| d.get(b"Resources").ok())
                .and_then(|o| match o {
                    Object::Dictionary(dict) => Some(dict.clone()),
                    Object::Reference(rid) => doc.get_dictionary(*rid).ok().cloned(),
                    _ => None,
                })
                .unwrap_or_default();

            if needs_font
                && let Some(fid) = font_id_opt {
                    let mut fonts = res_dict
                        .get(b"Font")
                        .ok()
                        .and_then(|o| match o {
                            Object::Dictionary(d) => Some(d.clone()),
                            Object::Reference(rid) => doc.get_dictionary(*rid).ok().cloned(),
                            _ => None,
                        })
                        .unwrap_or_default();
                    fonts.set("PWRF1", fid);
                    res_dict.set("Font", Object::Dictionary(fonts));
                }

            if !gs_ids.is_empty() {
                let mut gs_map = res_dict
                    .get(b"ExtGState")
                    .ok()
                    .and_then(|o| match o {
                        Object::Dictionary(d) => Some(d.clone()),
                        Object::Reference(rid) => doc.get_dictionary(*rid).ok().cloned(),
                        _ => None,
                    })
                    .unwrap_or_default();
                for (name, id) in gs_ids {
                    gs_map.set(name, id);
                }
                res_dict.set("ExtGState", Object::Dictionary(gs_map));
            }

            if let Ok(page_dict) = doc.get_dictionary_mut(page_id) {
                page_dict.set("Resources", Object::Dictionary(res_dict));
            }
        }

        // Wrap existing page content in q ... Q so our annotations overlay cleanly in page coordinates
        let existing_stream = doc.get_page_content(page_id);
        let encoded_ops = Content { operations: ops }
            .encode()
            .map_err(|e| format!("Failed encoding PDF annotations: {e}"))?;

        let mut combined = Vec::with_capacity(existing_stream.len() + encoded_ops.len() + 8);
        combined.extend_from_slice(b"q\n");
        combined.extend_from_slice(&existing_stream);
        combined.extend_from_slice(b"\nQ\n");
        combined.extend_from_slice(&encoded_ops);

        let new_stream_id = doc.add_object(Stream::new(Dictionary::new(), combined));
        if let Ok(page_dict) = doc.get_dictionary_mut(page_id) {
            page_dict.set("Contents", Object::Reference(new_stream_id));
        }
    }

    doc.save(dest)
        .map_err(|e| format!("Failed saving annotated PDF: {e}"))?;
    Ok(())
}
