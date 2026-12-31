use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn diagnostics_dir() -> PathBuf {
    std::env::temp_dir().join("Wheel-Diagnostics")
}

pub fn log_file_path() -> PathBuf {
    diagnostics_dir().join("debug.log")
}

pub fn report_file_path() -> PathBuf {
    diagnostics_dir().join("system-report.txt")
}

fn format_utc_timestamp() -> String {
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = dur.as_secs() as i64;
    let millis = dur.subsec_millis();
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let hh = secs_of_day / 3600;
    let mm = (secs_of_day % 3600) / 60;
    let ss = secs_of_day % 60;

    // Howard Hinnant civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{millis:03}Z")
}

pub fn log_with_level(level: &str, area: &str, message: &str) {
    if std::env::var("WHEEL_DISABLE_LOGS").ok().as_deref() == Some("1") {
        return;
    }
    let _guard = LOG_LOCK.lock().ok();
    let file = log_file_path();
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(meta) = fs::metadata(&file)
        && meta.len() > 2_000_000 {
            let prev = diagnostics_dir().join("debug.prev.log");
            let _ = fs::remove_file(&prev);
            let _ = fs::rename(&file, &prev);
        }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&file) {
        let ts = format_utc_timestamp();
        let cleaned: String = message
            .chars()
            .take(4000)
            .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
            .collect();
        let _ = writeln!(f, "[{ts}] [{level}] [{area}] {cleaned}");
    }
}

pub fn log(message: &str) {
    log_with_level("INFO", "app", message);
}

pub fn log_info(area: &str, message: &str) {
    log_with_level("INFO", area, message);
}

pub fn log_warn(area: &str, message: &str) {
    log_with_level("WARN", area, message);
}

pub fn log_error(area: &str, message: &str) {
    log_with_level("ERROR", area, message);
}

fn redact_user_path(raw: &str) -> String {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let trimmed = profile.trim_end_matches(['\\', '/']);
        if !trimmed.is_empty() {
            if let Some(rest) = raw
                .get(..trimmed.len())
                .filter(|p| p.eq_ignore_ascii_case(trimmed))
                .and_then(|_| raw.get(trimmed.len()..))
            {
                return format!("%USERPROFILE%{rest}");
            }
            // Also catch inside log lines (case-insensitive search)
            let lower_raw = raw.to_ascii_lowercase();
            let lower_prof = trimmed.to_ascii_lowercase();
            if lower_raw.contains(&lower_prof) {
                let mut result = String::with_capacity(raw.len());
                let mut idx = 0;
                while let Some(pos) = lower_raw[idx..].find(&lower_prof) {
                    let abs = idx + pos;
                    result.push_str(&raw[idx..abs]);
                    result.push_str("%USERPROFILE%");
                    idx = abs + trimmed.len();
                }
                result.push_str(&raw[idx..]);
                return result;
            }
        }
    }
    raw.to_string()
}

#[cfg(windows)]
fn read_windows_version_summary() -> Option<String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

    let read_sz = |name: PCWSTR| -> Option<String> {
        let mut buf = [0u16; 128];
        let mut bytes = (buf.len() * std::mem::size_of::<u16>()) as u32;
        let ok = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
                name,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut std::ffi::c_void),
                Some(&mut bytes),
            )
        }
        .is_ok();
        if !ok {
            return None;
        }
        let len = (bytes as usize / 2).min(buf.len());
        let end = buf[..len].iter().position(|&c| c == 0).unwrap_or(len);
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    };

    let product = read_sz(w!("ProductName")).unwrap_or_else(|| "Windows".into());
    let display = read_sz(w!("DisplayVersion"));
    let build = read_sz(w!("CurrentBuildNumber"));
    let mut parts = vec![product];
    if let Some(d) = display {
        parts.push(d);
    }
    if let Some(b) = build {
        parts.push(format!("(Build {b})"));
    }
    Some(parts.join(" "))
}

