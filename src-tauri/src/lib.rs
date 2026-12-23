mod exiftool;

use chrono::{Local, TimeZone};
use serde::Serialize;
use std::collections::HashMap;
use tauri::Emitter;
use std::path::Path;
use walkdir::WalkDir;

const PHOTO_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "heic", "heif", "png", "webp", "tiff", "tif", "gif", "bmp",
];
const RAW_EXTENSIONS: &[&str] = &["dng", "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2"];
const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mov", "m4v", "mkv", "avi", "3gp", "mts"];

fn is_supported(extension: &str) -> bool {
    PHOTO_EXTENSIONS.contains(&extension)
        || RAW_EXTENSIONS.contains(&extension)
        || VIDEO_EXTENSIONS.contains(&extension)
}

fn is_hidden_or_system(path: &Path) -> bool {
    path.components().any(|component| {
        let name = component.as_os_str().to_string_lossy();
        name.starts_with('.') && name.len() > 1
            || name.starts_with("._")
            || name == "@eaDir"
            || name.eq_ignore_ascii_case("Thumbs.db")
            || name.eq_ignore_ascii_case(".DS_Store")
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScannedFile {
    path: String,
    name: String,
    size: u64,
    extension: String,
    /// Wall-clock taken time "YYYY-MM-DD HH:MM:SS" when known.
    taken_at: Option<String>,
    /// UTC offset like "+08:00" when EXIF carries one.
    timezone: Option<String>,
    /// "exif" | "filename" | "modified"
    time_source: String,
    make: Option<String>,
    model: Option<String>,
    width: Option<u64>,
    height: Option<u64>,
    gps_lat: Option<f64>,
    gps_lon: Option<f64>,
}


/// Parse a taken time out of WeChat / screenshot style file names.
/// Returns wall-clock "YYYY-MM-DD HH:MM:SS" in local time.
fn time_from_filename(name: &str) -> Option<String> {
    let stem = name.rsplit('.').nth(1).unwrap_or(name);
    // mmexport<13-digit ms>, wx_camera_<ms>, microMsg.<ms>
    for prefix in ["mmexport", "wx_camera_", "microMsg."] {
        if let Some(rest) = stem.strip_prefix(prefix) {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 13 {
                if let Ok(ms) = digits[..13].parse::<i64>() {
                    if let Some(dt) = Local.timestamp_millis_opt(ms).single() {
                        return Some(dt.format("%Y-%m-%d %H:%M:%S").to_string());
                    }
                }
            }
        }
    }
    // 微信图片_YYYYMMDDHHMMSS, Screenshot_YYYYMMDD-HHMMSS, IMG_YYYYMMDD_HHMMSS ...
    let digits: Vec<char> = stem.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 14 {
        let d: String = digits[..14].iter().collect();
        let (y, mo, da) = (&d[0..4], &d[4..6], &d[6..8]);
        let (h, mi, se) = (&d[8..10], &d[10..12], &d[12..14]);
        let valid = (1990..=2100).contains(&y.parse::<i32>().unwrap_or(0))
            && (1..=12).contains(&mo.parse::<u32>().unwrap_or(0))
            && (1..=31).contains(&da.parse::<u32>().unwrap_or(0))
            && h.parse::<u32>().unwrap_or(99) < 24
            && mi.parse::<u32>().unwrap_or(99) < 60
            && se.parse::<u32>().unwrap_or(99) < 60;
        if valid && (stem.contains('微') || stem.to_lowercase().contains("screenshot")
            || stem.starts_with("IMG") || stem.starts_with("VID")
            || stem.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
        {
            return Some(format!("{}-{}-{} {}:{}:{}", y, mo, da, h, mi, se));
        }
    }
    None
}

/// EXIF "YYYY:MM:DD HH:MM:SS" -> "YYYY-MM-DD HH:MM:SS"
fn normalize_exif_time(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.len() >= 19 && raw.as_bytes().get(4) == Some(&b':') {
        Some(format!("{}-{}-{} {}", &raw[0..4], &raw[5..7], &raw[8..10], &raw[11..19]))
    } else {
        None
    }
}

/// Scan a folder for supported photo/video files.
/// Metadata extraction (ExifTool sidecar) and the scan cache land in a later step;
/// `force_rescan` is accepted now so the UI contract stays stable.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanResult {
    files: Vec<ScannedFile>,
    exiftool_found: bool,
    meta_matched: usize,
    exif_error: Option<String>,
}

#[tauri::command]
async fn scan_folder(
    app: tauri::AppHandle,
    path: String,
    include_subfolders: bool,
    force_rescan: bool,
) -> ScanResult {
    tauri::async_runtime::spawn_blocking(move || {
        scan_folder_blocking(&app, path, include_subfolders, force_rescan)
    })
    .await
    .unwrap_or(ScanResult { files: Vec::new(), exiftool_found: false, meta_matched: 0, exif_error: None })
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanProgress {
    phase: String,
    done: usize,
    total: usize,
}

fn scan_folder_blocking(
    app: &tauri::AppHandle,
    path: String,
    include_subfolders: bool,
    force_rescan: bool,
) -> ScanResult {
    let _ = force_rescan;
    // A typed-in path that does not exist (typo, NAS offline) would
    // otherwise walk zero entries and look like an empty folder.
    // Surface it in the status bar instead of failing silently.
    if !Path::new(&path).is_dir() {
        return ScanResult {
            files: Vec::new(),
            exiftool_found: exiftool::is_available(),
            meta_matched: 0,
            exif_error: Some(format!("路径不存在或无法访问: {path}")),
        };
    }
    let max_depth = if include_subfolders { usize::MAX } else { 1 };
    let mut files = Vec::new();

    for entry in WalkDir::new(&path)
        .max_depth(max_depth)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !is_hidden_or_system(e.path()))
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let extension = entry
            .path()
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !is_supported(&extension) {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        files.push(ScannedFile {
            path: entry.path().to_string_lossy().into_owned(),
            name: entry.file_name().to_string_lossy().into_owned(),
            size,
            extension,
            taken_at: None,
            timezone: None,
            time_source: "modified".to_string(),
            make: None,
            model: None,
            width: None,
            height: None,
            gps_lat: None,
            gps_lon: None,
        });
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));
    let _ = app.emit(
        "scan-progress",
        ScanProgress { phase: "metadata".into(), done: 0, total: files.len() },
    );
    let (meta_matched, exif_error) = fill_metadata(app, &mut files);
    ScanResult {
        files,
        exiftool_found: exiftool::is_available(),
        meta_matched,
        exif_error,
    }
}

/// Fill taken time / camera / GPS from ExifTool, falling back to
/// filename time, then file modified time (priority chain from the spec).
fn normalize_path(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn fill_metadata(app: &tauri::AppHandle, files: &mut [ScannedFile]) -> (usize, Option<String>) {
    let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
    let mut by_path: HashMap<String, serde_json::Value> = HashMap::new();
    let mut exif_error: Option<String> = None;
    if let Some(mut tool) = exiftool::ExifTool::start() {
        let total = paths.len();
        let mut done = 0usize;
        for chunk in paths.chunks(100) {
            let (items, err) = tool.read_metadata(chunk);
            if exif_error.is_none() {
                exif_error = err;
            }
            for item in items {
                if let Some(source) = item.get("SourceFile").and_then(|v| v.as_str()) {
                    let key = normalize_path(source);
                    // Also index by file name: SourceFile may come back with
                    // mangled non-ASCII directory names on Windows.
                    if let Some(base) = key.rsplit('/').next() {
                        by_path.entry(format!("name:{}", base)).or_insert_with(|| item.clone());
                    }
                    by_path.insert(key, item);
                }
            }
            done += chunk.len();
            let _ = app.emit(
                "scan-progress",
                ScanProgress { phase: "metadata".into(), done, total },
            );
        }
    }

    for file in files.iter_mut() {
        let meta = by_path
            .get(&normalize_path(&file.path))
            .or_else(|| by_path.get(&format!("name:{}", file.name.to_lowercase())));
        let get_str = |key: &str| {
            meta.and_then(|m| m.get(key)).and_then(|v| v.as_str()).map(|s| s.to_string())
        };
        file.make = get_str("Make");
        file.model = get_str("Model");
        file.width = meta.and_then(|m| m.get("ImageWidth")).and_then(|v| v.as_u64());
        file.height = meta.and_then(|m| m.get("ImageHeight")).and_then(|v| v.as_u64());
        file.gps_lat = meta.and_then(|m| m.get("GPSLatitude")).and_then(|v| v.as_f64());
        file.gps_lon = meta.and_then(|m| m.get("GPSLongitude")).and_then(|v| v.as_f64());
        file.timezone = get_str("OffsetTimeOriginal");

        let exif_time = get_str("DateTimeOriginal")
            .or_else(|| get_str("CreateDate"))
            .or_else(|| get_str("MediaCreateDate"))
            .and_then(|raw| normalize_exif_time(&raw));
        if let Some(t) = exif_time {
            file.taken_at = Some(t);
            file.time_source = "exif".to_string();
        } else if let Some(t) = time_from_filename(&file.name) {
            file.taken_at = Some(t);
            file.time_source = "filename".to_string();
        } else if let Some(raw) = get_str("FileModifyDate") {
            file.taken_at = normalize_exif_time(&raw);
            file.time_source = "modified".to_string();
        }
    }
    (files.iter().filter(|f| f.taken_at.is_some()).count(), exif_error)
}

#[tauri::command]
async fn read_detail(path: String) -> Vec<(String, String)> {
    tauri::async_runtime::spawn_blocking(move || {
        exiftool::ExifTool::start()
            .map(|mut tool| tool.read_detail(&path))
            .unwrap_or_default()
    })
    .await
    .unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DirEntry {
    name: String,
    path: String,
    has_children: bool,
    kind: String,
}

/// Immediate subdirectories of a folder, for the navigation tree.
#[tauri::command]
fn list_dirs(path: String) -> Vec<DirEntry> {
    if path == "thispc://" {
        return list_drives();
    }
    if path == "network://" {
        return list_network();
    }
    if path == "linux://" {
        return list_wsl();
    }
    let mut dirs = Vec::new();
    let Ok(entries) = std::fs::read_dir(&path) else {
        return dirs;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let Ok(file_type) = entry.file_type() else { continue };
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "@eaDir" {
            continue;
        }
        let child_path = entry.path();
        let has_children = std::fs::read_dir(&child_path)
            .map(|mut it| {
                it.any(|e| {
                    e.map(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        dirs.push(DirEntry {
            name,
            path: child_path.to_string_lossy().into_owned(),
            has_children,
            kind: "folder".into(),
        });
    }
    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    dirs
}

/// Computers visible on the LAN via `net view` (Windows).
fn list_network() -> Vec<DirEntry> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(output) = std::process::Command::new("net")
            .arg("view")
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("\\\\") {
                    let name = rest.split_whitespace().next().unwrap_or(rest);
                    if !name.is_empty() {
                        out.push(DirEntry {
                            name: name.to_string(),
                            path: format!("\\\\{}", name),
                            has_children: true,
                            kind: "computer".into(),
                        });
                    }
                }
            }
        }
    }
    out
}

/// WSL distributions via \\wsl.localhost (Windows).
fn list_wsl() -> Vec<DirEntry> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        for base in ["\\\\wsl.localhost", "\\\\wsl$"] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for entry in entries.filter_map(|e| e.ok()) {
                    out.push(DirEntry {
                        name: entry.file_name().to_string_lossy().into_owned(),
                        path: entry.path().to_string_lossy().into_owned(),
                        has_children: true,
                        kind: "linux".into(),
                    });
                }
                if !out.is_empty() {
                    break;
                }
            }
        }
    }
    out
}

fn list_drives() -> Vec<DirEntry> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let path = format!("{}:\\", letter as char);
            if std::path::Path::new(&path).is_dir() {
                roots.push(DirEntry {
                    name: format!("本地磁盘 ({}:)", letter as char),
                    path,
                    has_children: true,
                    kind: "drive".into(),
                });
            }
        }
    }
    #[cfg(not(windows))]
    {
        roots.push(DirEntry {
            name: "/".into(),
            path: "/".into(),
            has_children: true,
            kind: "drive".into(),
        });
        if std::path::Path::new("/Volumes").is_dir() {
            roots.push(DirEntry {
                name: "Volumes".into(),
                path: "/Volumes".into(),
                has_children: true,
                kind: "drive".into(),
            });
        }
    }
    roots
}

