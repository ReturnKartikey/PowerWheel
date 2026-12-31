use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
}

impl Default for MonitorRect {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
        }
    }
}

pub fn cursor_physical_pos() -> (i32, i32) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            return (pt.x, pt.y);
        }
    }
    (640, 400)
}

pub fn monitor_at_point(x: i32, y: i32) -> MonitorRect {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

        let pt = POINT { x, y };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcMonitor;
            let scale = monitor_scale_factor(hmon).unwrap_or(1.0);
            return MonitorRect {
                x: r.left,
                y: r.top,
                width: (r.right - r.left).max(1),
                height: (r.bottom - r.top).max(1),
                scale,
            };
        }
        MonitorRect {
            x: 0,
            y: 0,
            width: GetSystemMetrics(SM_CXSCREEN).max(800),
            height: GetSystemMetrics(SM_CYSCREEN).max(600),
            scale: 1.0,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        MonitorRect::default()
    }
}

/// Calls `GetDpiForMonitor` dynamically via `shcore.dll`.
///
/// # Safety
/// `hmon` must be a valid `HMONITOR` handle returned by a Win32 monitor lookup API.
#[cfg(windows)]
unsafe fn monitor_scale_factor(hmon: windows::Win32::Graphics::Gdi::HMONITOR) -> Option<f64> {
    use windows::core::s;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::w;
    type GetDpiForMonitorFn =
        unsafe extern "system" fn(isize, i32, *mut u32, *mut u32) -> i32;
    let hmod = unsafe { LoadLibraryW(w!("shcore.dll")) }.ok()?;
    let proc = unsafe { GetProcAddress(hmod, s!("GetDpiForMonitor")) }?;
    // SAFETY: `GetDpiForMonitor` matches `GetDpiForMonitorFn`'s exact stdcall ABI on Windows 8.1+.
    let f: GetDpiForMonitorFn = unsafe { std::mem::transmute(proc) };
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    // MDT_EFFECTIVE_DPI = 0
    if unsafe { f(hmon.0 as isize, 0, &mut dpi_x, &mut dpi_y) } == 0 && dpi_x > 0 {
        Some((dpi_x as f64 / 96.0).clamp(0.75, 4.0))
    } else {
        None
    }
}

pub fn screen_summary() -> String {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        format!(
            "{}x{}",
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN)
        )
    }
    #[cfg(not(windows))]
    "unknown".to_string()
}

pub fn list_running_apps() -> Vec<(String, String)> {
    #[cfg(windows)]
    {
        use std::collections::BTreeMap;
        use windows::core::BOOL;
        use windows::Win32::Foundation::{HWND, LPARAM, MAX_PATH};
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
            IsWindowVisible,
        };

        let mut map: BTreeMap<String, String> = BTreeMap::new();
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
                    return true.into();
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid != 0
                    && let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                        let mut buf = [0u16; MAX_PATH as usize];
                        let mut len = buf.len() as u32;
                        if QueryFullProcessImageNameW(
                            handle,
                            PROCESS_NAME_WIN32,
                            windows::core::PWSTR(buf.as_mut_ptr()),
                            &mut len,
                        )
                        .is_ok()
                        {
                            let full = String::from_utf16_lossy(&buf[..len as usize]);
                            let exe_name = Path::new(&full)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            let lower = exe_name.to_lowercase();
                            if !lower.is_empty()
                                && !matches!(
                                    lower.as_str(),
                                    "explorer.exe"
                                        | "powerwheel-rs.exe"
                                        | "wheel.exe"
                                        | "applicationframehost.exe"
                                        | "textinputhost.exe"
                                )
                            {
                                let mut title_buf = [0u16; 128];
                                let tlen = GetWindowTextW(hwnd, &mut title_buf) as usize;
                                let title = String::from_utf16_lossy(&title_buf[..tlen]);
                                let display = title
                                    .rsplit(" - ")
                                    .next()
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(&exe_name)
                                    .to_string();
                                let map_ptr = &mut *(lparam.0 as *mut BTreeMap<String, String>);
                                map_ptr.entry(lower).or_insert(display);
                            }
                        }
                        let _ = windows::Win32::Foundation::CloseHandle(handle);
                    }
                true.into()
            }
        }
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut map as *mut _ as isize));
        }
        map.into_iter().collect()
    }
    #[cfg(not(windows))]
    vec![]
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Could not resolve exe path: {e}"))?;
    let exe_str = exe.to_string_lossy().to_string();
    let auto = auto_launch::AutoLaunchBuilder::new()
        .set_app_name("PowerWheelRS")
        .set_app_path(&exe_str)
        .set_args(&["--background"])
        .build()
        .map_err(|e| format!("Auto-launch config failed: {e}"))?;
    if enabled {
        auto.enable()
            .map_err(|e| format!("Failed enabling auto-start: {e}"))?;
    } else if auto.is_enabled().unwrap_or(false) {
        auto.disable()
            .map_err(|e| format!("Failed disabling auto-start: {e}"))?;
    }
    Ok(())
}

pub fn system_prefers_dark() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let mut val: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        if RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut std::ffi::c_void),
            Some(&mut size),
        )
        .is_ok()
        {
            return val == 0;
        }
    }
    true
}