#[cfg(not(windows))]
fn read_windows_version_summary() -> Option<String> {
    None
}

pub fn write_diagnostic_report(
    app_version: &str,
    settings: &crate::settings::AppSettings,
    last_update: Option<&UpdateCheckResult>,
) -> PathBuf {
    let dir = diagnostics_dir();
    let _ = fs::create_dir_all(&dir);
    let ff = crate::engines::ffmpeg::check_health(&settings.ffmpeg_path);
    let hw_encoders: Vec<&str> = ["h264_nvenc", "h264_qsv", "h264_amf", "hevc_nvenc"]
        .into_iter()
        .filter(|e| ff.encoders.iter().any(|x| x == e))
        .collect();
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let batch_workers = cpu_cores.clamp(2, 4);

    let mut out = String::new();
    out.push_str("=== PowerWheel Diagnostics Report ===\n");
    out.push_str(&format!("Generated UTC : {}\n", format_utc_timestamp()));
    out.push_str(&format!("App Version   : {}\n", app_version));
    out.push_str(&format!(
        "OS / Arch     : {} / {}\n",
        read_windows_version_summary().unwrap_or_else(|| std::env::consts::OS.to_string()),
        std::env::consts::ARCH
    ));
    out.push_str(&format!(
        "CPU / Workers : {} logical cores (batch pool: {})\n",
        cpu_cores, batch_workers
    ));
    if let Ok(exe) = std::env::current_exe() {
        out.push_str(&format!("Executable    : {}\n", redact_user_path(&exe.to_string_lossy())));
    }
    out.push_str(&format!(
        "Config File   : {}\n",
        redact_user_path(&crate::settings::AppSettings::config_path().to_string_lossy())
    ));

    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CMONITORS, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
            SM_CYVIRTUALSCREEN,
        };
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let monitors = unsafe { GetSystemMetrics(SM_CMONITORS) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        out.push_str(&format!(
            "Display       : {}x{} primary | {} monitor(s) | {}x{} virtual\n",
            sw, sh, monitors, vw, vh
        ));
    }

    out.push_str("\n--- Settings Summary ---\n");
    out.push_str(&format!("Output Location  : {:?}\n", settings.output_location));
    out.push_str(&format!("Reveal Explorer  : {}\n", settings.reveal_in_explorer));
    out.push_str(&format!(
        "Delete Original  : {}\n",
        settings.delete_original_after_conversion
    ));
    out.push_str(&format!("Launch at Login  : {}\n", settings.launch_at_login));
    out.push_str(&format!("Start Minimized  : {}\n", settings.start_minimized_to_tray));
    out.push_str(&format!("Close to Tray    : {}\n", settings.minimize_to_tray_on_close));
    out.push_str(&format!(
        "Auto Check Update: {} (Channel: {:?})\n",
        settings.auto_check_updates, settings.update_channel
    ));
    out.push_str(&format!(
        "Drag / Explorer  : DragWheels={} | ContextMenu={} | ExcludedApps={}\n",
        settings.enable_drag_wheels,
        settings.explorer_context_menu,
        settings.excluded_applications.len()
    ));
    out.push_str(&format!(
        "Wheel Custom     : Hidden(fmt={}, tool={}) | Pinned(fmt={}, tool={})\n",
        settings.hidden_wheel_formats.len(),
        settings.hidden_wheel_tools.len(),
        settings.pinned_wheel_formats.len(),
        settings.pinned_wheel_tools.len()
    ));
    out.push_str(&format!(
        "Appearance       : {:?}, AccentSync: {}, HUD: {} ({:?}, {:?}), Wheel: {:?} ({}px, hints={}, sound={}), ReduceMotion: {}\n",
        settings.appearance_mode,
        settings.sync_windows_accent,
        settings.show_progress_island,
        settings.progress_style,
        settings.notch_surface,
        settings.wheel_style,
        settings.wheel_size,
        settings.show_wheel_hints,
        settings.wheel_hover_sound,
        settings.reduce_motion
    ));
    out.push_str(&format!(
        "Formats / Encoding: JPEG {}%, Preset {:?}, Resize {}, EXIF {}, PDF {} DPI, HWAccel {:?}\n",
        (settings.jpeg_quality * 100.0).round() as u32,
        settings.compression_preset,
        settings.compression_resize_long_edge,
        settings.preserve_metadata,
        settings.pdf_compression_dpi,
        settings.hw_accel
    ));

    out.push_str("\n--- FFmpeg Engine ---\n");
    out.push_str(&format!("Status        : {}\n", ff.status));
    out.push_str(&format!("Version       : {}\n", ff.version.as_deref().unwrap_or("none")));
    out.push_str(&format!(
        "Path          : {}\n",
        ff.path
            .as_deref()
            .map(redact_user_path)
            .unwrap_or_else(|| "unresolved".into())
    ));
    out.push_str(&format!("Encoders      : {} total\n", ff.encoders.len()));
    out.push_str(&format!(
        "HW Encoders   : {}\n",
        if hw_encoders.is_empty() { "none detected".to_string() } else { hw_encoders.join(", ") }
    ));
    if let Some(reason) = ff.reason.as_deref() {
        out.push_str(&format!("Failure Reason: {reason}\n"));
    }

    out.push_str("\n--- Updater ---\n");
    if let Some(u) = last_update {
        out.push_str(&format!(
            "Checked: {} | Latest: {} | UpdateAvailable: {} | Error: {}\n",
            u.checked,
            u.latest_version.as_deref().unwrap_or("none"),
            u.update_available,
            u.error.as_deref().unwrap_or("none")
        ));
    } else {
        out.push_str("No update check cached in this session yet.\n");
    }

    out.push_str("\n--- Recent debug.log Tail (last 120 lines) ---\n");
    if let Ok(log_txt) = fs::read_to_string(log_file_path()) {
        let lines: Vec<&str> = log_txt.lines().collect();
        let err_count = lines.iter().filter(|l| l.contains("[ERROR]")).count();
        let warn_count = lines.iter().filter(|l| l.contains("[WARN]")).count();
        out.push_str(&format!(
            "Log Totals    : {} lines ({} errors, {} warnings)\n",
            lines.len(),
            err_count,
            warn_count
        ));
        let start = lines.len().saturating_sub(120);
        for line in &lines[start..] {
            out.push_str(&redact_user_path(line));
            out.push('\n');
        }
    } else {
        out.push_str("(debug.log not created yet)\n");
    }

    let report_path = report_file_path();
    let _ = fs::write(&report_path, out);
    report_path
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub checked: bool,
    pub error: Option<String>,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub release_notes: Option<String>,
    pub checked_at_ms: Option<u64>,
}

