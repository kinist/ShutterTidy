use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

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

/// Long-lived ExifTool process using -stay_open, one JSON batch per request.
pub struct ExifTool {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl ExifTool {
    pub fn start() -> Option<Self> {
        let program = locate()?;
        let mut child = Command::new(program)
            .args(["-stay_open", "True", "-@", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdin = child.stdin.take()?;
        let stdout = BufReader::new(child.stdout.take()?);
        Some(Self { child, stdin, stdout })
    }

    /// Read metadata for many files in one batch. Returns one JSON object
    /// per file ExifTool could read, keyed by SourceFile.
    pub fn read_metadata(&mut self, paths: &[String]) -> Vec<Value> {
        if paths.is_empty() {
            return Vec::new();
        }
        let mut args: Vec<String> = [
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
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        args.extend(paths.iter().cloned());
        args.push("-execute".to_string());

        for arg in &args {
            if writeln!(self.stdin, "{}", arg).is_err() {
                return Vec::new();
            }
        }
        if self.stdin.flush().is_err() {
            return Vec::new();
        }

        let mut output = String::new();
        let mut line = String::new();
        loop {
            line.clear();
            match self.stdout.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if line.trim() == "{ready}" {
                        break;
                    }
                    output.push_str(&line);
                }
                Err(_) => break,
            }
        }
        serde_json::from_str::<Vec<Value>>(&output).unwrap_or_default()
    }
}

impl Drop for ExifTool {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "-stay_open");
        let _ = writeln!(self.stdin, "False");
        let _ = self.stdin.flush();
        let _ = self.child.wait();
    }
}