#[cfg(windows)]
pub fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Blits a premultiplied BGRA byte slice (width x height) to a layered HWND via UpdateLayeredWindow.
///
/// # Safety
/// `hwnd` must be a valid live `WS_EX_LAYERED` window handle owned by the current process.
#[cfg(windows)]
pub unsafe fn blit_layered_window(
    hwnd: windows::Win32::Foundation::HWND,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    bgra_premul: &[u8],
    global_alpha: u8,
) {
    use windows::Win32::Foundation::{POINT, SIZE};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        BLENDFUNCTION, DIB_RGB_COLORS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

    if width <= 0 || height <= 0 || bgra_premul.len() < (width as usize * height as usize * 4) {
        return;
    }

    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.0.is_null() {
            return;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.0.is_null() {
            ReleaseDC(None, hdc_screen);
            return;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        if let Ok(hbmp) = CreateDIBSection(Some(hdc_mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(
                    bgra_premul.as_ptr(),
                    bits as *mut u8,
                    (width as usize) * (height as usize) * 4,
                );
                let old = SelectObject(hdc_mem, hbmp.into());
                let dst_pt = POINT { x, y };
                let size = SIZE {
                    cx: width,
                    cy: height,
                };
                let src_pt = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: global_alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    hwnd,
                    Some(hdc_screen),
                    Some(&dst_pt),
                    Some(&size),
                    Some(hdc_mem),
                    Some(&src_pt),
                    windows::Win32::Foundation::COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                SelectObject(hdc_mem, old);
            }
            let _ = DeleteObject(hbmp.into());
        }

        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
    }
}

/// Loads crisp multi-size HICONs from bundled `assets/icon.ico` and applies them
/// via `WM_SETICON` to the main window so Windows 11 Taskbar & Alt+Tab preserve
/// full per-pixel alpha transparency instead of filling corners with accent color.
#[cfg(windows)]
pub fn apply_native_window_icon_by_title(window_title: &str) {
    let title_owned = window_title.to_string();
    std::thread::Builder::new()
        .name("powerwheel-icon".into())
        .spawn(move || {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{
                CreateIconFromResourceEx, FindWindowW, LookupIconIdFromDirectoryEx, SendMessageW,
                ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR, WM_SETICON,
            };

            let ico = include_bytes!("../../assets/icon.ico");
            let title_w = wide_null(&title_owned);

            let mut hwnd = windows::Win32::Foundation::HWND::default();
            for _ in 0..30 {
                unsafe {
                    if let Ok(h) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr()))
                        && !h.0.is_null() {
                            hwnd = h;
                            break;
                        }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if hwnd.0.is_null() {
                return;
            }

            let load_icon = |sz: i32| -> isize {
                if ico.len() < 22 {
                    return 0;
                }
                let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
                let mut best_off = 0usize;
                let mut best_len = 0usize;
                let mut best_diff = i32::MAX;
                for i in 0..count {
                    let base = 6 + i * 16;
                    if base + 16 > ico.len() {
                        break;
                    }
                    let w = if ico[base] == 0 { 256 } else { ico[base] as i32 };
                    let len = u32::from_le_bytes([
                        ico[base + 8],
                        ico[base + 9],
                        ico[base + 10],
                        ico[base + 11],
                    ]) as usize;
                    let off = u32::from_le_bytes([
                        ico[base + 12],
                        ico[base + 13],
                        ico[base + 14],
                        ico[base + 15],
                    ]) as usize;
                    let diff = (w - sz).abs();
                    if off + len <= ico.len() && diff < best_diff {
                        best_diff = diff;
                        best_off = off;
                        best_len = len;
                    }
                }
                let _ = LookupIconIdFromDirectoryEx;
                if best_len == 0 {
                    return 0;
                }
                unsafe {
                    CreateIconFromResourceEx(
                        &ico[best_off..best_off + best_len],
                        true,
                        0x0003_0000,
                        sz,
                        sz,
                        LR_DEFAULTCOLOR,
                    )
                    .map(|h| h.0 as isize)
                    .unwrap_or(0)
                }
            };

            let big = load_icon(48);
            let small = load_icon(24);
            unsafe {
                if big != 0 {
                    let _ = SendMessageW(
                        hwnd,
                        WM_SETICON,
                        Some(WPARAM(ICON_BIG as usize)),
                        Some(LPARAM(big)),
                    );
                }
                if small != 0 {
                    let _ = SendMessageW(
                        hwnd,
                        WM_SETICON,
                        Some(WPARAM(ICON_SMALL as usize)),
                        Some(LPARAM(small)),
                    );
                }

                // Enable native Windows 11 rounded corners (DWMWCP_ROUND), drop shadow,
                // immersive dark mode, and crisp 1px border matching --ot-card-border.
                use windows::Win32::Graphics::Dwm::{
                    DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_BORDER_COLOR,
                    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
                };
                let pref: i32 = DWMWCP_ROUND.0;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &pref as *const i32 as *const std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
                let is_dark = if system_prefers_dark() { 1i32 } else { 0i32 };
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &is_dark as *const i32 as *const std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
                // COLORREF is 0x00BBGGRR: dark #2c2b27 -> 0x00272b2c, light #d6d3cb -> 0x00cbd3d6
                let border_color: u32 = if is_dark != 0 { 0x0027_2B2C } else { 0x00CB_D3D6 };
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_BORDER_COLOR,
                    &border_color as *const u32 as *const std::ffi::c_void,
                    std::mem::size_of::<u32>() as u32,
                );

                // Replace default white Win32 class background brush with matte window bg
                // so newly opened secondary viewports never flash white before wgpu renders.
                use windows::Win32::Graphics::Gdi::CreateSolidBrush;
                use windows::Win32::UI::WindowsAndMessaging::{SetClassLongPtrW, GCLP_HBRBACKGROUND};
                let bg_ref = windows::Win32::Foundation::COLORREF(if is_dark != 0 {
                    0x0011_1212
                } else {
                    0x00F0_F3F4
                });
                let brush = CreateSolidBrush(bg_ref);
                if !brush.0.is_null() {
                    SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush.0 as isize);
                }
            }
        })
        .ok();
}

#[cfg(not(windows))]
pub fn apply_native_window_icon_by_title(_window_title: &str) {}