fn now_millis() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    html_url: String,
    body: Option<String>,
    assets: Option<Vec<GitHubAsset>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SemverKey {
    major: u64,
    minor: u64,
    patch: u64,
    is_stable: bool,
    pre_num: u64,
}

fn parse_semver(s: &str) -> Option<SemverKey> {
    let trimmed = s.trim().strip_prefix('v').unwrap_or(s.trim());
    let (core, pre_part) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (trimmed, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let pre_num = pre_part
        .and_then(|p| {
            p.split(['.', '-', '_'])
                .filter_map(|tok| tok.parse::<u64>().ok())
                .next_back()
        })
        .unwrap_or(0);
    Some(SemverKey {
        major: parts[0].parse().ok()?,
        minor: parts[1].parse().ok()?,
        patch: parts[2].parse().ok()?,
        is_stable: pre_part.is_none(),
        pre_num,
    })
}

fn is_release_newer(remote: Option<SemverKey>, local: Option<SemverKey>, channel_switch: bool) -> bool {
    match (remote, local) {
        (Some(r), Some(l)) => {
            // Never prompt to downgrade to an older version (e.g. 1.3.1 -> 1.3.1-beta).
            if r > l {
                true
            } else {
                channel_switch && r == l
            }
        }
        _ => false,
    }
}

fn is_v2_rust_asset_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("powerwheel-rs") || n.starts_with("powerwheelrs")
}

