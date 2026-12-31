use crate::models::{
    ConversionMatrix, FileActionId, FileFormat, FormatCategory, RadialAction, RadialItem, ToolID,
    WheelPresentationPayload,
};
use crate::paths::{file_name, validate_source_file, MAX_BATCH_FILES, MAX_INPUT_BYTES};
use crate::platform::win32_util::{cursor_physical_pos, monitor_at_point};
use crate::settings::{AppSettings, WheelStyle};
use crate::ui::icons::svg_icon_elements;
use crate::{lock_or_recover, read_or_recover};
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

pub const DEFAULT_WHEEL_SIZE: f64 = 380.0;

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn system_font_resolver() -> &'static resvg::usvg::FontdbResolver {
    static RESOLVER: OnceLock<resvg::usvg::FontdbResolver> = OnceLock::new();
    RESOLVER.get_or_init(resvg::usvg::FontdbResolver::system)
}

pub fn render_svg_premul_rgba(svg: &str, out_w: u32, out_h: u32) -> Option<Vec<u8>> {
    let opt = resvg::usvg::Options::default();
    let resolvers = resvg::usvg::Resolvers {
        font: system_font_resolver(),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &opt, &resolvers).ok()?;
    let size = tree.size();
    let sx = out_w as f32 / size.width().max(1.0);
    let sy = out_h as f32 / size.height().max(1.0);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(out_w, out_h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );
    Some(pixmap.take())
}

pub fn rgba_premul_to_bgra(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
}

pub fn rgba_premul_to_straight(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = a as f32 / 255.0;
            px[0] = ((px[0] as f32 / af).min(255.0)) as u8;
            px[1] = ((px[1] as f32 / af).min(255.0)) as u8;
            px[2] = ((px[2] as f32 / af).min(255.0)) as u8;
        }
    }
}

