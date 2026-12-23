use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Locate the ExifTool executable: bundled copy next to the app first,
/// then the per-user upgraded copy, then PATH (development machines).
fn locate() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "exiftool.exe" } else { "exiftool" };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(current) = std::env::current_exe() {
        if let Some(dir) = current.parent() {
            candidates.push(dir.join("exiftool").join(exe_name));
            candidates.push(dir.join(exe_name));
            // macOS app bundle: Contents/MacOS -> Contents/Resources
            candidates.push(dir.join("../Resources/exiftool").join(exe_name));
        }
    }
    // Common Windows install locations (winget OliverBetz.ExifTool etc.)
    for var in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(var) {
            candidates.push(PathBuf::from(&base).join("Programs").join("ExifTool").join(exe_name));
            candidates.push(PathBuf::from(&base).join("ExifTool").join(exe_name));
        }
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        candidates.push(
            PathBuf::from(home)
                .join(".shuttertidy")
                .join("exiftool")
                .join(exe_name),
        );
    }
    // macOS GUI apps do not inherit the shell PATH; check Homebrew locations
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        candidates.push(PathBuf::from(dir).join(exe_name));
    }
    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    // PATH fallback only if it actually resolves
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn is_available() -> bool {
    locate().is_some()
}

/// Batch metadata reader. Each call runs ExifTool once for a chunk of
/// files and parses its JSON output; no long-lived process to deadlock.
pub struct ExifTool {
    program: PathBuf,
}

impl ExifTool {
    pub fn start() -> Option<Self> {
        Some(Self { program: locate()? })
    }

    pub fn read_metadata(&mut self, paths: &[String]) -> (Vec<Value>, Option<String>) {
        if paths.is_empty() {
            return (Vec::new(), None);
        }
        let output = Command::new(&self.program)
            .args([
                "-json",
                "-charset",
                "filename=utf8",
                "-DateTimeOriginal",
                "-OffsetTimeOriginal",
                "-SubSecTimeOriginal",
                "-CreateDate",
                "-MediaCreateDate",
                "-Make",
                "-Model",
                "-LensModel",
                "-GPSLatitude",
                "-GPSLongitude",
                "-ImageWidth",
                "-ImageHeight",
                "-FileModifyDate",
                "--",
            ])
            // ExifTool on Windows wants forward slashes, UNC paths included
            .args(paths.iter().map(|p| p.replace('\\', "/")))
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .output();
        match output {
            Ok(out) => {
                let parsed =
                    serde_json::from_slice::<Vec<Value>>(&out.stdout).unwrap_or_default();
                let err = if parsed.is_empty() {
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    Some(format!(
                        "exit={} stderr={} stdout={}",
                        out.status,
                        &stderr[..stderr.len().min(300)],
                        &stdout[..stdout.len().min(300)]
                    ))
                } else {
                    None
                };
                (parsed, err)
            }
            Err(e) => (Vec::new(), Some(format!("spawn failed: {}", e))),
        }
    }
}