fn pick_windows_asset(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            !is_v2_rust_asset_name(&n) && (n.ends_with("-setup.exe") || n.ends_with("setup.exe"))
        })
        .or_else(|| {
            assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                !is_v2_rust_asset_name(&n) && n.ends_with(".msi")
            })
        })
        .or_else(|| {
            assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                !is_v2_rust_asset_name(&n) && n.contains("portable") && n.ends_with(".zip")
            })
        })
}

fn is_compatible_v1_release(release: &GitHubRelease) -> bool {
    if let Some(sem) = parse_semver(&release.tag_name)
        && sem.major >= 2
    {
        return false;
    }
    release
        .assets
        .as_deref()
        .and_then(pick_windows_asset)
        .is_some()
}

fn parse_sha256_text(text: &str, expected_filename: &str) -> Option<String> {
    let target = expected_filename.to_ascii_lowercase();
    let mut fallback: Option<String> = None;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(hex) = parts.next() else {
            continue;
        };
        if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let normalized = hex.to_ascii_uppercase();
            if let Some(name) = parts.next() {
                let clean_name = name.trim_start_matches('*').to_ascii_lowercase();
                if clean_name == target || clean_name.ends_with(&format!("/{target}")) {
                    return Some(normalized);
                }
            } else if fallback.is_none() {
                fallback = Some(normalized);
            }
        }
    }
    fallback
}

fn compute_file_sha256(path: &std::path::Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let mut file = File::open(path).map_err(|e| format!("Failed opening file for checksum: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Failed reading file for checksum: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02X}")).collect())
}