pub fn wedge_path(
    cx: f64,
    cy: f64,
    r0: f64,
    r1: f64,
    gap: f64,
    index: usize,
    count: usize,
    rounded_petals: bool,
) -> String {
    if count <= 1 {
        return format!(
            "M {x1:.2} {cy:.2} A {r1:.2} {r1:.2} 0 1 0 {x2:.2} {cy:.2} A {r1:.2} {r1:.2} 0 1 0 {x1:.2} {cy:.2} Z M {ix1:.2} {cy:.2} A {r0:.2} {r0:.2} 0 1 1 {ix2:.2} {cy:.2} A {r0:.2} {r0:.2} 0 1 1 {ix1:.2} {cy:.2} Z",
            x1 = cx + r1,
            x2 = cx - r1,
            ix1 = cx + r0,
            ix2 = cx - r0
        );
    }

    let slice = 2.0 * PI / (count as f64);
    let start_angle = -PI / 2.0 + slice * (index as f64) - slice / 2.0;
    let end_angle = start_angle + slice;

    let half_gap = gap * 0.5;
    let wanted_corner: f64 = if rounded_petals {
        if count > 8 { 16.0 } else { 22.0 }
    } else if count > 8 {
        10.0
    } else {
        14.0
    };
    let limit = (r0 * (slice * 0.34).sin() - half_gap) / (1.0 - (slice * 0.34).sin()).max(0.01);
    let k = wanted_corner.min(limit).max(4.0);

    let phi_outer = ((k + half_gap) / (r1 - k).max(1.0)).min(0.45).asin();
    let phi_inner = ((k + half_gap) / (r0 + k).max(1.0)).min(0.45).asin();

    let pt = |r: f64, a: f64| (cx + a.cos() * r, cy + a.sin() * r);

    let (o1x, o1y) = pt(r1, start_angle + phi_outer);
    let (o2x, o2y) = pt(r1, end_angle - phi_outer);
    let (i2x, i2y) = pt(r0, end_angle - phi_inner);
    let (i1x, i1y) = pt(r0, start_angle + phi_inner);

    let (co2x, co2y) = pt(r1, end_angle - half_gap / r1);
    let (eo2x, eo2y) = pt(r1 - k, end_angle - half_gap / r1);
    let (ei2x, ei2y) = pt(r0 + k, end_angle - half_gap / r0);
    let (ci2x, ci2y) = pt(r0, end_angle - half_gap / r0);

    let (ci1x, ci1y) = pt(r0, start_angle + half_gap / r0);
    let (ei1x, ei1y) = pt(r0 + k, start_angle + half_gap / r0);
    let (eo1x, eo1y) = pt(r1 - k, start_angle + half_gap / r1);
    let (co1x, co1y) = pt(r1, start_angle + half_gap / r1);

    let large_arc = if end_angle - start_angle - 2.0 * phi_outer > PI { 1 } else { 0 };
    let large_arc_in = if end_angle - start_angle - 2.0 * phi_inner > PI { 1 } else { 0 };

    format!(
        "M {o1x:.2} {o1y:.2} A {r1:.2} {r1:.2} 0 {large_arc} 1 {o2x:.2} {o2y:.2} Q {co2x:.2} {co2y:.2} {eo2x:.2} {eo2y:.2} L {ei2x:.2} {ei2y:.2} Q {ci2x:.2} {ci2y:.2} {i2x:.2} {i2y:.2} A {r0:.2} {r0:.2} 0 {large_arc_in} 0 {i1x:.2} {i1y:.2} Q {ci1x:.2} {ci1y:.2} {ei1x:.2} {ei1y:.2} L {eo1x:.2} {eo1y:.2} Q {co1x:.2} {co1y:.2} {o1x:.2} {o1y:.2} Z"
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_wheel_svg(
    items: &[RadialItem],
    highlighted: Option<usize>,
    title: &str,
    empty_message: &str,
    empty_detail: &str,
    wheel_style: WheelStyle,
    show_hints: bool,
    is_light: bool,
    accent_hex: &str,
    anim_scale: f64,
) -> String {
    let cx = 190.0_f64;
    let cy = 190.0_f64;
    let inner_r = 64.0_f64;
    let outer_r = 150.0_f64;
    let rounded_petals = wheel_style == WheelStyle::RoundedPetals;
    let gap = if rounded_petals { 9.0 } else { 4.0 };
    let dense = items.len() > 8;
    let label_radius = inner_r + (outer_r - inner_r) * 0.56;
    let accent_hover = lighten_hex(accent_hex, 0.14);
    let on_accent = if is_hex_light(accent_hex) { "#181715" } else { "#ffffff" };

    let mut body = String::new();

    if items.is_empty() {
        let bg_a = if is_light { "rgba(255,255,255,0.95)" } else { "rgba(42,46,58,0.88)" };
        let bg_b = if is_light { "rgba(241,245,249,0.93)" } else { "rgba(18,20,28,0.92)" };
        let border = if is_light { "rgba(15,23,42,0.16)" } else { "rgba(255,255,255,0.34)" };
        let ink = if is_light { "#0f172a" } else { "#ffffff" };
        let sub = if is_light { "#475569" } else { "#cbd5e1" };
        body.push_str(&format!(
            r#"<defs><linearGradient id="emp" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="{bg_a}"/><stop offset="100%" stop-color="{bg_b}"/></linearGradient></defs>
            <rect x="45" y="156" width="290" height="68" rx="16" fill="url(#emp)" stroke="{border}" stroke-width="1.2"/>
            <text x="190" y="185" text-anchor="middle" font-family="Segoe UI, Arial, sans-serif" font-size="13.5" font-weight="600" fill="{ink}">{msg}</text>
            <text x="190" y="206" text-anchor="middle" font-family="Segoe UI, Arial, sans-serif" font-size="11" fill="{sub}">{det}</text>"#,
            msg = xml_escape(empty_message),
            det = xml_escape(empty_detail),
        ));
    } else {
        let idle_stops = if is_light {
            r#"<stop offset="0%" stop-color="rgb(255,255,255)" stop-opacity="0.96"/>
               <stop offset="48%" stop-color="rgb(241,244,249)" stop-opacity="0.93"/>
               <stop offset="100%" stop-color="rgb(226,232,240)" stop-opacity="0.95"/>"#
        } else {
            r#"<stop offset="0%" stop-color="rgb(44,47,56)" stop-opacity="0.88"/>
               <stop offset="48%" stop-color="rgb(22,24,30)" stop-opacity="0.91"/>
               <stop offset="100%" stop-color="rgb(13,15,20)" stop-opacity="0.94"/>"#
        };
        let sheen_stops = if is_light {
            r#"<stop offset="0%" stop-color="rgb(255,255,255)" stop-opacity="0.55"/>
               <stop offset="40%" stop-color="rgb(255,255,255)" stop-opacity="0.10"/>
               <stop offset="100%" stop-color="rgb(15,23,42)" stop-opacity="0.06"/>"#
        } else {
            r#"<stop offset="0%" stop-color="rgb(255,255,255)" stop-opacity="0.22"/>
               <stop offset="32%" stop-color="rgb(255,255,255)" stop-opacity="0.04"/>
               <stop offset="72%" stop-color="rgb(0,0,0)" stop-opacity="0.00"/>
               <stop offset="100%" stop-color="rgb(255,255,255)" stop-opacity="0.08"/>"#
        };
        let rim_stops = if is_light {
            r#"<stop offset="0%" stop-color="rgb(15,23,42)" stop-opacity="0.18"/>
               <stop offset="50%" stop-color="rgb(15,23,42)" stop-opacity="0.12"/>
               <stop offset="100%" stop-color="rgb(15,23,42)" stop-opacity="0.22"/>"#
        } else {
            r#"<stop offset="0%" stop-color="rgb(255,255,255)" stop-opacity="0.72"/>
               <stop offset="35%" stop-color="rgb(224,242,254)" stop-opacity="0.28"/>
               <stop offset="68%" stop-color="rgb(255,255,255)" stop-opacity="0.14"/>
               <stop offset="100%" stop-color="rgb(255,237,213)" stop-opacity="0.48"/>"#
        };

        let outer_torus_fill = if is_light {
            r#"fill="rgb(241,245,249)" fill-opacity="0.24""#
        } else {
            r#"fill="none""#
        };

        body.push_str(&format!(
            r#"<defs>
                <linearGradient id="idle" x1="0.1" y1="0" x2="0.9" y2="1">{idle_stops}</linearGradient>
                <linearGradient id="sheen" x1="0" y1="0" x2="0" y2="1">{sheen_stops}</linearGradient>
                <linearGradient id="active" x1="0" y1="0" x2="1" y2="1">
                    <stop offset="0%" stop-color="{accent_hover}" stop-opacity="0.96"/>
                    <stop offset="55%" stop-color="{accent_hex}" stop-opacity="0.92"/>
                    <stop offset="100%" stop-color="{accent_hex}" stop-opacity="0.98"/>
                </linearGradient>
                <linearGradient id="rim" x1="0" y1="0" x2="1" y2="1">{rim_stops}</linearGradient>
            </defs>"#
        ));

        // Outer lens torus with hollow center cutout
        let or7 = outer_r + 7.0;
        let ir4 = inner_r - 4.0;
        body.push_str(&format!(
            r#"<path d="M {ox1:.2} {cy:.2} A {or7:.2} {or7:.2} 0 1 0 {ox2:.2} {cy:.2} A {or7:.2} {or7:.2} 0 1 0 {ox1:.2} {cy:.2} Z M {ix1:.2} {cy:.2} A {ir4:.2} {ir4:.2} 0 1 1 {ix2:.2} {cy:.2} A {ir4:.2} {ir4:.2} 0 1 1 {ix1:.2} {cy:.2} Z" {outer_torus_fill} fill-rule="evenodd"/>
            <circle cx="{cx:.1}" cy="{cy:.1}" r="{or7:.2}" fill="none" stroke="url(#rim)" stroke-width="1.35"/>
            <circle cx="{cx:.1}" cy="{cy:.1}" r="{or5:.2}" fill="none" stroke="{inner_ring_s}" stroke-width="0.9"/>
            <circle cx="{cx:.1}" cy="{cy:.1}" r="{ir4:.2}" fill="none" stroke="{bevel_s}" stroke-width="1.15"/>"#,
            ox1 = cx + or7,
            ox2 = cx - or7,
            ix1 = cx + ir4,
            ix2 = cx - ir4,
            or5 = outer_r + 5.2,
            inner_ring_s = if is_light { "rgba(255,255,255,0.85)" } else { "rgba(0,0,0,0.35)" },
            bevel_s = if is_light { "rgba(15,23,42,0.14)" } else { "rgba(255,255,255,0.34)" },
        ));

        let slice = 2.0 * PI / (items.len() as f64);
        let icon_sz = if dense { 15.0 } else { 18.0 };
        let font_sz = if dense { 9.2 } else { 10.6 };

        for (index, item) in items.iter().enumerate() {
            let selected = highlighted == Some(index);
            let d = wedge_path(cx, cy, inner_r, outer_r, gap, index, items.len(), rounded_petals);
            let fill = if selected { "url(#active)" } else { "url(#idle)" };
            let stroke = if selected {
                "rgba(255,242,232,0.95)"
            } else {
                "url(#rim)"
            };
            let sw = if selected { "1.85" } else { "1.25" };

            body.push_str(&format!(
                r#"<path d="{d}" fill="{fill}" fill-rule="evenodd"/>
                <path d="{d}" fill="url(#sheen)" fill-rule="evenodd" stroke="{stroke}" stroke-width="{sw}"/>"#
            ));

            let mid_angle = -PI / 2.0 + slice * (index as f64);
            let lx = cx + mid_angle.cos() * label_radius;
            let ly = cy + mid_angle.sin() * label_radius;

            let fg = if selected {
                on_accent
            } else if is_light {
                "#181715"
            } else {
                "#f8fafc"
            };
            let icon_inner = svg_icon_elements(&item.symbol);
            let icon_scale = icon_sz / 24.0;
            let icon_tx = lx - icon_sz * 0.5;
            let icon_ty = ly - icon_sz * 0.85;

            if !selected && !is_light {
                // Subtle drop shadow behind label for bright wallpaper contrast
                body.push_str(&format!(
                    r#"<text x="{lx:.2}" y="{ty:.2}" text-anchor="middle" font-family="Segoe UI, Arial, sans-serif" font-size="{font_sz:.1}" font-weight="600" fill="rgba(0,0,0,0.6)">{lbl}</text>"#,
                    ty = ly + 12.8,
                    lbl = xml_escape(&truncate_chars(&item.label, 10)),
                ));
            }

            body.push_str(&format!(
                r#"<g transform="translate({icon_tx:.2},{icon_ty:.2}) scale({icon_scale:.4})" fill="none" stroke="{fg}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{icon_inner}</g>
                <text x="{lx:.2}" y="{ty:.2}" text-anchor="middle" font-family="Segoe UI, Arial, sans-serif" font-size="{font_sz:.1}" font-weight="600" fill="{fg}">{lbl}</text>"#,
                ty = ly + 11.8,
                lbl = xml_escape(&truncate_chars(&item.label, 10)),
            ));
        }

        if show_hints {
            let hub_w = ((title.chars().count() as f64) * 7.2 + 28.0).clamp(76.0, 118.0);
            let hub_h = 32.0;
            let hx = cx - hub_w * 0.5;
            let hy = cy - hub_h * 0.5;
            let hub_bg_a = if is_light { "rgb(255,255,255)" } else { "rgb(44,48,58)" };
            let hub_bg_b = if is_light { "rgb(241,245,249)" } else { "rgb(18,20,26)" };
            let hub_op = if is_light { "0.96" } else { "0.92" };
            let hub_border = if is_light { "rgba(15,23,42,0.16)" } else { "rgba(255,255,255,0.34)" };
            let hub_ink = if is_light { "#181715" } else { "#f2f0ec" };
            body.push_str(&format!(
                r#"<defs><linearGradient id="hub" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="{hub_bg_a}" stop-opacity="{hub_op}"/><stop offset="100%" stop-color="{hub_bg_b}" stop-opacity="{hub_op}"/></linearGradient></defs>
                <rect x="{hx:.2}" y="{hy:.2}" width="{hub_w:.2}" height="{hub_h:.2}" rx="16" fill="url(#hub)" stroke="{hub_border}" stroke-width="1.2"/>
                <text x="{cx:.1}" y="{ty:.2}" text-anchor="middle" font-family="Segoe UI, Arial, sans-serif" font-size="11.2" font-weight="600" fill="{hub_ink}">{t}</text>"#,
                ty = cy + 4.0,
                t = xml_escape(&truncate_chars(title, 13)),
            ));
        }
    }

    let s = anim_scale.clamp(0.85, 1.0);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="380" height="380" viewBox="0 0 380 380">
        <g transform="translate(190,190) scale({s:.4}) translate(-190,-190)">{body}</g>
        </svg>"#
    )
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

fn parse_rgb(hex: &str) -> (u8, u8, u8) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() >= 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(244);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(132);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(78);
        return (r, g, b);
    }
    (244, 132, 78)
}

