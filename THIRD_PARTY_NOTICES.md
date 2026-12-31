# Third-party notices

**PowerWheel RS** for Windows is distributed under **GPL-3.0-only** (`LICENSE`).

## PowerWheel v1 & Satsuma

- Based on PowerWheel (`v1-tauri`, GPL-3.0-only) and Satsuma (https://github.com/plyght/satsuma, revision `6cb76b78e1932bcdb297be73454ed75d09c252cc`, Copyright (c) 2026 plyght, MIT License).
- Original MIT rights and attribution for core conversion, compressor, metadata, and media/PDF tool workflows are preserved.

## Open-Source Rust Crates

- **UI & GPU rendering**: `eframe`, `egui` (MIT / Apache-2.0), `wgpu` (MIT / Apache-2.0)
- **Native Windows shell**: `windows` (MIT / Apache-2.0), `tray-icon` (MIT / Apache-2.0), `rfd` (MIT), `open` (MIT), `auto-launch` (MIT), `rodio` (MIT / Apache-2.0)
- **Image, vector & PDF engines**: `image` (MIT / Apache-2.0), `resvg` / `usvg` / `tiny-skia` (MPL-2.0 / MIT / Apache-2.0), `hayro` (Apache-2.0 / MIT), `lopdf` (MIT), `pdf-extract` (MIT), `little_exif` / `kamadak-exif` (MIT / BSD), `ab_glyph` (Apache-2.0)
- **Archives, XML & Markdown**: `zip` (MIT), `quick-xml` (MIT), `flate2` (MIT / Apache-2.0), `tar` (MIT / Apache-2.0), `sevenz-rust` (Apache-2.0), `pulldown-cmark` (MIT)
- **Async, HTTP & crypto**: `tokio` (MIT), `reqwest` / `futures-util` / `serde` / `serde_json` / `uuid` / `sha2` / `base64` (MIT / Apache-2.0)

## Icons & Fonts

- **Lucide Icons v1.89.0** (`src/ui/lucide_data.rs`): ISC License, Copyright (c) Lucide Contributors.
- **Inter** (`assets/fonts/Inter-Regular.ttf`, `Inter-SemiBold.ttf`, non-Windows fallback only): SIL Open Font License 1.1, Copyright (c) The Inter Project Authors. On Windows, the app uses the system Segoe UI font.

## Optional External FFmpeg

FFmpeg (`ffmpeg.exe` / `ffprobe.exe`) is **not bundled** inside the installer. Users may use an existing system FFmpeg on `PATH`, browse to a local executable, or download an external static build via the opt-in button in **Settings → Formats**. FFmpeg's own GPL/LGPL build terms apply independently.