pub async fn check_updates(
    current_version: &str,
    channel: crate::settings::UpdateChannel,
) -> UpdateCheckResult {
    let repo_slug = option_env!("WHEEL_GITHUB_REPO").unwrap_or("ReturnKartikey/PowerWheel");
    let fallback_url = format!("https://github.com/{repo_slug}/releases");

    let empty_err = |msg: Option<String>, checked: bool| UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: None,
        update_available: false,
        checked,
        error: msg,
        release_url: fallback_url.clone(),
        download_url: None,
        asset_name: None,
        asset_size: None,
        release_notes: None,
        checked_at_ms: now_millis(),
    };

    if repo_slug.is_empty() {
        return empty_err(Some("No release repository configured in this build.".into()), false);
    }

    let endpoint = format!("https://api.github.com/repos/{repo_slug}/releases?per_page=15");
    let client = match reqwest::Client::builder()
        .user_agent("PowerWheel-Windows-UpdateChecker")
        .timeout(std::time::Duration::from_secs(12))
        .build()
    {
        Ok(c) => c,
        Err(e) => return empty_err(Some(format!("HTTP client error: {e}")), false),
    };

    let build_result = |release: GitHubRelease| -> UpdateCheckResult {
        let remote = parse_semver(&release.tag_name);
        let local = parse_semver(current_version);
        let installed_is_beta = current_version.contains('-');
        let target_is_beta = matches!(channel, crate::settings::UpdateChannel::Beta);
        let channel_switch = installed_is_beta != target_is_beta;
        let newer = is_release_newer(remote, local, channel_switch);
        let asset = release
            .assets
            .as_deref()
            .and_then(pick_windows_asset);
        let notes = release
            .body
            .as_deref()
            .map(|s| s.trim().chars().take(6000).collect::<String>())
            .filter(|s| !s.is_empty());
        let res = UpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: Some(release.tag_name),
            update_available: newer,
            checked: true,
            error: None,
            release_url: if release.html_url.is_empty() {
                fallback_url.clone()
            } else {
                release.html_url
            },
            download_url: asset.map(|a| a.browser_download_url.clone()),
            asset_name: asset.map(|a| a.name.clone()),
            asset_size: asset.map(|a| a.size),
            release_notes: notes,
            checked_at_ms: now_millis(),
        };
        log_info(
            "updater",
            &format!(
                "checked {:?} channel: current={} latest={} available={} asset={}",
                channel,
                res.current_version,
                res.latest_version.as_deref().unwrap_or("none"),
                res.update_available,
                res.asset_name.as_deref().unwrap_or("none")
            ),
        );
        res
    };

    match client
        .get(&endpoint)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            match channel {
                crate::settings::UpdateChannel::Stable => {
                    if let Ok(releases) = resp.json::<Vec<GitHubRelease>>().await
                        && let Some(release) = releases
                            .into_iter()
                            .filter(|r| {
                                !r.draft
                                    && !r.prerelease
                                    && !r.tag_name.contains('-')
                                    && is_compatible_v1_release(r)
                            })
                            .max_by_key(|r| parse_semver(&r.tag_name))
                        {
                            return build_result(release);
                        }
                }
                crate::settings::UpdateChannel::Beta => {
                    if let Ok(releases) = resp.json::<Vec<GitHubRelease>>().await
                        && let Some(release) = releases
                            .into_iter()
                            .filter(|r| !r.draft && is_compatible_v1_release(r))
                            .max_by_key(|r| parse_semver(&r.tag_name))
                        {
                            return build_result(release);
                        }
                }
            }
            empty_err(None, true)
        }
        Ok(resp) if resp.status().as_u16() == 404 => {
            log_warn("updater", "GitHub releases endpoint returned 404 (no published releases yet)");
            empty_err(Some("No published GitHub releases found yet.".into()), true)
        }
        Ok(resp) => {
            let code = resp.status().as_u16();
            log_warn("updater", &format!("GitHub releases returned HTTP {code}"));
            empty_err(Some(format!("Release check returned HTTP {code}.")), false)
        }
        Err(e) => {
            log_warn("updater", &format!("update check network error: {e}"));
            empty_err(Some("Unable to reach GitHub update server.".into()), false)
        }
    }
}

fn is_allowed_update_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://github.com/")
        || lower.starts_with("https://objects.githubusercontent.com/")
        || lower.starts_with("https://release-assets.githubusercontent.com/")
}

fn sanitize_asset_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if cleaned.is_empty() {
        "Wheel_update-setup.exe".to_string()
    } else {
        cleaned
    }
}