fn lighten_hex(hex: &str, t: f32) -> String {
    let (r, g, b) = parse_rgb(hex);
    let mix = |c: u8| (c as f32 + (255.0 - c as f32) * t).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", mix(r), mix(g), mix(b))
}

fn is_hex_light(hex: &str) -> bool {
    let (r, g, b) = parse_rgb(hex);
    let lum = 0.2126 * (r as f32 / 255.0) + 0.7152 * (g as f32 / 255.0) + 0.0722 * (b as f32 / 255.0);
    lum > 0.48
}

/// Renders a live straight-alpha RGBA image of the wheel for embedded preview inside Settings.
#[allow(clippy::too_many_arguments)]
pub fn render_wheel_preview_rgba(
    items: &[RadialItem],
    highlighted: Option<usize>,
    title: &str,
    wheel_style: WheelStyle,
    show_hints: bool,
    is_light: bool,
    accent_hex: &str,
    px_size: u32,
) -> Option<(Vec<u8>, u32, u32)> {
    let svg = build_wheel_svg(
        items,
        highlighted,
        title,
        "No items",
        "",
        wheel_style,
        show_hints,
        is_light,
        accent_hex,
        1.0,
    );
    let mut rgba = render_svg_premul_rgba(&svg, px_size, px_size)?;
    rgba_premul_to_straight(&mut rgba);
    Some((rgba, px_size, px_size))
}

