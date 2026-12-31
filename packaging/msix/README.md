# MSIX / Microsoft Store Packaging (PowerWheel RS v2)

`powerwheel-rs.exe` is a standalone pure-Rust Windows executable with zero WebView2 dependency.
Before packaging as MSIX:

1. Build the release binary via `cargo build --release` (PE icon & version metadata are embedded via `build.rs`).
2. Stage `target/release/powerwheel-rs.exe` and the required PNG visual assets (`Square44x44Logo`, `Square150x150Logo`, `StoreLogo`) into an MSIX layout folder.
3. Author `AppxManifest.xml` declaring `rescap:runFullTrust` (matching `v1`'s `packaging/msix/AppxManifest.xml` structure with unique identity `PowerWheel.PowerWheelRS`).
4. Pack with `MakeAppx.exe pack` and sign with `signtool.exe` (or submit unsigned through Microsoft Partner Center for Store signing).
