use image::{DynamicImage, Rgba, RgbaImage};
use powerwheel_rs::engines::image_engine;
use powerwheel_rs::jobs::IslandStatePayload;
use powerwheel_rs::models::{
    CompanionPhase, CompanionStatePayload, FileFormat, JobInfo, JobStatus, RadialItem,
};
use powerwheel_rs::operations::pdf_ops;
use powerwheel_rs::pdf_annotate::{apply_annotations_to_pdf, AnnotationKind, PdfAnnotation};
use powerwheel_rs::platform::island_overlay::render_island_preview_rgba;
use powerwheel_rs::platform::wheel_overlay::{
    compute_wheel_items, render_wheel_preview_rgba, wedge_index_at_size, DEFAULT_WHEEL_SIZE,
};
use powerwheel_rs::settings::{AppSettings, NotchSurface, ProgressStyle, WheelStyle};
use std::fs;
use std::path::PathBuf;

fn tmp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pwrs-test-{tag}-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn pure_rust_pdf_annotate_roundtrip_modifies_rendered_pixels() {
    let dir = tmp_dir("pdf-ann");
    let src_pdf = dir.join("base.pdf");
    let out_pdf = dir.join("annotated.pdf");

    let blank = DynamicImage::ImageRgba8(RgbaImage::from_pixel(400, 500, Rgba([255, 255, 255, 255])));
    image_engine::write_images_pdf(&[blank], None, 0.0, &src_pdf, &|_| {}).unwrap();

    let anns = vec![
        PdfAnnotation {
            id: "1".into(),
            page_index: 0,
            kind: AnnotationKind::Pen,
            points: vec![(0.1, 0.2), (0.5, 0.4), (0.8, 0.25)],
            rect: (0.0, 0.0, 0.0, 0.0),
            color: [244, 132, 78],
            stroke_width: 5.0,
            opacity: 1.0,
            text: String::new(),
            font_size: 14.0,
        },
        PdfAnnotation {
            id: "2".into(),
            page_index: 0,
            kind: AnnotationKind::Highlight,
            points: vec![(0.1, 0.5), (0.85, 0.5)],
            rect: (0.0, 0.0, 0.0, 0.0),
            color: [250, 204, 21],
            stroke_width: 18.0,
            opacity: 0.35,
            text: String::new(),
            font_size: 14.0,
        },
        PdfAnnotation {
            id: "3".into(),
            page_index: 0,
            kind: AnnotationKind::Rect,
            points: vec![],
            rect: (0.15, 0.62, 0.3, 0.12),
            color: [34, 197, 94],
            stroke_width: 3.0,
            opacity: 1.0,
            text: String::new(),
            font_size: 14.0,
        },
        PdfAnnotation {
            id: "4".into(),
            page_index: 0,
            kind: AnnotationKind::Redact,
            points: vec![],
            rect: (0.55, 0.62, 0.3, 0.12),
            color: [0, 0, 0],
            stroke_width: 1.0,
            opacity: 1.0,
            text: String::new(),
            font_size: 14.0,
        },
        PdfAnnotation {
            id: "5".into(),
            page_index: 0,
            kind: AnnotationKind::Text,
            points: vec![],
            rect: (0.15, 0.82, 0.4, 0.06),
            color: [24, 23, 21],
            stroke_width: 1.0,
            opacity: 1.0,
            text: "Pure Rust PDF".into(),
            font_size: 18.0,
        },
        PdfAnnotation {
            id: "6".into(),
            page_index: 0,
            kind: AnnotationKind::Note,
            points: vec![],
            rect: (0.55, 0.80, 0.35, 0.10),
            color: [255, 242, 166],
            stroke_width: 1.0,
            opacity: 1.0,
            text: "Reviewed".into(),
            font_size: 12.0,
        },
    ];

    apply_annotations_to_pdf(&src_pdf, &anns, &out_pdf).unwrap();
    assert!(out_pdf.exists());
    assert_eq!(pdf_ops::pdf_page_count(&out_pdf).unwrap(), 1);

    let rendered = pdf_ops::render_pdf_page(&out_pdf, 0, 72.0).unwrap().to_rgba8();
    let non_white = rendered
        .pixels()
        .filter(|px| px[0] < 245 || px[1] < 245 || px[2] < 245)
        .count();
    assert!(non_white > 1000, "Expected annotated PDF pixels to differ from blank white, got {non_white}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn radial_wheel_svg_renders_with_alpha_and_hit_tests() {
    let items = vec![
        RadialItem::from_format(FileFormat::Webp),
        RadialItem::from_format(FileFormat::Png),
        RadialItem::from_format(FileFormat::Jpg),
        RadialItem::from_format(FileFormat::Pdf),
        RadialItem::from_format(FileFormat::Avif),
        RadialItem::from_format(FileFormat::Tiff),
    ];

    for (style, light) in [
        (WheelStyle::PrecisionDial, false),
        (WheelStyle::RoundedPetals, false),
        (WheelStyle::PrecisionDial, true),
    ] {
        let (rgba, w, h) = render_wheel_preview_rgba(
            &items,
            Some(0),
            "WEBP",
            style,
            true,
            light,
            "#f4844e",
            380,
        )
        .expect("resvg renders radial wheel");
        assert_eq!((w, h), (380, 380));
        // Outer corner must remain transparent.
        assert_eq!(rgba[3], 0, "top-left corner should be transparent");
        // Top wedge (12 o'clock) must have opaque alpha.
        let top_idx = ((80 * w + 190) * 4) as usize;
        assert!(rgba[top_idx + 3] > 180, "top wedge should be visible");
    }

    // Verify wedge hit-testing geometry matches 12 o'clock = 0.
    assert_eq!(wedge_index_at_size(0.0, -100.0, 6, DEFAULT_WHEEL_SIZE), Some(0));
    assert_eq!(wedge_index_at_size(0.0, 100.0, 6, DEFAULT_WHEEL_SIZE), Some(3));
    assert_eq!(wedge_index_at_size(0.0, 0.0, 6, DEFAULT_WHEEL_SIZE), None);

    // Save preview PNGs when requested for visual verification
    if std::env::var("PWRS_EXPORT_PREVIEWS").ok().as_deref() == Some("1") {
        let out_dir = tmp_dir("previews");
        println!("PWRS_PREVIEW_DIR={}", out_dir.display());
        let (rgba, w, h) = render_wheel_preview_rgba(
            &items,
            Some(0),
            "WEBP",
            WheelStyle::PrecisionDial,
            true,
            false,
            "#f4844e",
            560,
        )
        .unwrap();
        let img = RgbaImage::from_raw(w, h, rgba).unwrap();
        img.save(out_dir.join("wheel_dark.png")).unwrap();

        let (rgba2, w2, h2) = render_wheel_preview_rgba(
            &items,
            Some(2),
            "JPG",
            WheelStyle::RoundedPetals,
            true,
            false,
            "#f4844e",
            560,
        )
        .unwrap();
        RgbaImage::from_raw(w2, h2, rgba2)
            .unwrap()
            .save(out_dir.join("wheel_petals.png"))
            .unwrap();
    }
}

#[test]
fn citrus_island_and_card_render_cleanly() {
    let state = IslandStatePayload {
        expanded: true,
        style: ProgressStyle::Pill,
        surface: NotchSurface::Glass,
        companion: CompanionStatePayload {
            phase: CompanionPhase::Processing,
            gaze: 0.0,
            caption: "Making it happen…".into(),
        },
        jobs: vec![JobInfo {
            id: "j1".into(),
            title: "Compressing".into(),
            detail: "vacation-4k.mp4".into(),
            symbol: "compress".into(),
            progress: 0.64,
            status: JobStatus::Running,
            outputs: vec![],
            input_bytes: Some(42_000_000),
            output_bytes: None,
        }],
    };
    let (rgba, w, h) = render_island_preview_rgba(&state, "#f4844e", 0.35, 1.5).unwrap();
    assert!(w > 400 && h > 100);
    assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 200));

    let done_state = IslandStatePayload {
        expanded: true,
        style: ProgressStyle::Pill,
        surface: NotchSurface::Black,
        companion: CompanionStatePayload {
            phase: CompanionPhase::Success,
            gaze: 0.0,
            caption: "Done. Your file is ready.".into(),
        },
        jobs: vec![JobInfo {
            id: "j2".into(),
            title: "Compressing".into(),
            detail: "scan-report.pdf".into(),
            symbol: "compress".into(),
            progress: 1.0,
            status: JobStatus::Done,
            outputs: vec!["C:\\tmp\\scan-report compressed.pdf".into()],
            input_bytes: Some(5_500_000),
            output_bytes: Some(1_850_000),
        }],
    };
    let (rgba_d, wd, hd) = render_island_preview_rgba(&done_state, "#f4844e", 0.0, 1.5).unwrap();
    assert!(wd > 400 && hd > 100);

    if std::env::var("PWRS_EXPORT_PREVIEWS").ok().as_deref() == Some("1") {
        let out_dir = tmp_dir("island-previews");
        println!("PWRS_ISLAND_DIR={}", out_dir.display());
        RgbaImage::from_raw(w, h, rgba)
            .unwrap()
            .save(out_dir.join("island_processing.png"))
            .unwrap();
        RgbaImage::from_raw(wd, hd, rgba_d)
            .unwrap()
            .save(out_dir.join("island_done.png"))
            .unwrap();
    }
}

#[test]
fn compute_wheel_items_respects_pdf_and_mixed_rules() {
    let cfg = AppSettings::default();
    let (items, _, _) = compute_wheel_items(&["C:\\a.pdf".into()], false, &cfg);
    assert!(items.iter().any(|i| i.label == "EDIT PDF"));
    assert!(items.iter().any(|i| i.label == "SPLIT"));
    assert!(items.iter().any(|i| i.label == "ORGANIZE"));

    let (mixed, _, _) = compute_wheel_items(&["C:\\a.pdf".into(), "C:\\b.png".into()], false, &cfg);
    assert!(mixed.iter().any(|i| i.label == "MERGE"));
}