/// Orders `items` so keys in `pinned` appear first (in exact pinned order).
pub fn apply_wheel_order<T, F>(items: Vec<T>, pinned: &[String], key_fn: F) -> Vec<T>
where
    F: Fn(&T) -> &str,
{
    if pinned.is_empty() || items.len() <= 1 {
        return items;
    }
    let mut out = Vec::with_capacity(items.len());
    let mut rem_opts: Vec<Option<T>> = items.into_iter().map(Some).collect();
    for pin in pinned {
        for slot in rem_opts.iter_mut() {
            if let Some(item) = slot.as_ref()
                && key_fn(item) == pin.as_str() {
                    if let Some(taken) = slot.take() {
                        out.push(taken);
                    }
                    break;
                }
        }
    }
    for item in rem_opts.into_iter().flatten() {
        out.push(item);
    }
    out
}

pub fn wedge_index_at_size(dx: f64, dy: f64, count: usize, wheel_size: f64) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let ratio = (wheel_size / DEFAULT_WHEEL_SIZE).max(0.5);
    let inner_r = 64.0 * ratio;
    let outer_r = 150.0 * ratio;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < inner_r || dist > outer_r + 26.0 * ratio {
        return None;
    }
    let slice = 2.0 * PI / (count as f64);
    let mut angle = dy.atan2(dx) + PI / 2.0 + slice / 2.0;
    while angle < 0.0 {
        angle += 2.0 * PI;
    }
    while angle >= 2.0 * PI {
        angle -= 2.0 * PI;
    }
    Some(((angle / slice).floor() as usize).min(count - 1))
}

pub trait WheelDispatch: Send + Sync + 'static {
    fn dispatch_action(&self, action: RadialAction, files: Vec<String>);
    fn on_hover_change(&self, label: Option<&str>, direction: f64);
    fn on_begin_watching(&self);
    fn on_end_watching(&self);
    fn play_hover_sound(&self);
}

struct WheelState {
    visible: bool,
    interactive: bool,
    advanced: bool,
    present_gen: u64,
    files: Vec<String>,
    items: Vec<RadialItem>,
    highlighted: Option<usize>,
    empty_message: String,
    empty_detail: String,
    window_phys_x: i32,
    window_phys_y: i32,
    window_scale: f64,
    wheel_size: f64,
    presented_at: Instant,
    is_light: bool,
    accent_hex: String,
    wheel_style: WheelStyle,
    show_hints: bool,
    reduce_motion: bool,
}

#[derive(Clone)]
pub struct WheelController {
    settings: Arc<RwLock<AppSettings>>,
    dispatch: Arc<Mutex<Option<Arc<dyn WheelDispatch>>>>,
    state: Arc<Mutex<WheelState>>,
    #[cfg(windows)]
    hwnd_tx: Arc<Mutex<Option<std::sync::mpsc::Sender<OverlayMsg>>>>,
}

#[cfg(windows)]
enum OverlayMsg {
    Sync,
    Hide,
}

impl WheelController {
    pub fn new(settings: Arc<RwLock<AppSettings>>) -> Self {
        let controller = Self {
            settings,
            dispatch: Arc::new(Mutex::new(None)),
            state: Arc::new(Mutex::new(WheelState {
                visible: false,
                interactive: false,
                advanced: false,
                present_gen: 0,
                files: vec![],
                items: vec![],
                highlighted: None,
                empty_message: "No conversions available".into(),
                empty_detail: String::new(),
                window_phys_x: 0,
                window_phys_y: 0,
                window_scale: 1.0,
                wheel_size: DEFAULT_WHEEL_SIZE,
                presented_at: Instant::now(),
                is_light: false,
                accent_hex: "#f4844e".into(),
                wheel_style: WheelStyle::PrecisionDial,
                show_hints: true,
                reduce_motion: false,
            })),
            #[cfg(windows)]
            hwnd_tx: Arc::new(Mutex::new(None)),
        };

        #[cfg(windows)]
        {
            let (tx, rx) = std::sync::mpsc::channel::<OverlayMsg>();
            *lock_or_recover(&controller.hwnd_tx) = Some(tx);
            let ctrl_thread = controller.clone();
            std::thread::Builder::new()
                .name("powerwheel-wheel-wnd".into())
                .spawn(move || win32_wheel_thread(ctrl_thread, rx))
                .ok();
        }

        controller
    }

    pub fn set_dispatch(&self, dispatch: Arc<dyn WheelDispatch>) {
        *lock_or_recover(&self.dispatch) = Some(dispatch);
    }

    pub fn snapshot(&self) -> WheelPresentationPayload {
        let s = lock_or_recover(&self.state);
        let title = default_or_hover_title(&s);
        WheelPresentationPayload {
            visible: s.visible,
            interactive: s.interactive,
            advanced: s.advanced,
            files: s.files.clone(),
            items: s.items.clone(),
            highlighted: s.highlighted,
            title,
            empty_message: s.empty_message.clone(),
            empty_detail: s.empty_detail.clone(),
            center_x: s.wheel_size * 0.5,
            center_y: s.wheel_size * 0.5,
            wheel_size: s.wheel_size.round() as u32,
        }
    }

    pub fn is_visible(&self) -> bool {
        lock_or_recover(&self.state).visible
    }

    pub fn is_interactive(&self) -> bool {
        lock_or_recover(&self.state).interactive
    }

    pub fn present_generation(&self) -> u64 {
        lock_or_recover(&self.state).present_gen
    }

    pub fn can_auto_dismiss_on_blur(&self) -> bool {
        let s = lock_or_recover(&self.state);
        s.visible && s.interactive && s.presented_at.elapsed() >= Duration::from_millis(450)
    }