/// Two-section tree like Explorer: quick access (6 shell folders) on top,
/// then This PC / Network / Linux (WSL) below.
#[tauri::command]
fn list_roots() -> Vec<DirEntry> {
    let mut roots = Vec::new();
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from);
    if let Some(home) = &home {
        for (label, sub, kind) in [
            ("桌面", "Desktop", "desktop"),
            ("下载", "Downloads", "downloads"),
            ("文档", "Documents", "documents"),
            ("图片", "Pictures", "pictures"),
            ("音乐", "Music", "music"),
            #[cfg(windows)]
            ("视频", "Videos", "videos"),
            #[cfg(not(windows))]
            ("视频", "Movies", "videos"),
        ] {
            let path = home.join(sub);
            if path.is_dir() {
                roots.push(DirEntry {
                    name: label.into(),
                    path: path.to_string_lossy().into_owned(),
                    has_children: true,
                    kind: kind.into(),
                });
            }
        }
    }
    #[cfg(windows)]
    roots.push(DirEntry {
        name: "此电脑".into(),
        path: "thispc://".into(),
        has_children: true,
        kind: "thispc".into(),
    });
    #[cfg(not(windows))]
    {
        // Finder sidebar "Locations": this Mac, mounted volumes, iCloud
        roots.push(DirEntry {
            name: "Macintosh HD".into(),
            path: "/".into(),
            has_children: true,
            kind: "drive".into(),
        });
        if let Ok(entries) = std::fs::read_dir("/Volumes") {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name == "Macintosh HD" {
                    continue;
                }
                roots.push(DirEntry {
                    name,
                    path: entry.path().to_string_lossy().into_owned(),
                    has_children: true,
                    kind: "drive".into(),
                });
            }
        }
        if let Some(home) = &home {
            let icloud = home.join("Library/Mobile Documents/com~apple~CloudDocs");
            if icloud.is_dir() {
                roots.push(DirEntry {
                    name: "iCloud Drive".into(),
                    path: icloud.to_string_lossy().into_owned(),
                    has_children: true,
                    kind: "icloud".into(),
                });
            }
        }
    }
    #[cfg(windows)]
    {
        roots.push(DirEntry {
            name: "网络".into(),
            path: "network://".into(),
            has_children: true,
            kind: "network".into(),
        });
        if std::path::Path::new("\\\\wsl.localhost").is_dir()
            || std::path::Path::new("\\\\wsl$").is_dir()
        {
            roots.push(DirEntry {
                name: "Linux".into(),
                path: "linux://".into(),
                has_children: true,
                kind: "linux".into(),
            });
        }
    }
    roots
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![scan_folder, read_detail, list_dirs, list_roots])
        .run(tauri::generate_context!())
        .expect("error while running ShutterTidy");
}