pub async fn download_and_launch_update(
    download_url: &str,
    asset_name: &str,
    _current_exe: PathBuf,
    on_progress: impl Fn(f64, &str) + Send,
) -> Result<bool, String> {
    if !is_allowed_update_url(download_url) {
        log_error("updater", &format!("blocked untrusted update URL: {download_url}"));
        return Err("Refusing update download from untrusted host.".into());
    }
    log_info("updater", &format!("starting update download asset={asset_name}"));
    on_progress(0.03, "Connecting to GitHub release…");

    let client = reqwest::Client::builder()
        .user_agent("PowerWheel-Windows-Updater")
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| format!("Failed creating HTTP client: {e}"))?;

    let resp = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading update: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Update download failed (HTTP {}).", resp.status().as_u16()));
    }

    let total = resp.content_length().unwrap_or(0);
    let safe_name = sanitize_asset_filename(asset_name);
    let stage_dir = std::env::temp_dir().join("Wheel-Update");
    fs::create_dir_all(&stage_dir).map_err(|e| format!("Failed creating temp dir: {e}"))?;
    let dest_path = stage_dir.join(&safe_name);
    let part_path = stage_dir.join(format!("{safe_name}.part"));

    let mut file = File::create(&part_path).map_err(|e| format!("Failed creating update file: {e}"))?;
    let mut stream = resp.bytes_stream();
    let mut received: u64 = 0;

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Download interrupted: {e}"))?;
        file.write_all(&chunk)
            .map_err(|e| format!("Failed writing update installer: {e}"))?;
        received += chunk.len() as u64;
        if total > 0 {
            let pct = (received as f64 / total as f64).clamp(0.05, 0.96);
            on_progress(
                pct,
                &format!(
                    "Downloading {:.1} / {:.1} MB…",
                    received as f64 / (1024.0 * 1024.0),
                    total as f64 / (1024.0 * 1024.0)
                ),
            );
        } else {
            on_progress(
                0.5,
                &format!("Downloading {:.1} MB…", received as f64 / (1024.0 * 1024.0)),
            );
        }
    }
    file.flush().ok();
    drop(file);

    if received < 512 * 1024 {
        let _ = fs::remove_file(&part_path);
        return Err("Downloaded update package is unexpectedly small or incomplete.".into());
    }

    on_progress(0.97, "Verifying SHA-256 checksum…");
    let actual_sha = compute_file_sha256(&part_path).inspect_err(|_| {
        let _ = fs::remove_file(&part_path);
    })?;
    let checksum_url = format!("{download_url}.sha256");
    if is_allowed_update_url(&checksum_url) {
        match client.get(&checksum_url).send().await {
            Ok(cresp) if cresp.status().is_success() => {
                if let Ok(body) = cresp.text().await {
                    if let Some(expected_sha) = parse_sha256_text(&body, &safe_name) {
                        if actual_sha != expected_sha {
                            let _ = fs::remove_file(&part_path);
                            log_error(
                                "updater",
                                &format!(
                                    "SHA-256 mismatch for {safe_name}: expected={expected_sha} actual={actual_sha}"
                                ),
                            );
                            return Err("Update checksum verification failed (SHA-256 mismatch).".into());
                        }
                        log_info("updater", &format!("SHA-256 verified for {safe_name}: {actual_sha}"));
                    } else {
                        log_warn("updater", &format!("checksum file had no matching entry for {safe_name}"));
                    }
                }
            }
            Ok(cresp) if cresp.status().as_u16() == 404 => {
                log_warn(
                    "updater",
                    &format!("no companion .sha256 asset found for {safe_name}; computed={actual_sha}"),
                );
            }
            Ok(cresp) => {
                log_warn(
                    "updater",
                    &format!("checksum download returned HTTP {} for {safe_name}", cresp.status().as_u16()),
                );
            }
            Err(e) => {
                log_warn("updater", &format!("checksum fetch failed for {safe_name}: {e}"));
            }
        }
    }

    if dest_path.exists() {
        let _ = fs::remove_file(&dest_path);
    }
    fs::rename(&part_path, &dest_path).map_err(|e| format!("Failed finalizing update file: {e}"))?;
    on_progress(1.0, "Launching updater…");

    #[cfg(windows)]
    {
        let lower = safe_name.to_ascii_lowercase();
        let dest_str = dest_path.to_string_lossy().to_string();

        if lower.ends_with(".exe") || lower.ends_with(".msi") {
            use windows::core::PCWSTR;
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let wide: Vec<u16> = dest_str.encode_utf16().chain(std::iter::once(0)).collect();
            let res = unsafe {
                ShellExecuteW(
                    None,
                    windows::core::w!("open"),
                    PCWSTR(wide.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                )
            };
            if (res.0 as isize) <= 32 {
                return Err(format!(
                    "Failed launching installer (ShellExecuteW code {}).",
                    res.0 as isize
                ));
            }
            Ok(true)
        } else {
            let _ = crate::operations::file_actions::reveal_in_explorer(&[dest_path]);
            Ok(false)
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (dest_path, current_exe);
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> GitHubAsset {
        GitHubAsset {
            name: name.to_string(),
            browser_download_url: format!(
                "https://github.com/ReturnKartikey/PowerWheel/releases/download/v1.3.2/{name}"
            ),
            size: 10_000_000,
        }
    }

    #[test]
    fn rejects_v2_rust_assets_and_releases() {
        let v2_release = GitHubRelease {
            tag_name: "v2.0.0-beta.1".into(),
            html_url: "https://github.com/ReturnKartikey/PowerWheel/releases/tag/v2.0.0-beta.1".into(),
            draft: false,
            prerelease: true,
            body: None,
            assets: Some(vec![
                asset("powerwheel-rs-setup-v2.0.0-x64.exe"),
                asset("powerwheel-rs-setup-v2.0.0-x64.exe.sha256"),
            ]),
        };
        assert!(!is_compatible_v1_release(&v2_release));
        assert!(pick_windows_asset(v2_release.assets.as_deref().unwrap()).is_none());

        let v1_release = GitHubRelease {
            tag_name: "v1.3.2-beta.1".into(),
            html_url: "https://github.com/ReturnKartikey/PowerWheel/releases/tag/v1.3.2-beta.1".into(),
            draft: false,
            prerelease: true,
            body: None,
            assets: Some(vec![
                asset("powerwheel-rs-setup-v2.0.0-x64.exe"),
                asset("PowerWheel_1.3.2-x64-setup.exe"),
            ]),
        };
        assert!(is_compatible_v1_release(&v1_release));
        assert_eq!(
            pick_windows_asset(v1_release.assets.as_deref().unwrap())
                .unwrap()
                .name,
            "PowerWheel_1.3.2-x64-setup.exe"
        );
    }

    #[test]
    fn parses_sha256_files_and_validates_urls() {
        let hash = "44a9fa86ab7ada28ce93b696fc7dde8b5310cd6ac8f6fe9c893fe865d7272766";
        let text = format!("{hash}  PowerWheel_1.3.2-x64-setup.exe\n");
        assert_eq!(
            parse_sha256_text(&text, "PowerWheel_1.3.2-x64-setup.exe").as_deref(),
            Some("44A9FA86AB7ADA28CE93B696FC7DDE8B5310CD6AC8F6FE9C893FE865D7272766")
        );
        assert_eq!(
            parse_sha256_text(hash, "other.exe").as_deref(),
            Some("44A9FA86AB7ADA28CE93B696FC7DDE8B5310CD6AC8F6FE9C893FE865D7272766")
        );
        assert!(is_allowed_update_url("https://github.com/ReturnKartikey/PowerWheel/releases/download/v1.3.2/a.exe"));
        assert!(!is_allowed_update_url("http://evil.example/setup.exe"));
        assert!(!is_allowed_update_url("https://evil.example/setup.exe"));
    }

    #[test]
    fn parses_semver_ordering() {
        assert!(parse_semver("v1.3.2") > parse_semver("v1.3.1"));
        assert!(parse_semver("v1.3.2") > parse_semver("v1.3.2-beta.1"));
        assert!(parse_semver("v1.3.2-beta.2") > parse_semver("v1.3.2-beta.1"));
        assert!(parse_semver("v2.0.0-beta.1") > parse_semver("v1.3.1"));
    }

    #[test]
    fn never_prompts_downgrade_on_beta_channel_switch() {
        let stable_131 = parse_semver("1.3.1");
        let beta_131 = parse_semver("v1.3.1-beta");
        let beta_132 = parse_semver("v1.3.2-beta.1");
        // Regression: stable 1.3.1 checking Beta channel must NOT downgrade to v1.3.1-beta
        assert!(!is_release_newer(beta_131, stable_131, true));
        assert!(!is_release_newer(beta_131, stable_131, false));
        // Real newer beta IS offered
        assert!(is_release_newer(beta_132, stable_131, true));
        // Upgrading from beta to stable of the same version IS offered
        assert!(is_release_newer(stable_131, beta_131, true));
    }
}