    pub fn present_drag(&self, files: Vec<String>, phys_x: i32, phys_y: i32, advanced: bool) {
        self.present_internal_physical(files, phys_x, phys_y, advanced, false);
    }

    pub fn present_picker(&self, files: Vec<String>, advanced: bool) {
        let (px, py) = cursor_physical_pos();
        self.present_internal_physical(files, px, py, advanced, true);
    }

    fn current_theme_tokens(cfg: &AppSettings) -> (bool, String) {
        let is_light = match cfg.appearance_mode {
            crate::settings::AppearanceMode::Light => true,
            crate::settings::AppearanceMode::Dark => false,
            crate::settings::AppearanceMode::System => !crate::platform::win32_util::system_prefers_dark(),
        };
        let accent = if cfg.sync_windows_accent {
            crate::settings::get_windows_accent_hex().unwrap_or_else(|| "#f4844e".into())
        } else {
            "#f4844e".into()
        };
        (is_light, accent)
    }

    fn present_internal_physical(
        &self,
        files: Vec<String>,
        phys_x: i32,
        phys_y: i32,
        advanced: bool,
        interactive: bool,
    ) {
        let cfg = read_or_recover(&self.settings).clone();
        let wheel_size = cfg.wheel_size.clamp(280, 560) as f64;
        let mon = monitor_at_point(phys_x, phys_y);
        let scale = mon.scale.max(0.75);
        let wheel_phys = (wheel_size * scale).round() as i32;
        let pad = (8.0 * scale).round() as i32;
        let half = wheel_phys / 2;
        let wx = (phys_x - half).clamp(
            mon.x + pad,
            (mon.x + mon.width - wheel_phys - pad).max(mon.x + pad),
        );
        let wy = (phys_y - half).clamp(
            mon.y + pad,
            (mon.y + mon.height - wheel_phys - pad).max(mon.y + pad),
        );

        let (items, empty_message, empty_detail) = compute_wheel_items(&files, advanced, &cfg);
        let (is_light, accent_hex) = Self::current_theme_tokens(&cfg);

        let empty = {
            let mut s = lock_or_recover(&self.state);
            s.present_gen = s.present_gen.wrapping_add(1);
            s.interactive = interactive;
            s.advanced = advanced;
            s.files = files;
            s.highlighted = None;
            s.window_phys_x = wx;
            s.window_phys_y = wy;
            s.window_scale = scale;
            s.wheel_size = wheel_size;
            s.presented_at = Instant::now();
            s.is_light = is_light;
            s.accent_hex = accent_hex;
            s.wheel_style = cfg.wheel_style;
            s.show_hints = cfg.show_wheel_hints;
            s.reduce_motion = cfg.reduce_motion;
            s.items = items;
            s.empty_message = empty_message;
            s.empty_detail = empty_detail;
            if s.items.is_empty() && !s.files.is_empty() {
                s.visible = false;
                true
            } else {
                s.visible = true;
                false
            }
        };

        if empty {
            self.send_overlay(OverlayMsg::Hide);
            return;
        }
        if let Some(d) = lock_or_recover(&self.dispatch).clone() {
            d.on_begin_watching();
        }
        self.send_overlay(OverlayMsg::Sync);
    }

