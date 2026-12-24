use crate::engines::ConversionRequest;
use crate::models::FileFormat;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 10_000;

fn safe_join(root: &Path, rel: &Path) -> Result<PathBuf, String> {
    let mut clean = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Archive contains unsafe path traversal entry.".into());
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Empty archive entry path.".into());
    }
    Ok(root.join(clean))
}

fn unpack_zip(source: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(source).map_err(|e| format!("Could not open ZIP: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid ZIP archive: {e}"))?;
    let total_entries = archive.len().min(MAX_ARCHIVE_ENTRIES);
    let mut total_bytes: u64 = 0;

    for idx in 0..total_entries {
        let mut entry = archive.by_index(idx).map_err(|e| {
            let msg = e.to_string();
            let lower = msg.to_ascii_lowercase();
            if lower.contains("password") || lower.contains("encrypt") || lower.contains("aes") {
                "This ZIP archive is password-protected. Please unlock it with 7-Zip or Windows Explorer first.".to_string()
            } else {
                msg
            }
        })?;
        if entry.encrypted() {
            return Err("This ZIP archive is password-protected. Please unlock it with 7-Zip or Windows Explorer first.".into());
        }
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            return Err("ZIP contains an unsafe path.".into());
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = safe_join(dest_dir, &rel)?;
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else {
            total_bytes = total_bytes.saturating_add(entry.size());
            if total_bytes > MAX_ARCHIVE_BYTES {
                return Err("Extracted archive exceeds 512 MB safety limit.".into());
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = File::create(&target).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn unpack_tar_reader<R: io::Read>(reader: R, dest_dir: &Path) -> Result<(), String> {
    let mut archive = tar::Archive::new(reader);
    let entries = archive.entries().map_err(|e| format!("Invalid TAR archive: {e}"))?;
    let mut count = 0usize;
    let mut total_bytes: u64 = 0;

    for entry_res in entries {
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err("Archive exceeds 10,000 file safety limit.".into());
        }
        let mut entry = entry_res.map_err(|e| format!("Corrupt TAR entry: {e}"))?;
        let rel = entry.path().map_err(|e| e.to_string())?.to_path_buf();
        if rel.as_os_str().is_empty() || rel == Path::new(".") {
            continue;
        }
        let target = safe_join(dest_dir, &rel)?;
        if entry.header().entry_type().is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else if entry.header().entry_type().is_file() {
            total_bytes = total_bytes.saturating_add(entry.header().size().unwrap_or(0));
            if total_bytes > MAX_ARCHIVE_BYTES {
                return Err("Extracted archive exceeds 512 MB safety limit.".into());
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = File::create(&target).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn collect_relative_files(base: &Path, cur: &Path, out: &mut Vec<(PathBuf, PathBuf)>) -> Result<(), String> {
    for entry in fs::read_dir(cur).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            collect_relative_files(base, &path, out)?;
        } else if path.is_file() {
            let rel = path.strip_prefix(base).map_err(|e| e.to_string())?.to_path_buf();
            out.push((rel, path));
        }
    }
    Ok(())
}

fn pack_zip(src_dir: &Path, dest: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect_relative_files(src_dir, src_dir, &mut files)?;
    let out = File::create(dest).map_err(|e| format!("Failed creating ZIP: {e}"))?;
    let mut zip = zip::ZipWriter::new(out);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (rel, abs) in files {
        let name = rel.to_string_lossy().replace('\\', "/");
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        let mut f = File::open(&abs).map_err(|e| e.to_string())?;
        io::copy(&mut f, &mut zip).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn pack_tar_writer<W: io::Write>(src_dir: &Path, writer: W) -> Result<W, String> {
    let mut files = Vec::new();
    collect_relative_files(src_dir, src_dir, &mut files)?;
    let mut builder = tar::Builder::new(writer);
    for (rel, abs) in files {
        let name = rel.to_string_lossy().replace('\\', "/");
        builder
            .append_path_with_name(&abs, name)
            .map_err(|e| format!("Failed writing TAR entry: {e}"))?;
    }
    builder.finish().map_err(|e| e.to_string())?;
    builder.into_inner().map_err(|e| e.to_string())
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn convert(req: &ConversionRequest<'_>, stage_path: &Path) -> Result<(), String> {
    if req.source_format == FileFormat::Rar {
        return Err("RAR archives are read-only; extract them before converting.".into());
    }
    if req.target == FileFormat::Rar {
        return Err("Creating RAR archives is unsupported; convert to 7Z, ZIP, or TAR.GZ instead.".into());
    }

    let work_dir = std::env::temp_dir().join(format!("wheel-arc-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&work_dir).map_err(|e| format!("Failed creating archive workspace: {e}"))?;
    let _guard = TempDirGuard(work_dir.clone());

    (req.on_progress)(0.1);
    match req.source_format {
        FileFormat::Zip => unpack_zip(req.source, &work_dir)?,
        FileFormat::SevenZ => {
            sevenz_rust::decompress_file(req.source, &work_dir).map_err(|e| {
                let msg = e.to_string();
                if msg.to_ascii_lowercase().contains("password") || msg.to_ascii_lowercase().contains("encrypt") {
                    "This 7Z archive is password-protected. Please unlock it with 7-Zip first.".to_string()
                } else {
                    format!("Could not read 7Z archive: {msg}")
                }
            })?;
        }
        FileFormat::Tar => {
            let f = File::open(req.source).map_err(|e| format!("Could not open TAR: {e}"))?;
            unpack_tar_reader(f, &work_dir)?;
        }
        FileFormat::Gz => {
            let f = File::open(req.source).map_err(|e| format!("Could not open TAR.GZ: {e}"))?;
            unpack_tar_reader(GzDecoder::new(f), &work_dir)?;
        }
        _ => return Err("Unsupported source archive format.".into()),
    }

    crate::engines::check_cancel(req.cancel)?;
    (req.on_progress)(0.55);

    match req.target {
        FileFormat::Zip => pack_zip(&work_dir, stage_path)?,
        FileFormat::SevenZ => {
            sevenz_rust::compress_to_path(&work_dir, stage_path)
                .map_err(|e| format!("Could not create 7Z archive: {e}"))?;
        }
        FileFormat::Tar => {
            let f = File::create(stage_path).map_err(|e| format!("Failed creating TAR: {e}"))?;
            let _ = pack_tar_writer(&work_dir, f)?;
        }
        FileFormat::Gz => {
            let f = File::create(stage_path).map_err(|e| format!("Failed creating TAR.GZ: {e}"))?;
            let gz = GzEncoder::new(f, Compression::default());
            let gz = pack_tar_writer(&work_dir, gz)?;
            gz.finish().map_err(|e| e.to_string())?;
        }
        _ => return Err(format!("Cannot convert archive to {}.", req.target.display_name())),
    }

    (req.on_progress)(1.0);
    Ok(())
}

/// Extracts an archive (`ZIP`, `7Z`, `TAR`, `TAR.GZ`, or `RAR` via system 7z/UnRAR/tar.exe)
/// into `dest_dir`. Returns `dest_dir` on success.
pub fn extract_archive(source: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    let fmt = FileFormat::detect(source).ok_or_else(|| "Unsupported archive format.".to_string())?;
    fs::create_dir_all(dest_dir).map_err(|e| format!("Could not create extract folder: {e}"))?;

    match fmt {
        FileFormat::Zip => unpack_zip(source, dest_dir)?,
        FileFormat::SevenZ => {
            sevenz_rust::decompress_file(source, dest_dir).map_err(|e| {
                let msg = e.to_string();
                if msg.to_ascii_lowercase().contains("password") || msg.to_ascii_lowercase().contains("encrypt") {
                    "This 7Z archive is password-protected. Please unlock it with 7-Zip first.".to_string()
                } else {
                    format!("Could not extract 7Z archive: {msg}")
                }
            })?;
        }
        FileFormat::Tar => {
            let f = File::open(source).map_err(|e| format!("Could not open TAR: {e}"))?;
            unpack_tar_reader(f, dest_dir)?;
        }
        FileFormat::Gz => {
            let f = File::open(source).map_err(|e| format!("Could not open TAR.GZ: {e}"))?;
            unpack_tar_reader(GzDecoder::new(f), dest_dir)?;
        }
        FileFormat::Rar => extract_rar_external(source, dest_dir)?,
        _ => return Err(format!("{} is not an archive.", fmt.display_name())),
    }
    Ok(dest_dir.to_path_buf())
}

fn extract_rar_external(source: &Path, dest_dir: &Path) -> Result<(), String> {
    use std::process::Command;

    let candidates: &[(&str, &str)] = &[
        ("tar.exe", "tar"),
        (r"C:\Program Files\7-Zip\7z.exe", "7z"),
        (r"C:\Program Files (x86)\7-Zip\7z.exe", "7z"),
        (r"C:\Program Files\WinRAR\UnRAR.exe", "unrar"),
        (r"C:\Program Files (x86)\WinRAR\UnRAR.exe", "unrar"),
    ];

    let mut last_err = String::new();
    for &(exe, kind) in candidates {
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let ok = match kind {
            "tar" => cmd
                .arg("-xf")
                .arg(source)
                .arg("-C")
                .arg(dest_dir)
                .output(),
            "7z" => cmd
                .arg("x")
                .arg("-y")
                .arg(format!("-o{}", dest_dir.display()))
                .arg(source)
                .output(),
            _ => cmd
                .arg("x")
                .arg("-y")
                .arg(source)
                .arg(dest_dir)
                .output(),
        };
        match ok {
            Ok(out) if out.status.success() => return Ok(()),
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                last_err = stderr.lines().last().unwrap_or("extraction failed").trim().to_string();
            }
            Err(_) => continue,
        }
    }
    if last_err.is_empty() {
        Err("Extracting RAR requires Windows 11 tar.exe (RAR5), 7-Zip, or WinRAR.".into())
    } else {
        Err(format!("Could not extract RAR: {last_err}"))
    }
}

/// Compresses one or more files/folders (including mixed or unsupported types) into a `.zip` file.
pub fn create_zip_from_paths(sources: &[PathBuf], destination: &Path) -> Result<PathBuf, String> {
    if sources.is_empty() {
        return Err("No files selected to zip.".into());
    }
    let out = File::create(destination).map_err(|e| format!("Failed creating ZIP: {e}"))?;
    let mut zip = zip::ZipWriter::new(out);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    for src in sources {
        if src.is_file() {
            let name = src
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            zip.start_file(name, opts).map_err(|e| e.to_string())?;
            let mut f = File::open(src).map_err(|e| e.to_string())?;
            io::copy(&mut f, &mut zip).map_err(|e| e.to_string())?;
        } else if src.is_dir() {
            let root_name = src
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "folder".into());
            let mut nested = Vec::new();
            collect_relative_files(src, src, &mut nested)?;
            for (rel, abs) in nested {
                let entry_name = format!("{root_name}/{}", rel.to_string_lossy().replace('\\', "/"));
                zip.start_file(entry_name, opts).map_err(|e| e.to_string())?;
                let mut f = File::open(&abs).map_err(|e| e.to_string())?;
                io::copy(&mut f, &mut zip).map_err(|e| e.to_string())?;
            }
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(destination.to_path_buf())
}

/// Compresses one or more files/folders into a `.7z` archive.
pub fn create_sevenz_from_paths(sources: &[PathBuf], destination: &Path) -> Result<PathBuf, String> {
    if sources.is_empty() {
        return Err("No files selected to archive.".into());
    }
    let work_dir = std::env::temp_dir().join(format!("wheel-7z-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&work_dir).map_err(|e| format!("Failed creating staging folder: {e}"))?;
    let _guard = TempDirGuard(work_dir.clone());
    stage_sources_into(sources, &work_dir)?;
    sevenz_rust::compress_to_path(&work_dir, destination)
        .map_err(|e| format!("Could not create 7Z archive: {e}"))?;
    Ok(destination.to_path_buf())
}

/// Compresses one or more files/folders into a `.tar.gz` archive.
pub fn create_targz_from_paths(sources: &[PathBuf], destination: &Path) -> Result<PathBuf, String> {
    if sources.is_empty() {
        return Err("No files selected to archive.".into());
    }
    let work_dir = std::env::temp_dir().join(format!("wheel-tgz-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&work_dir).map_err(|e| format!("Failed creating staging folder: {e}"))?;
    let _guard = TempDirGuard(work_dir.clone());
    stage_sources_into(sources, &work_dir)?;
    let out = File::create(destination).map_err(|e| format!("Failed creating TAR.GZ: {e}"))?;
    let gz = GzEncoder::new(out, Compression::default());
    let gz = pack_tar_writer(&work_dir, gz)?;
    gz.finish().map_err(|e| e.to_string())?;
    Ok(destination.to_path_buf())
}

fn stage_sources_into(sources: &[PathBuf], work_dir: &Path) -> Result<(), String> {
    for src in sources {
        let Some(name) = src.file_name() else { continue };
        let dst = work_dir.join(name);
        if src.is_file() {
            fs::copy(src, &dst).map_err(|e| format!("Failed copying {}: {e}", name.to_string_lossy()))?;
        } else if src.is_dir() {
            let mut nested = Vec::new();
            collect_relative_files(src, src, &mut nested)?;
            for (rel, abs) in nested {
                let target = dst.join(rel);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::copy(&abs, &target).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}
