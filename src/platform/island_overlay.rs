use crate::jobs::{job_display_detail, job_display_title, IslandStatePayload, RunnerListener};
use crate::models::{CompanionPhase, JobStatus};
use crate::platform::wheel_overlay::{render_svg_premul_rgba, rgba_premul_to_bgra};
use crate::platform::win32_util::{cursor_physical_pos, monitor_at_point};
use crate::settings::{NotchSurface, ProgressStyle};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct HitButton {
    rect: (f64, f64, f64, f64), // logical x, y, w, h
    action: IslandAction,
}

#[derive(Clone, Debug)]
enum IslandAction {
    OpenFirst(String),
    Reveal(Vec<String>),
    CancelJob(String),
}

pub trait IslandDispatch: Send + Sync + 'static {
    fn open_file(&self, path: String);
    fn reveal_files(&self, paths: Vec<String>);
    fn cancel_job(&self, id: String);
    fn set_hover(&self, hovering: bool);
    fn get_accent_hex(&self) -> String;
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn trunc(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

fn format_delta(input: Option<u64>, output: Option<u64>) -> Option<(String, bool)> {
    let i = input?;
    let o = output?;
    if i == 0 || o == 0 {
        return None;
    }
    let fmt = |b: u64| {
        if b >= 1024 * 1024 {
            format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
        } else if b >= 1024 {
            format!("{:.0} KB", b as f64 / 1024.0)
        } else {
            format!("{b} B")
        }
    };
    let pct = (((o as f64 - i as f64) / i as f64) * 100.0).round() as i64;
    let sign = if pct > 0 { "+" } else { "" };
    Some((format!("{} → {} ({sign}{pct}%)", fmt(i), fmt(o)), o < i))
}

fn citrus_companion_svg(phase: CompanionPhase, accent_hex: &str, tick: f64) -> String {
    let radians = tick * 6.0;
    let bob = match phase {
        CompanionPhase::Received => -radians.sin().abs() * 4.5,
        CompanionPhase::Delivering => -radians.sin().abs() * 2.8,
        CompanionPhase::Processing => radians.sin() * 2.0,
        _ => 0.0,
    };
    let tilt = if phase == CompanionPhase::Processing {
        (radians * 0.5).sin() * 4.0
    } else {
        0.0
    };
    let happy = matches!(phase, CompanionPhase::Success | CompanionPhase::Delivering);
    let failed = phase == CompanionPhase::Failed;
    let working = phase == CompanionPhase::Processing;

    let mut extra = String::new();
    if matches!(phase, CompanionPhase::Received | CompanionPhase::Delivering) {
        let dx = if phase == CompanionPhase::Received { 7.0 } else { 50.0 };
        extra.push_str(&format!(
            r##"<g transform="translate({dx:.1},{dy:.1})">
                <rect x="-5" y="-7" width="10" height="13" rx="2" fill="#f2f0ec"/>
                <line x1="-2.5" y1="-2.5" x2="2.5" y2="-2.5" stroke="{accent_hex}" stroke-width="1.4" stroke-linecap="round"/>
                <line x1="-2.5" y1="1" x2="2.5" y2="1" stroke="{accent_hex}" stroke-width="1.4" stroke-linecap="round"/>
            </g>"##,
            dy = 22.0 + bob
        ));
    }
    if phase == CompanionPhase::Success {
        extra.push_str(
            r##"<path d="M55 9 L56.6 13.4 L61 15 L56.6 16.6 L55 21 L53.4 16.6 L49 15 L53.4 13.4 Z" fill="#22c55e"/>"##,
        );
    }

    let eyes = if happy {
        r##"<path d="M-11 2 Q-6.5 -4 -2 2" stroke="#181715" stroke-width="2.3" stroke-linecap="round" fill="none"/>
           <path d="M2 2 Q6.5 -4 11 2" stroke="#181715" stroke-width="2.3" stroke-linecap="round" fill="none"/>"##.to_string()
    } else {
        let ry = if phase == CompanionPhase::Cancelled {
            2.0
        } else if failed {
            3.5
        } else {
            5.2
        };
        let glints = if phase == CompanionPhase::Cancelled {
            ""
        } else {
            r##"<circle cx="-7.5" cy="-1.6" r="1.3" fill="#ffffff"/>
               <circle cx="5.5" cy="-1.6" r="1.3" fill="#ffffff"/>"##
        };
        format!(
            r##"<ellipse cx="-6.5" cy="0" rx="3.6" ry="{ry}" fill="#181715"/>
               <ellipse cx="6.5" cy="0" rx="3.6" ry="{ry}" fill="#181715"/>
               {glints}"##
        )
    };

    let mouth = match phase {
        CompanionPhase::Received => r##"<ellipse cx="0" cy="9.5" rx="3.2" ry="4" fill="#181715"/>"##,
        CompanionPhase::Failed => {
            r##"<path d="M-5.5 11 Q0 4.5 5.5 11" stroke="#181715" stroke-width="2.2" stroke-linecap="round" fill="none"/>"##
        }
        _ => {
            r##"<path d="M-5.5 7 Q0 13.5 5.5 7" stroke="#181715" stroke-width="2.2" stroke-linecap="round" fill="none"/>"##
        }
    };

    let gear = if working {
        let deg = (tick * 190.0) % 360.0;
        format!(
            r##"<g transform="translate(20,13) rotate({deg:.1})">
                <circle cx="0" cy="0" r="5" fill="none" stroke="#f2f0ec" stroke-width="2.1" stroke-dasharray="3 2"/>
                <circle cx="0" cy="0" r="1.8" fill="#f2f0ec"/>
            </g>"##
        )
    } else {
        String::new()
    };

    format!(
        r##"<ellipse cx="33" cy="56" rx="20" ry="3.5" fill="{accent_hex}" fill-opacity="0.22"/>
        {extra}
        <g transform="translate(33,{by:.2}) rotate({tilt:.2})">
            <circle cx="0" cy="0" r="21" fill="{accent_hex}" stroke="#181715" stroke-width="1.5"/>
            <circle cx="0" cy="0" r="16.5" fill="none" stroke="rgba(24,23,21,0.24)" stroke-width="1.4" stroke-dasharray="3 3"/>
            <ellipse cx="-11.5" cy="5.5" rx="3.5" ry="1.8" fill="rgba(24,23,21,0.14)"/>
            <ellipse cx="11.5" cy="5.5" rx="3.5" ry="1.8" fill="rgba(24,23,21,0.14)"/>
            <path d="M-13 -11 A 17 17 0 0 1 -5 -16" stroke="rgba(255,255,255,0.55)" stroke-width="2" stroke-linecap="round" fill="none"/>
            <g transform="translate(0,-2.5)">{eyes}</g>
            {mouth}
            {gear}
        </g>"##,
        by = 32.0 + bob,
    )
}

/// Renders a straight-alpha RGBA snapshot of the Progress Island or Corner Card for testing/preview.
pub fn render_island_preview_rgba(
    state: &IslandStatePayload,
    accent_hex: &str,
    tick: f64,
    scale: f64,
) -> Option<(Vec<u8>, u32, u32)> {
    let (svg, lw, lh, _hits) = build_island_svg(state, accent_hex, tick);
    let pw = (lw * scale).round().max(1.0) as u32;
    let ph = (lh * scale).round().max(1.0) as u32;
    let mut rgba = render_svg_premul_rgba(&svg, pw, ph)?;
    crate::platform::wheel_overlay::rgba_premul_to_straight(&mut rgba);
    Some((rgba, pw, ph))
}

fn build_island_svg(
    state: &IslandStatePayload,
    accent_hex: &str,
    tick: f64,
) -> (String, f64, f64, Vec<HitButton>) {
    let mut hits = Vec::new();
    let jobs = &state.jobs;
    let is_card = state.style == ProgressStyle::Card;

    if is_card {
        let w: f64 = 368.0;
        let mut h: f64 = 24.0;
        for j in jobs.iter().take(3) {
            h += 68.0;
            if j.status == JobStatus::Done && j.input_bytes.is_some() && j.output_bytes.is_some() {
                h += 22.0;
            }
        }
        h = h.max(88.0);
        let mut content = format!(
            r##"<rect x="4" y="4" width="{rw:.1}" height="{rh:.1}" rx="12" fill="#0c0c0b" stroke="#272623" stroke-width="1.2"/>"##,
            rw = w - 8.0,
            rh = h - 8.0
        );
        let mut y = 20.0;
        for (idx, job) in jobs.iter().take(3).enumerate() {
            if idx > 0 {
                content.push_str(&format!(
                    r##"<line x1="18" y1="{ly:.1}" x2="{lx2:.1}" y2="{ly:.1}" stroke="#272623" stroke-width="1"/>"##,
                    ly = y - 6.0,
                    lx2 = w - 18.0
                ));
            }
            content.push_str(&render_job_row(job, 18.0, &mut y, w - 36.0, accent_hex, &mut hits));
            y += 10.0;
        }
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{content}</svg>"#
        );
        return (svg, w, h, hits);
    }

    // Top-center Notch Pill
    let w = 460.0;
    let visible_jobs = jobs.len().min(3);
    let mut h = if visible_jobs == 0 {
        84.0
    } else {
        30.0 + (visible_jobs as f64) * 74.0
    };
    for j in jobs.iter().take(3) {
        if j.status == JobStatus::Done && j.input_bytes.is_some() && j.output_bytes.is_some() {
            h += 20.0;
        }
    }
    let is_glass = state.surface == NotchSurface::Glass;
    let bg = if is_glass {
        r##"<defs><linearGradient id="isl" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="rgb(42,46,56)" stop-opacity="0.90"/><stop offset="48%" stop-color="rgb(20,22,28)" stop-opacity="0.92"/><stop offset="100%" stop-color="rgb(12,13,17)" stop-opacity="0.95"/></linearGradient></defs>"##
    } else {
        r##"<defs><linearGradient id="isl" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#0c0c0b"/><stop offset="100%" stop-color="#0c0c0b"/></linearGradient></defs>"##
    };
    let border = if is_glass {
        "rgba(255,255,255,0.34)"
    } else {
        "#272623"
    };
    let top_spec = if is_glass {
        format!(
            r##"<line x1="24" y1="1.5" x2="{x2:.1}" y2="1.5" stroke="rgba(255,255,255,0.45)" stroke-width="1"/>"##,
            x2 = w - 24.0
        )
    } else {
        String::new()
    };

    let mut content = format!(
        r##"{bg}
        <rect x="6" y="0" width="{rw:.1}" height="{rh:.1}" rx="18" fill="url(#isl)" stroke="{border}" stroke-width="1.2"/>
        {top_spec}"##,
        rw = w - 12.0,
        rh = h - 4.0,
    );

    let comp = citrus_companion_svg(state.companion.phase, accent_hex, tick);
    let comp_y = (h - 64.0) * 0.5 - 2.0;
    content.push_str(&format!(r#"<g transform="translate(18,{comp_y:.1})">{comp}</g>"#));

    if visible_jobs == 0 {
        content.push_str(&format!(
            r##"<text x="98" y="{ty1:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="14.5" font-weight="600" fill="#f2f0ec">{cap}</text>
               <text x="98" y="{ty2:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="12" fill="#9b978e">Drop onto your choice</text>"##,
            ty1 = h * 0.5 - 5.0,
            ty2 = h * 0.5 + 15.0,
            cap = xml_esc(&trunc(&state.companion.caption, 38)),
        ));
    } else {
        let mut y = 22.0;
        for job in jobs.iter().take(3) {
            content.push_str(&render_job_row(job, 98.0, &mut y, w - 122.0, accent_hex, &mut hits));
            y += 10.0;
        }
    }

    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{content}</svg>"#
    );
    (svg, w, h, hits)
}

fn render_job_row(
    job: &crate::models::JobInfo,
    x: f64,
    y: &mut f64,
    width: f64,
    accent_hex: &str,
    hits: &mut Vec<HitButton>,
) -> String {
    let mut s = String::new();
    let title = job_display_title(job);
    let detail = job_display_detail(job);
    let done = job.status == JobStatus::Done;
    let failed = matches!(job.status, JobStatus::Failed { .. });
    let cancelled = job.status == JobStatus::Cancelled;
    let pct = (job.progress.clamp(0.0, 1.0) * 100.0).round() as i32;

    s.push_str(&format!(
        r##"<text x="{x:.1}" y="{ty:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="14" font-weight="600" fill="#f2f0ec">{t}</text>"##,
        ty = *y + 12.0,
        t = xml_esc(&trunc(&title, 34))
    ));

    if done {
        s.push_str(&format!(
            r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="9" fill="none" stroke="#22c55e" stroke-width="2"/>
               <path d="M{c1:.1} {cy:.1} L{c2:.1} {cy2:.1} L{c3:.1} {cy3:.1}" fill="none" stroke="#22c55e" stroke-width="2" stroke-linecap="round"/>"##,
            cx = x + width - 10.0,
            cy = *y + 7.0,
            c1 = x + width - 14.0,
            c2 = x + width - 11.0,
            cy2 = *y + 10.0,
            c3 = x + width - 6.0,
            cy3 = *y + 4.0,
        ));
    } else if failed {
        s.push_str(&format!(
            r##"<text x="{rx:.1}" y="{ty:.1}" text-anchor="end" font-family="Segoe UI, Arial, sans-serif" font-size="13" font-weight="700" fill="#ef4444">!</text>"##,
            rx = x + width - 4.0,
            ty = *y + 12.0,
        ));
    } else if cancelled {
        s.push_str(&format!(
            r##"<text x="{rx:.1}" y="{ty:.1}" text-anchor="end" font-family="Segoe UI, Arial, sans-serif" font-size="12" fill="#9b978e">—</text>"##,
            rx = x + width - 4.0,
            ty = *y + 12.0,
        ));
    } else {
        s.push_str(&format!(
            r##"<text x="{rx:.1}" y="{ty:.1}" text-anchor="end" font-family="Segoe UI, Arial, sans-serif" font-size="12" font-weight="600" fill="{accent_hex}">{pct}%</text>"##,
            rx = x + width - 24.0,
            ty = *y + 12.0,
        ));
        // Cancel X button
        let cx = x + width - 16.0;
        let cy = *y - 1.0;
        s.push_str(&format!(
            r##"<path d="M{a:.1} {b:.1} L{c:.1} {d:.1} M{c:.1} {b:.1} L{a:.1} {d:.1}" stroke="#9b978e" stroke-width="1.6" stroke-linecap="round"/>"##,
            a = cx + 4.0,
            b = cy + 4.0,
            c = cx + 12.0,
            d = cy + 12.0,
        ));
        hits.push(HitButton {
            rect: (cx, cy, 18.0, 18.0),
            action: IslandAction::CancelJob(job.id.clone()),
        });
    }

    let det_col = if failed { "#ef4444" } else { "#9b978e" };
    s.push_str(&format!(
        r#"<text x="{x:.1}" y="{ty:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="11.5" fill="{det_col}">{d}</text>"#,
        ty = *y + 29.0,
        d = xml_esc(&trunc(&detail, 46)),
    ));
    *y += 38.0;

    if done {
        if let Some((lbl, saved)) = format_delta(job.input_bytes, job.output_bytes) {
            let (bg, fg) = if saved {
                ("rgba(16,185,129,0.16)", "#34d399")
            } else {
                ("rgba(113,113,122,0.18)", "#d4d4d8")
            };
            let pw = (lbl.chars().count() as f64) * 6.5 + 14.0;
            s.push_str(&format!(
                r#"<rect x="{x:.1}" y="{ry:.1}" width="{pw:.1}" height="17" rx="5" fill="{bg}"/>
                   <text x="{tx:.1}" y="{ty:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="10.5" font-weight="600" fill="{fg}">{l}</text>"#,
                ry = *y - 2.0,
                tx = x + 7.0,
                ty = *y + 10.0,
                l = xml_esc(&lbl),
            ));
            *y += 20.0;
        }
        if !job.outputs.is_empty() {
            s.push_str(&format!(
                r##"<text x="{x:.1}" y="{ty:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="12.5" font-weight="600" fill="{accent_hex}">Open</text>
                   <text x="{sx:.1}" y="{ty:.1}" font-family="Segoe UI, Arial, sans-serif" font-size="12.5" font-weight="600" fill="#e5e2dc">Show in Explorer</text>"##,
                sx = x + 52.0,
                ty = *y + 14.0,
            ));
            hits.push(HitButton {
                rect: (x - 4.0, *y, 46.0, 22.0),
                action: IslandAction::OpenFirst(job.outputs[0].clone()),
            });
            hits.push(HitButton {
                rect: (x + 48.0, *y, 120.0, 22.0),
                action: IslandAction::Reveal(job.outputs.clone()),
            });
            *y += 24.0;
        }
    } else if !failed && !cancelled {
        let fill_w = (width * job.progress.clamp(0.0, 1.0)).max(4.0);
        s.push_str(&format!(
            r##"<rect x="{x:.1}" y="{ry:.1}" width="{width:.1}" height="6" rx="3" fill="#242421"/>
               <rect x="{x:.1}" y="{ry:.1}" width="{fill_w:.1}" height="6" rx="3" fill="{accent_hex}"/>"##,
            ry = *y + 4.0,
        ));
        *y += 18.0;
    }

    s
}

enum IslandMsg {
    Update(IslandStatePayload),
    Visible(bool),
}

#[derive(Clone)]
pub struct IslandOverlay {
    tx: std::sync::mpsc::Sender<IslandMsg>,
    dispatch: Arc<Mutex<Option<Arc<dyn IslandDispatch>>>>,
}

impl IslandOverlay {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<IslandMsg>();
        let dispatch: Arc<Mutex<Option<Arc<dyn IslandDispatch>>>> = Arc::new(Mutex::new(None));
        let d_clone = dispatch.clone();
        #[cfg(windows)]
        std::thread::Builder::new()
            .name("powerwheel-island-wnd".into())
            .spawn(move || win32_island_thread(rx, d_clone))
            .ok();
        #[cfg(not(windows))]
        {
            let _ = (rx, d_clone);
        }
        Self { tx, dispatch }
    }

    pub fn set_dispatch(&self, dispatch: Arc<dyn IslandDispatch>) {
        *crate::lock_or_recover(&self.dispatch) = Some(dispatch);
    }
}

