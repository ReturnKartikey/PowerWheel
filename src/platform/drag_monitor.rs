use crate::paths::MAX_BATCH_FILES;
use crate::platform::wheel_overlay::WheelController;
use crate::settings::{AppSettings, DragKeyBinding, DragTriggerMode};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock, RwLockReadGuard};

fn read_or_recover<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|e| e.into_inner())
}

#[cfg(windows)]
pub fn is_excluded_exe(exe_path_lower: &str, excluded: &BTreeMap<String, String>) -> bool {
    let fname = std::path::Path::new(exe_path_lower)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    excluded.keys().any(|k| {
        let kl = k.to_lowercase();
        kl == exe_path_lower || kl == fname
    })
}

/// Starts the Win32 global Explorer & Desktop drag/modifier monitor thread.
pub fn start_drag_monitor(settings: Arc<RwLock<AppSettings>>, wheel: WheelController) {
    #[cfg(windows)]
    std::thread::Builder::new()
        .name("powerwheel-drag-monitor".into())
        .spawn(move || {
            crate::updater::log_info("drag", "started Explorer/Desktop drag monitor thread");
            use std::time::{Duration, Instant};
            use windows::Win32::Foundation::{HWND, MAX_PATH, POINT};
            use windows::Win32::System::Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            };
            use windows::Win32::UI::Input::KeyboardAndMouse::{
                GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_MENU, VK_RBUTTON, VK_SHIFT,
            };
            use windows::Win32::UI::WindowsAndMessaging::{
                FindWindowExW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
                GetWindowThreadProcessId, SM_SWAPBUTTON,
            };

            let held = |vk: i32| -> bool { unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 } };

            let mut mouse_down = false;
            let mut handled = false;
            let mut press_in_explorer = false;
            let mut press_excluded = false;
            let mut press_hwnd: isize = 0;
            let mut press_is_desktop = false;
            let mut press_origin = POINT::default();
            let mut press_time = Instant::now();
            let mut cached_files: Option<Vec<String>> = None;
            let mut lookup_in_flight = false;
            let mut lookup_gen: u64 = 0;
            let mut prev_trigger_down = false;
            let mut latched_mode: Option<bool> = None;
            let mut pending_press_mode: Option<bool> = None;

            let mut cached_enabled = read_or_recover(&settings).enable_drag_wheels;
            let mut cached_trigger_mode = read_or_recover(&settings).drag_trigger_mode;
            let mut cached_hotkeys = read_or_recover(&settings).drag_hotkeys.clone();
            let mut cached_excluded = read_or_recover(&settings).excluded_applications.clone();

            let (sel_tx, sel_rx) = std::sync::mpsc::channel::<(u64, Vec<String>)>();

            loop {
                let sleep_ms = if wheel.is_visible() {
                    8
                } else if mouse_down {
                    16
                } else {
                    33
                };
                std::thread::sleep(Duration::from_millis(sleep_ms));

                while let Ok((resp_gen, found)) = sel_rx.try_recv() {
                    if resp_gen == lookup_gen {
                        lookup_in_flight = false;
                        cached_files = Some(found);
                    }
                }

                if let Ok(cfg) = settings.try_read() {
                    cached_enabled = cfg.enable_drag_wheels;
                    cached_trigger_mode = cfg.drag_trigger_mode;
                    cached_hotkeys = cfg.drag_hotkeys.clone();
                    cached_excluded = cfg.excluded_applications.clone();
                }

                if !cached_enabled {
                    if wheel.is_visible() && !wheel.is_interactive() {
                        wheel.hide();
                    }
                    mouse_down = false;
                    continue;
                }

                let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
                let primary_btn = if swapped {
                    VK_RBUTTON.0 as i32
                } else {
                    VK_LBUTTON.0 as i32
                };
                let btn_pressed = held(primary_btn);

                if !btn_pressed {
                    if mouse_down {
                        mouse_down = false;
                        handled = false;
                        cached_files = None;
                        lookup_in_flight = false;
                        prev_trigger_down = false;
                        latched_mode = None;
                        pending_press_mode = None;
                        lookup_gen = lookup_gen.wrapping_add(1);
                        if wheel.is_visible() && !wheel.is_interactive() {
                            let wheel_clone = wheel.clone();
                            let expected_gen = wheel.present_generation();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(140));
                                wheel_clone.commit_or_hide_after_release(expected_gen);
                            });
                        }
                    }
                    continue;
                }

                if !mouse_down {
                    mouse_down = true;
                    handled = false;
                    cached_files = None;
                    lookup_in_flight = false;
                    prev_trigger_down = false;
                    latched_mode = None;
                    pending_press_mode = None;
                    lookup_gen = lookup_gen.wrapping_add(1);
                    press_time = Instant::now();
                    unsafe {
                        let _ = GetCursorPos(&mut press_origin);
                    }
                    let fg = unsafe { GetForegroundWindow() };
                    press_hwnd = fg.0 as isize;
                    let mut cls_buf = [0u16; 256];
                    let cls_len = unsafe { GetClassNameW(fg, &mut cls_buf) } as usize;
                    let cls_name = String::from_utf16_lossy(&cls_buf[..cls_len]);
                    let has_defview = unsafe {
                        FindWindowExW(Some(fg), None, windows::core::w!("SHELLDLL_DefView"), None)
                            .map(|h| !h.0.is_null())
                            .unwrap_or(false)
                    };
                    press_is_desktop =
                        cls_name == "Progman" || (cls_name == "WorkerW" && has_defview);
                    press_in_explorer = press_is_desktop
                        || matches!(cls_name.as_str(), "CabinetWClass" | "ExploreWClass");

                    let mut pid = 0u32;
                    unsafe {
                        GetWindowThreadProcessId(fg, Some(&mut pid));
                    }
                    press_excluded = false;
                    if pid != 0 && !cached_excluded.is_empty()
                        && let Ok(proc_handle) =
                            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
                        {
                            let mut exe_buf = [0u16; MAX_PATH as usize];
                            let mut len = exe_buf.len() as u32;
                            if unsafe {
                                QueryFullProcessImageNameW(
                                    proc_handle,
                                    PROCESS_NAME_WIN32,
                                    windows::core::PWSTR(exe_buf.as_mut_ptr()),
                                    &mut len,
                                )
                            }
                            .is_ok()
                            {
                                let exe_lower = String::from_utf16_lossy(&exe_buf[..len as usize])
                                    .to_lowercase();
                                press_excluded = is_excluded_exe(&exe_lower, &cached_excluded);
                            }
                            let _ = unsafe { windows::Win32::Foundation::CloseHandle(proc_handle) };
                        }
                }

                if press_excluded || handled {
                    continue;
                }

                if held(VK_ESCAPE.0 as i32) {
                    handled = true;
                    pending_press_mode = None;
                    if wheel.is_visible() && !wheel.is_interactive() {
                        wheel.hide();
                        latched_mode = None;
                    }
                    continue;
                }

                let shift = held(VK_SHIFT.0 as i32);
                let ctrl = held(VK_CONTROL.0 as i32);
                let alt = held(VK_MENU.0 as i32);

                let score_binding = |b: &DragKeyBinding| -> Option<u8> {
                    if !b.has_any_trigger() {
                        return None;
                    }
                    if b.ctrl && !ctrl || b.shift && !shift || b.alt && !alt {
                        return None;
                    }
                    if let Some(vk) = b.vk
                        && !held(vk as i32) {
                            return None;
                        }
                    let exact_bonus = if b.ctrl == ctrl && b.shift == shift && b.alt == alt {
                        10
                    } else {
                        0
                    };
                    Some(exact_bonus + b.specificity())
                };

                let mut matched_mode: Option<bool> = None;
                let mut best_score: u8 = 0;
                for (binding, adv) in [
                    (&cached_hotkeys.convert, false),
                    (&cached_hotkeys.tools, true),
                ] {
                    if let Some(sc) = score_binding(binding)
                        && sc > best_score {
                            best_score = sc;
                            matched_mode = Some(adv);
                        }
                }

                let advanced_mode = matched_mode.unwrap_or(false);
                let any_trigger = matched_mode.is_some();

                let mut cur = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut cur);
                }
                let dist = (((cur.x - press_origin.x).pow(2) + (cur.y - press_origin.y).pow(2))
                    as f64)
                    .sqrt();

                if wheel.is_visible() && !wheel.is_interactive() {
                    let was_down = prev_trigger_down;
                    prev_trigger_down = any_trigger;
                    match cached_trigger_mode {
                        DragTriggerMode::Hold => {
                            if !any_trigger {
                                wheel.hide();
                                latched_mode = None;
                                continue;
                            }
                            latched_mode = matched_mode;
                            wheel.update_modes(advanced_mode);
                            wheel.update_hover_screen_physical(cur.x, cur.y);
                        }
                        DragTriggerMode::Press => {
                            if any_trigger {
                                if !was_down && matched_mode == latched_mode {
                                    wheel.hide();
                                    latched_mode = None;
                                    continue;
                                }
                                if matched_mode != latched_mode {
                                    latched_mode = matched_mode;
                                    wheel.update_modes(advanced_mode);
                                }
                            }
                            wheel.update_hover_screen_physical(cur.x, cur.y);
                        }
                    }
                    continue;
                }

                let wants_open = if cached_trigger_mode == DragTriggerMode::Press {
                    if any_trigger {
                        pending_press_mode = matched_mode;
                    }
                    pending_press_mode
                } else {
                    pending_press_mode = None;
                    matched_mode
                };

                if press_in_explorer
                    && wants_open.is_some()
                    && dist >= 22.0
                    && press_time.elapsed() >= Duration::from_millis(160)
                {
                    if cached_files.is_none() && !lookup_in_flight {
                        lookup_in_flight = true;
                        let tx = sel_tx.clone();
                        let hwnd_val = press_hwnd;
                        let is_desk = press_is_desktop;
                        let my_gen = lookup_gen;
                        std::thread::spawn(move || {
                            let paths = query_explorer_selection(HWND(hwnd_val as *mut _), is_desk);
                            let _ = tx.send((my_gen, paths));
                        });
                    }

                    if let Some(ref files) = cached_files
                        && !files.is_empty() {
                            let open_mode = wants_open.unwrap_or(false);
                            latched_mode = Some(open_mode);
                            pending_press_mode = None;
                            wheel.present_drag(files.clone(), cur.x, cur.y, open_mode);
                        }
                }
                prev_trigger_down = any_trigger;
            }
        })
        .ok();
}