    pub fn update_modes(&self, advanced: bool) {
        let cfg = read_or_recover(&self.settings).clone();
        let files_opt = {
            let s = lock_or_recover(&self.state);
            if !s.visible || s.interactive || s.advanced == advanced {
                None
            } else {
                Some(s.files.clone())
            }
        };
        let Some(files) = files_opt else { return };
        let (items, empty_message, empty_detail) = compute_wheel_items(&files, advanced, &cfg);
        let (changed, should_hide) = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible || s.interactive || s.files != files {
                (false, false)
            } else {
                s.advanced = advanced;
                s.highlighted = None;
                s.items = items;
                s.empty_message = empty_message;
                s.empty_detail = empty_detail;
                let hide = s.items.is_empty() && !s.files.is_empty();
                if hide {
                    s.visible = false;
                }
                (true, hide)
            }
        };
        if should_hide {
            self.send_overlay(OverlayMsg::Hide);
        } else if changed {
            self.send_overlay(OverlayMsg::Sync);
        }
    }

    pub fn adopt_files(&self, paths: Vec<PathBuf>) {
        let clean: Vec<String> = paths
            .into_iter()
            .take(MAX_BATCH_FILES)
            .filter_map(|p| validate_source_file(&p, MAX_INPUT_BYTES).ok())
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        if clean.is_empty() {
            return;
        }
        let cfg = read_or_recover(&self.settings).clone();
        let mode_opt = {
            let s = lock_or_recover(&self.state);
            if !s.visible || s.files == clean {
                None
            } else {
                Some(s.advanced)
            }
        };
        let Some(advanced) = mode_opt else { return };
        let (items, empty_message, empty_detail) = compute_wheel_items(&clean, advanced, &cfg);
        let changed = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible || s.files == clean {
                false
            } else {
                s.files = clean;
                s.items = items;
                s.empty_message = empty_message;
                s.empty_detail = empty_detail;
                true
            }
        };
        if changed {
            self.send_overlay(OverlayMsg::Sync);
        }
    }

    pub fn update_hover_screen_physical(&self, cur_x: i32, cur_y: i32) {
        let (changed, label, direction, play_sound) = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible {
                return;
            }
            let half_phys = s.wheel_size * 0.5 * s.window_scale;
            let dx = (cur_x as f64 - (s.window_phys_x as f64 + half_phys)) / s.window_scale;
            let dy = (cur_y as f64 - (s.window_phys_y as f64 + half_phys)) / s.window_scale;
            let (c, l, d) = apply_hover_delta(&mut s, dx, dy);
            let snd = c && l.is_some() && read_or_recover(&self.settings).wheel_hover_sound;
            (c, l, d, snd)
        };
        if changed {
            if let Some(d) = lock_or_recover(&self.dispatch).clone() {
                d.on_hover_change(label.as_deref(), direction);
                if play_sound {
                    d.play_hover_sound();
                }
            }
            self.send_overlay(OverlayMsg::Sync);
        }
    }

    pub fn update_hover_local_pos(&self, local_px_x: f64, local_px_y: f64) {
        let (changed, label, direction, play_sound) = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible {
                return;
            }
            let half_phys = s.wheel_size * 0.5 * s.window_scale;
            let dx = (local_px_x - half_phys) / s.window_scale;
            let dy = (local_px_y - half_phys) / s.window_scale;
            let (c, l, d) = apply_hover_delta(&mut s, dx, dy);
            let snd = c && l.is_some() && read_or_recover(&self.settings).wheel_hover_sound;
            (c, l, d, snd)
        };
        if changed {
            if let Some(d) = lock_or_recover(&self.dispatch).clone() {
                d.on_hover_change(label.as_deref(), direction);
                if play_sound {
                    d.play_hover_sound();
                }
            }
            self.send_overlay(OverlayMsg::Sync);
        }
    }

    pub fn set_highlighted(&self, index: Option<usize>) {
        let (changed, label, direction, play_sound) = {
            let mut s = lock_or_recover(&self.state);
            let valid = index.filter(|&i| i < s.items.len());
            if valid != s.highlighted {
                s.highlighted = valid;
                let lbl = valid.and_then(|i| s.items.get(i).map(|it| it.label.clone()));
                let dir = valid
                    .map(|i| {
                        ((i as f64) * 2.0 * PI / (s.items.len().max(1) as f64) - PI / 2.0).cos()
                    })
                    .unwrap_or(0.0);
                let snd = lbl.is_some() && read_or_recover(&self.settings).wheel_hover_sound;
                (true, lbl, dir, snd)
            } else {
                (false, None, 0.0, false)
            }
        };
        if changed {
            if let Some(d) = lock_or_recover(&self.dispatch).clone() {
                d.on_hover_change(label.as_deref(), direction);
                if play_sound {
                    d.play_hover_sound();
                }
            }
            self.send_overlay(OverlayMsg::Sync);
        }
    }

    pub fn cycle_highlight(&self, delta: isize) {
        let next = {
            let s = lock_or_recover(&self.state);
            if s.items.is_empty() {
                None
            } else {
                let len = s.items.len() as isize;
                let cur = match s.highlighted {
                    Some(i) => i as isize,
                    None => if delta > 0 { -1 } else { 0 },
                };
                Some(((cur + delta).rem_euclid(len)) as usize)
            }
        };
        self.set_highlighted(next);
    }

    pub fn select_highlighted(&self) {
        let idx = lock_or_recover(&self.state).highlighted;
        if let Some(i) = idx {
            self.select_index(i);
        }
    }

    pub fn select_index(&self, idx: usize) {
        let (item, files) = {
            let s = lock_or_recover(&self.state);
            let Some(item) = s.items.get(idx).cloned() else {
                return;
            };
            (item, s.files.clone())
        };
        crate::updater::log(&format!(
            "wheel select {} on {} files",
            item.detail,
            files.len()
        ));
        self.hide();
        if let Some(d) = lock_or_recover(&self.dispatch).clone() {
            d.dispatch_action(item.action, files);
        }
    }

    pub fn commit_or_hide_after_release(&self, expected_gen: u64) {
        let (visible, interactive, highlighted) = {
            let s = lock_or_recover(&self.state);
            if s.present_gen != expected_gen {
                return;
            }
            (s.visible, s.interactive, s.highlighted)
        };
        if !visible || interactive {
            return;
        }
        if let Some(idx) = highlighted {
            self.select_index(idx);
        } else {
            self.hide();
        }
    }

    pub fn hide(&self) {
        let was_visible = {
            let mut s = lock_or_recover(&self.state);
            if !s.visible {
                return;
            }
            s.visible = false;
            s.interactive = false;
            s.highlighted = None;
            s.present_gen = s.present_gen.wrapping_add(1);
            true
        };
        if was_visible {
            self.send_overlay(OverlayMsg::Hide);
            if let Some(d) = lock_or_recover(&self.dispatch).clone() {
                d.on_end_watching();
            }
        }
    }

    #[cfg(windows)]
    fn send_overlay(&self, msg: OverlayMsg) {
        if let Some(tx) = lock_or_recover(&self.hwnd_tx).as_ref() {
            let _ = tx.send(msg);
        }
    }

    #[cfg(not(windows))]
    fn send_overlay(&self, _msg: OverlayMsg) {}
}

fn default_or_hover_title(s: &WheelState) -> String {
    if let Some(idx) = s.highlighted
        && let Some(it) = s.items.get(idx) {
            return it.label.clone();
        }
    if s.items.len() == 1 {
        s.items[0].label.clone()
    } else if s.advanced {
        "TOOLS".into()
    } else {
        "CONVERT".into()
    }
}

fn apply_hover_delta(s: &mut WheelState, dx: f64, dy: f64) -> (bool, Option<String>, f64) {
    let next = wedge_index_at_size(dx, dy, s.items.len(), s.wheel_size);
    if next != s.highlighted {
        s.highlighted = next;
        let lbl = next.and_then(|i| s.items.get(i).map(|it| it.label.clone()));
        let dir = next
            .map(|i| {
                let count = s.items.len().max(1) as f64;
                ((i as f64) * 2.0 * PI / count - PI / 2.0).cos()
            })
            .unwrap_or(0.0);
        (true, lbl, dir)
    } else {
        (false, None, 0.0)
    }
}

pub fn item_pin_key(item: &RadialItem) -> &str {
    match &item.action {
        RadialAction::Convert { target } => target.key(),
        RadialAction::Tool { tool } => tool.key(),
        RadialAction::FileAction { action } => action.key(),
    }
}