impl Default for IslandOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl RunnerListener for IslandOverlay {
    fn on_island_update(&self, state: &IslandStatePayload) {
        let _ = self.tx.send(IslandMsg::Update(state.clone()));
    }

    fn on_island_visibility(&self, visible: bool) {
        let _ = self.tx.send(IslandMsg::Visible(visible));
    }
}

#[cfg(windows)]
fn win32_island_thread(
    rx: std::sync::mpsc::Receiver<IslandMsg>,
    dispatch: Arc<Mutex<Option<Arc<dyn IslandDispatch>>>>,
) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, RegisterClassW,
        SetWindowPos, ShowWindow, TranslateMessage, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WM_LBUTTONDOWN,
        WM_MOUSEMOVE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    };
    const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

    struct Shared {
        hits: Vec<HitButton>,
        scale: f64,
        dispatch: Arc<Mutex<Option<Arc<dyn IslandDispatch>>>>,
        tracking_leave: bool,
    }

    static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
    *crate::lock_or_recover(&SHARED) = Some(Shared {
        hits: vec![],
        scale: 1.0,
        dispatch: dispatch.clone(),
        tracking_leave: false,
    });

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_MOUSEMOVE => {
                if let Ok(mut g) = SHARED.lock()
                    && let Some(sh) = g.as_mut()
                        && !sh.tracking_leave {
                            sh.tracking_leave = true;
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            unsafe {
                                let _ = TrackMouseEvent(&mut tme);
                            }
                            if let Some(d) = sh.dispatch.lock().ok().and_then(|x| x.clone()) {
                                d.set_hover(true);
                            }
                        }
                LRESULT(0)
            }
            WM_MOUSELEAVE_MSG => {
                if let Ok(mut g) = SHARED.lock()
                    && let Some(sh) = g.as_mut() {
                        sh.tracking_leave = false;
                        if let Some(d) = sh.dispatch.lock().ok().and_then(|x| x.clone()) {
                            d.set_hover(false);
                        }
                    }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let lx = (lparam.0 & 0xFFFF) as i16 as f64;
                let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f64;
                let mut action_opt = None;
                let mut d_opt = None;
                if let Ok(g) = SHARED.lock()
                    && let Some(sh) = g.as_ref() {
                        let x = lx / sh.scale.max(0.5);
                        let y = ly / sh.scale.max(0.5);
                        for hb in &sh.hits {
                            if x >= hb.rect.0
                                && x <= hb.rect.0 + hb.rect.2
                                && y >= hb.rect.1
                                && y <= hb.rect.1 + hb.rect.3
                            {
                                action_opt = Some(hb.action.clone());
                                d_opt = sh.dispatch.lock().ok().and_then(|d| d.clone());
                                break;
                            }
                        }
                    }
                if let (Some(action), Some(d)) = (action_opt, d_opt) {
                    match action {
                        IslandAction::OpenFirst(p) => d.open_file(p),
                        IslandAction::Reveal(ps) => d.reveal_files(ps),
                        IslandAction::CancelJob(id) => d.cancel_job(id),
                    }
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    let cls = crate::platform::win32_util::wide_null("PowerWheelRSProgressIsland");
    let title = crate::platform::win32_util::wide_null("PowerWheel Progress");

    let hwnd = unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
        let Ok(h) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            0,
            0,
            460,
            100,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        h
    };

    let mut cur_state: Option<IslandStatePayload> = None;
    let mut visible = false;
    let mut last_tick = Instant::now();
    let start_time = Instant::now();

    let render = |hwnd: HWND, st: &IslandStatePayload, tick: f64| {
        let accent = dispatch
            .lock()
            .ok()
            .and_then(|d| d.as_ref().map(|x| x.get_accent_hex()))
            .unwrap_or_else(|| "#f4844e".into());
        let (svg, lw, lh, hits) = build_island_svg(st, &accent, tick);
        let (cx, cy) = cursor_physical_pos();
        let mon = monitor_at_point(cx, cy);
        let scale = mon.scale.max(0.75);
        let pw = (lw * scale).round().max(1.0) as i32;
        let ph = (lh * scale).round().max(1.0) as i32;
        let px = if st.style == ProgressStyle::Pill {
            mon.x + (mon.width - pw) / 2
        } else {
            mon.x + mon.width - pw - (20.0 * scale).round() as i32
        };
        let py = if st.style == ProgressStyle::Pill {
            mon.y
        } else {
            mon.y + (16.0 * scale).round() as i32
        };

        if let Ok(mut g) = SHARED.lock()
            && let Some(sh) = g.as_mut() {
                sh.hits = hits;
                sh.scale = scale;
            }
        if let Some(mut buf) = render_svg_premul_rgba(&svg, pw as u32, ph as u32) {
            rgba_premul_to_bgra(&mut buf);
            let alpha = if st.expanded { 255u8 } else { 0u8 };
            unsafe {
                crate::platform::win32_util::blit_layered_window(hwnd, px, py, pw, ph, &buf, alpha);
            }
        }
    };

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
                IslandMsg::Update(st) => {
                    cur_state = Some(st);
                    dirty = true;
                }
                IslandMsg::Visible(v) => {
                    visible = v;
                    if v {
                        if let Some(ref st) = cur_state {
                            render(hwnd, st, start_time.elapsed().as_secs_f64());
                        }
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
                        }
                    } else {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    }
                }
            }
        }

        if visible {
            if let Some(ref st) = cur_state {
                let animating = matches!(
                    st.companion.phase,
                    CompanionPhase::Processing | CompanionPhase::Received | CompanionPhase::Delivering
                );
                if dirty || (animating && last_tick.elapsed() >= Duration::from_millis(33)) {
                    render(hwnd, st, start_time.elapsed().as_secs_f64());
                    last_tick = Instant::now();
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        } else {
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}
