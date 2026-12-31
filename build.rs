fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");

    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "PowerWheel RS");
            res.set(
                "FileDescription",
                "100% Pure-Rust PowerWheel — local file converter, radial drag wheel, and media tools",
            );
            res.set("CompanyName", "PowerWheel RS");
            res.set("OriginalFilename", "powerwheel-rs.exe");
            res.set("InternalName", "powerwheel-rs");
            res.set("LegalCopyright", "Copyright (c) 2026 ReturnKartikey (GPL-3.0-only)");
            res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
            res.set("FileVersion", env!("CARGO_PKG_VERSION"));
            if let Err(e) = res.compile() {
                println!("cargo:warning=winresource failed (PE metadata skipped): {e}");
            }
        }
    }
}