#[cfg(windows)]
fn query_explorer_selection(
    hwnd: windows::Win32::Foundation::HWND,
    is_desktop: bool,
) -> Vec<String> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IServiceProvider, CLSCTX_LOCAL_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        IShellBrowser, IShellWindows, ShellWindows, SVGIO_SELECTION, SWC_DESKTOP, SWFO_NEEDDISPATCH,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> Option<Vec<String>> {
            let sw: IShellWindows =
                CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
            if is_desktop {
                let mut hwnd_out = 0i32;
                let loc = windows::Win32::System::Variant::VARIANT::from(0i32);
                let root = windows::Win32::System::Variant::VARIANT::default();
                let disp = sw
                    .FindWindowSW(
                        &loc,
                        &root,
                        SWC_DESKTOP,
                        &mut hwnd_out,
                        SWFO_NEEDDISPATCH,
                    )
                    .ok()?;
                let sp: IServiceProvider = windows::core::Interface::cast(&disp).ok()?;
                let browser: IShellBrowser = sp
                    .QueryService(&windows::Win32::UI::Shell::SID_STopLevelBrowser)
                    .ok()?;
                let view = browser.QueryActiveShellView().ok()?;
                let items: windows::Win32::UI::Shell::IShellItemArray =
                    view.GetItemObject(SVGIO_SELECTION).ok()?;
                return extract_shell_item_array(&items);
            }

            let count = sw.Count().ok()?;
            let mut fallback_items: Option<Vec<String>> = None;
            for i in 0..count {
                let idx = windows::Win32::System::Variant::VARIANT::from(i);
                let Ok(disp) = sw.Item(&idx) else { continue };
                let Ok(sp): Result<IServiceProvider, _> = windows::core::Interface::cast(&disp)
                else {
                    continue;
                };
                let Ok(browser): Result<IShellBrowser, _> =
                    sp.QueryService(&windows::Win32::UI::Shell::SID_STopLevelBrowser)
                else {
                    continue;
                };
                let Ok(win_hwnd) = browser.GetWindow() else {
                    continue;
                };
                let parent_match = win_hwnd == hwnd
                    || windows::Win32::UI::WindowsAndMessaging::GetAncestor(
                        win_hwnd,
                        windows::Win32::UI::WindowsAndMessaging::GA_ROOT,
                    ) == hwnd;
                if parent_match {
                    let Ok(view) = browser.QueryActiveShellView() else {
                        continue;
                    };
                    let Ok(items): Result<windows::Win32::UI::Shell::IShellItemArray, _> =
                        view.GetItemObject(SVGIO_SELECTION)
                    else {
                        continue;
                    };
                    let extracted = extract_shell_item_array(&items);
                    let tab_visible =
                        windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(win_hwnd)
                            .as_bool()
                            && view
                                .GetWindow()
                                .map(|vh| {
                                    windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(vh)
                                        .as_bool()
                                })
                                .unwrap_or(true);
                    if tab_visible {
                        return extracted;
                    }
                    if fallback_items.is_none() {
                        fallback_items = extracted;
                    }
                }
            }
            fallback_items
        })();
        CoUninitialize();
        result.unwrap_or_default()
    }
}

#[cfg(windows)]
unsafe fn extract_shell_item_array(
    items: &windows::Win32::UI::Shell::IShellItemArray,
) -> Option<Vec<String>> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::SIGDN_FILESYSPATH;
    unsafe {
        let count = items.GetCount().ok()?;
        let mut out = Vec::new();
        for i in 0..count.min(MAX_BATCH_FILES as u32) {
            let Ok(item) = items.GetItemAt(i) else { continue };
            let Ok(pwstr) = item.GetDisplayName(SIGDN_FILESYSPATH) else {
                continue;
            };
            let path_str = pwstr.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pwstr.0 as _));
            let p = PathBuf::from(&path_str);
            if p.is_file() {
                out.push(path_str);
            }
        }
        Some(out)
    }
}
