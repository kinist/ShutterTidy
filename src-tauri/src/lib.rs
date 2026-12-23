use serde::Serialize;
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
}

/// Scan a folder for supported photo/video files.
/// Metadata extraction (ExifTool sidecar) and the scan cache land in a later step;
/// `force_rescan` is accepted now so the UI contract stays stable.
#[tauri::command]
fn scan_folder(path: String, include_subfolders: bool, force_rescan: bool) -> Vec<ScannedFile> {
    let _ = force_rescan;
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
        });
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![scan_folder])
        .run(tauri::generate_context!())
        .expect("error while running ShutterTidy");
}
