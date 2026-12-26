# PowerWheel RS (100% Pure Rust Edition)

A completely standalone, 100% pure-Rust rewrite of PowerWheel for Windows 10/11 — **zero WebView2, zero Tauri, zero Node.js, zero JavaScript, zero HTML/CSS**.

## Stack (Latest Stable — Dec 2026)

- **Rust 1.100.1** (Edition **2024**)
- **UI & GPU Rendering**: `eframe 0.38.1` + `egui 0.38.1` + `wgpu 30.0.2` (DirectX 12 / Vulkan multi-viewport native windows)
- **Liquid-Glass Radial Drag Wheel & Citrus Companion Progress Island**: Pure-Rust Win32 per-pixel alpha layered windows (`UpdateLayeredWindow`) rendered via `resvg 0.51.0` SVG + native system fonts (`Segoe UI Variable` / `Segoe UI`)
- **PDF Engine & Pure-Rust PDF Editor**: `hayro 0.10.0` rasterizer + `lopdf 0.48.0` direct content-stream annotation writer (Pen, Highlighter, Rectangle, Redact, Text, Sticky Note — zero PDF.js!)
- **Desktop Integration**: `tray-icon 0.29.0`, `rfd 0.18.0`, `rodio 0.23.0` (MP3 hover sound), `auto-launch 0.6.1`, `open 5.4.5`, `windows 0.101.0` (Shell COM Explorer selection, Jump List, HKCU context menu, Recycle Bin, DWM accent color, single-instance named-pipe IPC)
- **Engines**: `image 0.25.10`, `zip 9.10.1`, `sevenz-rust 0.6`, `tar 0.4`, `flate2 1.1`, `pulldown-cmark 0.13`, `little_exif 0.6.23`, `kamadak-exif 0.6.2`, `tokio 1.55.0`, `reqwest 0.13.5` + local FFmpeg detection & one-click installer

## Isolation

Settings, diagnostics, single-instance mutex/pipe, and optional Explorer context menu entries are isolated from the original PowerWheel app:

- Config: `%APPDATA%\PowerWheelRS\settings.json`
- Diagnostics: `%TEMP%\PowerWheelRS-Diagnostics\`
- Explorer context menu: `false` by default (`HKCU\Software\Classes\*\shell\PowerWheelRS`)
- FFmpeg: automatically reuses `PATH` or `%LOCALAPPDATA%\Wheel\bin\ffmpeg.exe` when already installed

## Build & Run

```powershell
# Run release binary
.\target\release\powerwheel-rs.exe

# Or rebuild / test
cargo test
cargo build --release
```

## CLI Flags

- `--batch [paths...]` — Open Batch Drop workspace
- `--settings [--tab general|appearance|conversion|about]` — Open Settings window
- `--wheel-convert <paths...>` — Pop up Convert Radial Wheel at cursor
- `--wheel-tools <paths...>` — Pop up Tools Radial Wheel at cursor
- `--background` — Start silently in the system tray