pub fn compute_wheel_items(
    files: &[String],
    advanced: bool,
    cfg: &AppSettings,
) -> (Vec<RadialItem>, String, String) {
    let count = files.len();
    if count == 0 {
        let empty_msg = if advanced {
            "Drop here for tools"
        } else {
            "Drop here to convert"
        };
        return (
            Vec::new(),
            empty_msg.into(),
            "Move the files over the wheel".into(),
        );
    }
    let empty_detail = if count == 1 {
        file_name(std::path::Path::new(&files[0]))
    } else {
        format!("{count} files")
    };

    let all_archives = count > 0
        && files.iter().all(|p| {
            FileFormat::detect(std::path::Path::new(p))
                .map(|f| f.category() == FormatCategory::Archive)
                .unwrap_or(false)
        });

    let formats: Vec<FileFormat> = files
        .iter()
        .filter_map(|p| FileFormat::detect(std::path::Path::new(p)))
        .collect();
    if formats.len() != count {
        let fallback_items: Vec<RadialItem> =
            [FileActionId::Zip, FileActionId::SevenZ, FileActionId::TarGz]
                .into_iter()
                .map(RadialItem::from_file_action)
                .collect();
        return (
            fallback_items,
            "No conversions available".into(),
            empty_detail,
        );
    }

    if advanced {
        let items: Vec<RadialItem> = ToolID::available_for(&formats)
            .into_iter()
            .filter(|t| !cfg.hidden_wheel_tools.iter().any(|h| h == t.key()))
            .map(RadialItem::from_tool)
            .collect();
        let ordered = apply_wheel_order(items, &cfg.pinned_wheel_tools, item_pin_key);
        return (
            ordered,
            "No tools enabled for this selection".into(),
            empty_detail,
        );
    }

    let has_pdf = formats.contains(&FileFormat::Pdf);
    let has_image = formats
        .iter()
        .any(|f| f.category() == FormatCategory::Image);
    let only_images_and_pdfs = has_pdf
        && has_image
        && formats
            .iter()
            .all(|f| *f == FileFormat::Pdf || f.category() == FormatCategory::Image);

    let mut items = Vec::new();
    if all_archives {
        items.push(RadialItem::from_file_action(FileActionId::Extract));
    }
    if formats.iter().all(|f| *f == FileFormat::Pdf) {
        for t in [
            ToolID::AnnotatePDF,
            ToolID::MergePDF,
            ToolID::OrganizePDF,
            ToolID::SplitPDF,
        ] {
            if t.applies_to(&formats) && !cfg.hidden_wheel_tools.iter().any(|h| h == t.key()) {
                items.push(RadialItem::from_tool(t));
            }
        }
    } else if only_images_and_pdfs
        && !cfg.hidden_wheel_tools.iter().any(|h| h == ToolID::MergePDF.key())
    {
        items.push(RadialItem::from_tool(ToolID::MergePDF));
    }
    for target in ConversionMatrix::common_targets(&formats) {
        if !cfg.hidden_wheel_formats.iter().any(|h| h == target.key()) {
            items.push(RadialItem::from_format(target));
        }
    }
    if items.is_empty() {
        for a in [FileActionId::Zip, FileActionId::SevenZ, FileActionId::TarGz] {
            items.push(RadialItem::from_file_action(a));
        }
    }
    let mut combined_pins =
        Vec::with_capacity(cfg.pinned_wheel_tools.len() + cfg.pinned_wheel_formats.len());
    combined_pins.extend(cfg.pinned_wheel_tools.iter().cloned());
    combined_pins.extend(cfg.pinned_wheel_formats.iter().cloned());
    let ordered = apply_wheel_order(items, &combined_pins, item_pin_key);
    let empty_msg = if count > 1 {
        "No shared conversion for these files"
    } else {
        "No conversions enabled or available"
    };
    (ordered, empty_msg.into(), empty_detail)
}

// ---------------- Pure Win32 Layered Window ----------------

#[cfg(windows)]
fn win32_wheel_thread(ctrl: WheelController, rx: std::sync::mpsc::Receiver<OverlayMsg>) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateEllipticRgn, DeleteObject, SetWindowRgn, RGN_DIFF,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetWindowLongPtrW, PeekMessageW,
        RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        TranslateMessage, GWL_EXSTYLE, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WM_ACTIVATE, WM_KEYDOWN,
        WM_LBUTTONDOWN, WM_MOUSEMOVE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    static CTRL_PTR: Mutex<Option<WheelController>> = Mutex::new(None);
    *lock_or_recover(&CTRL_PTR) = Some(ctrl.clone());

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let get_ctrl = || CTRL_PTR.lock().ok().and_then(|g| g.clone());
        match msg {
            WM_MOUSEMOVE => {
                if let Some(c) = get_ctrl()
                    && c.is_interactive() {
                        let lx = (lparam.0 & 0xFFFF) as i16 as f64;
                        let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f64;
                        c.update_hover_local_pos(lx, ly);
                    }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                if let Some(c) = get_ctrl()
                    && c.is_interactive() {
                        let lx = (lparam.0 & 0xFFFF) as i16 as f64;
                        let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f64;
                        c.update_hover_local_pos(lx, ly);
                        if lock_or_recover(&c.state).highlighted.is_some() {
                            c.select_highlighted();
                        } else {
                            c.hide();
                        }
                    }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                if let Some(c) = get_ctrl()
                    && c.is_interactive() {
                        let vk = wparam.0 as u16;
                        if vk == VK_ESCAPE.0 {
                            c.hide();
                        } else if vk == VK_RETURN.0 {
                            c.select_highlighted();
                        } else if vk == VK_RIGHT.0 || vk == VK_DOWN.0 {
                            c.cycle_highlight(1);
                        } else if vk == VK_LEFT.0 || vk == VK_UP.0 {
                            c.cycle_highlight(-1);
                        }
                    }
                LRESULT(0)
            }
            WM_ACTIVATE => {
                // WA_INACTIVE == 0
                if (wparam.0 & 0xFFFF) == 0
                    && let Some(c) = get_ctrl()
                        && c.can_auto_dismiss_on_blur() {
                            c.hide();
                        }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    let cls_name = crate::platform::win32_util::wide_null("PowerWheelRSRadialWheel");
    let title = crate::platform::win32_util::wide_null("PowerWheel Radial Overlay");

    let hwnd = unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
        let Ok(h) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PCWSTR(cls_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            0,
            0,
            380,
            380,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        h
    };

    let render_now = |hwnd: HWND, anim_t: f64| {
        let snap = {
            let s = lock_or_recover(&ctrl.state);
            if !s.visible {
                return;
            }
            (
                s.items.clone(),
                s.highlighted,
                default_or_hover_title(&s),
                s.empty_message.clone(),
                s.empty_detail.clone(),
                s.wheel_style,
                s.show_hints,
                s.is_light,
                s.accent_hex.clone(),
                s.window_phys_x,
                s.window_phys_y,
                s.wheel_size,
                s.window_scale,
                s.interactive,
                s.reduce_motion,
            )
        };
        let (
            items,
            highlighted,
            title,
            empty_msg,
            empty_det,
            style,
            show_hints,
            is_light,
            accent_hex,
            wx,
            wy,
            wheel_size,
            scale,
            interactive,
            reduce_motion,
        ) = snap;

        let ease = if reduce_motion {
            1.0
        } else {
            let u = 1.0 - anim_t.clamp(0.0, 1.0);
            1.0 - u * u * u
        };
        let anim_scale = 0.94 + 0.06 * ease;
        let alpha = (ease * 255.0).round().clamp(0.0, 255.0) as u8;

        let phys = (wheel_size * scale).round().max(64.0) as u32;
        let svg = build_wheel_svg(
            &items,
            highlighted,
            &title,
            &empty_msg,
            &empty_det,
            style,
            show_hints,
            is_light,
            &accent_hex,
            anim_scale,
        );
        if let Some(mut buf) = render_svg_premul_rgba(&svg, phys, phys) {
            rgba_premul_to_bgra(&mut buf);
            unsafe {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let new_ex = if interactive {
                    (ex & !(WS_EX_NOACTIVATE.0 as isize)) | (WS_EX_TOOLWINDOW.0 as isize)
                } else {
                    ex | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize)
                };
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);

                // Hollow center pass-through in drag mode so Explorer drag stays alive underneath.
                if !interactive {
                    let ratio = (wheel_size / DEFAULT_WHEEL_SIZE).max(0.5);
                    let w = phys as i32;
                    let cx = w / 2;
                    let outer_r = (188.0 * ratio * scale).round() as i32;
                    let inner_r = (52.0 * ratio * scale).round() as i32;
                    let outer = CreateEllipticRgn(cx - outer_r, cx - outer_r, cx + outer_r, cx + outer_r);
                    let inner = CreateEllipticRgn(cx - inner_r, cx - inner_r, cx + inner_r, cx + inner_r);
                    let ring = CreateEllipticRgn(0, 0, 1, 1);
                    CombineRgn(Some(ring), Some(outer), Some(inner), RGN_DIFF);
                    let _ = DeleteObject(outer.into());
                    let _ = DeleteObject(inner.into());
                    SetWindowRgn(hwnd, Some(ring), false);
                } else {
                    SetWindowRgn(hwnd, None, false);
                }

                crate::platform::win32_util::blit_layered_window(
                    hwnd,
                    wx,
                    wy,
                    phys as i32,
                    phys as i32,
                    &buf,
                    alpha,
                );
            }
        }
    };

    let mut is_shown = false;
    let mut anim_start = Instant::now();
    let mut last_gen = 0u64;

    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let mut dirty = false;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                OverlayMsg::Sync => {
                    let (vis, pgen, inter) = {
                        let s = lock_or_recover(&ctrl.state);
                        (s.visible, s.present_gen, s.interactive)
                    };
                    if vis {
                        if !is_shown || pgen != last_gen {
                            anim_start = Instant::now();
                            last_gen = pgen;
                        }
                        render_now(hwnd, anim_start.elapsed().as_secs_f64() / 0.14);
                        if !is_shown {
                            unsafe {
                                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                                let _ = SetWindowPos(
                                    hwnd,
                                    Some(HWND_TOPMOST),
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                );
                                if inter {
                                    let _ = SetForegroundWindow(hwnd);
                                }
                            }
                            is_shown = true;
                        }
                        dirty = false;
                    }
                }
                OverlayMsg::Hide => {
                    if is_shown {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                        is_shown = false;
                    }
                }
            }
        }

        let _ = dirty;
        if is_shown {
            let elapsed = anim_start.elapsed().as_secs_f64();
            if elapsed < 0.16 {
                render_now(hwnd, elapsed / 0.14);
                std::thread::sleep(Duration::from_millis(10));
            } else {
                std::thread::sleep(Duration::from_millis(16));
            }
        } else {
            std::thread::sleep(Duration::from_millis(16));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wedge_hit_test_scales_with_wheel_size() {
        for size in [280.0, 380.0, 560.0] {
            let ratio = size / DEFAULT_WHEEL_SIZE;
            // Dead center hits no wedge
            assert_eq!(wedge_index_at_size(0.0, 0.0, 6, size), None);
            // Far outside hits no wedge
            assert_eq!(wedge_index_at_size(200.0 * ratio, 0.0, 6, size), None);
            // Top center hits index 0 (wedge centered at -PI/2)
            assert_eq!(wedge_index_at_size(0.0, -110.0 * ratio, 6, size), Some(0));
            // Bottom center hits index 3 for 6 wedges
            assert_eq!(wedge_index_at_size(0.0, 110.0 * ratio, 6, size), Some(3));
        }
    }

    #[test]
    fn apply_wheel_order_respects_custom_order() {
        let candidates = vec![
            FileFormat::Png,
            FileFormat::Jpg,
            FileFormat::Webp,
            FileFormat::Avif,
        ];
        let pinned = vec![
            FileFormat::Webp.key().to_string(),
            FileFormat::Png.key().to_string(),
        ];
        let ordered = apply_wheel_order(candidates, &pinned, |f| f.key());
        assert_eq!(
            ordered,
            vec![FileFormat::Webp, FileFormat::Png, FileFormat::Jpg, FileFormat::Avif]
        );
    }
}
