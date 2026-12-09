//! Freedesktop trash (XDG spec) file disposal for library deletes
//! (audit Phase 4 / G4). Hand-rolled per the §4.2 preference for no new
//! dependency: files move to `$XDG_DATA_HOME/Trash/files/` with a
//! `.trashinfo` sidecar, so a mistaken delete is recoverable from the
//! desktop trash instead of being permanent.
//!
//! Cross-device moves (EXDEV) fall back to copy-then-remove. Failures
//! are typed `disk.*` with static human copy; raw causes stay in
//! tracing (AGENTS §4.9).

use std::path::{Path, PathBuf};

use crate::util::error::CoreError;

/// `$XDG_DATA_HOME/Trash` (or `~/.local/share/Trash`).
pub fn trash_root() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::util::paths::home_dir().join(".local").join("share"));
    base.join("Trash")
}

fn trash_error() -> CoreError {
    CoreError::disk(
        "disk.write_failed",
        true,
        "The recording file could not be moved to trash.",
    )
}

/// Percent-encode an absolute path for the `.trashinfo` `Path=` line
/// (RFC 2396 unreserved + `/` pass through).
fn percent_encode_path(path: &Path) -> String {
    let mut out = String::with_capacity(path.as_os_str().len());
    for &b in path.as_os_str().as_encoded_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn unique_trash_name(files_dir: &Path, info_dir: &Path, base: &str) -> String {
    let mut candidate = base.to_string();
    let mut n = 1u32;
    while files_dir.join(&candidate).exists()
        || info_dir.join(format!("{candidate}.trashinfo")).exists()
    {
        candidate = format!("{base}.{n}");
        n += 1;
    }
    candidate
}

/// Move one file into `root` (the Trash dir). Returns bytes freed
/// (file length before the move); a missing file is a no-op `Ok(0)` —
/// deleting a row whose media is already gone must still succeed.
pub(crate) fn move_to_trash_in(path: &Path, root: &Path) -> Result<u64, CoreError> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(err) => {
            tracing::warn!(error = %err, path = %path.display(), "trash: stat failed");
            return Err(trash_error());
        }
    };
    if !meta.is_file() {
        tracing::warn!(path = %path.display(), "trash: refusing non-file");
        return Err(trash_error());
    }
    let freed = meta.len();

    let files_dir = root.join("files");
    let info_dir = root.join("info");
    for dir in [&files_dir, &info_dir] {
        std::fs::create_dir_all(dir).map_err(|err| {
            tracing::warn!(error = %err, dir = %dir.display(), "trash: mkdir failed");
            trash_error()
        })?;
    }

    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("trashed")
        .to_string();
    let name = unique_trash_name(&files_dir, &info_dir, &base);
    let dest = files_dir.join(&name);
    let info_path = info_dir.join(format!("{name}.trashinfo"));

    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let info_body = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        percent_encode_path(&absolute),
        crate::util::time::rfc3339_now()
    );
    std::fs::write(&info_path, info_body).map_err(|err| {
        tracing::warn!(error = %err, path = %path.display(), "trash: info write failed");
        trash_error()
    })?;

    match std::fs::rename(path, &dest) {
        Ok(()) => Ok(freed),
        Err(err) if err.raw_os_error() == Some(18) => {
            // EXDEV: trash on another filesystem — copy, then remove.
            match std::fs::copy(path, &dest) {
                Ok(_) => match std::fs::remove_file(path) {
                    Ok(()) => Ok(freed),
                    Err(rm_err) => {
                        tracing::warn!(error = %rm_err, path = %path.display(), "trash: source remove after copy failed");
                        let _ = std::fs::remove_file(&dest);
                        let _ = std::fs::remove_file(&info_path);
                        Err(trash_error())
                    }
                },
                Err(cp_err) => {
                    tracing::warn!(error = %cp_err, path = %path.display(), "trash: copy fallback failed");
                    let _ = std::fs::remove_file(&dest);
                    let _ = std::fs::remove_file(&info_path);
                    Err(trash_error())
                }
            }
        }
        Err(err) => {
            tracing::warn!(error = %err, path = %path.display(), "trash: rename failed");
            let _ = std::fs::remove_file(&info_path);
            Err(trash_error())
        }
    }
}

/// Move files into the user's trash; returns total bytes freed. Stops
/// at the first hard failure (earlier files stay trashed — the caller
/// surfaces the typed error and keeps the library row).
pub fn trash_paths(paths: &[PathBuf]) -> Result<u64, CoreError> {
    let root = trash_root();
    let mut freed = 0u64;
    for path in paths {
        freed += move_to_trash_in(path, &root)?;
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_to_trash_writes_info_and_frees_bytes() {
        let tmp = tempfile::tempdir().expect("tmp");
        let src = tmp.path().join("take.mp4");
        std::fs::write(&src, b"12345").expect("write");
        let root = tmp.path().join("Trash");
        let freed = move_to_trash_in(&src, &root).expect("trash move");
        assert_eq!(freed, 5);
        assert!(!src.exists());
        let dest = root.join("files").join("take.mp4");
        assert_eq!(std::fs::read(&dest).expect("dest"), b"12345");
        let info = std::fs::read_to_string(root.join("info").join("take.mp4.trashinfo"))
            .expect("info file");
        assert!(info.contains("[Trash Info]"), "{info}");
        assert!(
            info.contains("Path=") && info.contains("take.mp4"),
            "{info}"
        );
        assert!(info.contains("DeletionDate="), "{info}");
    }

    #[test]
    fn collisions_get_suffixes_and_missing_is_noop() {
        let tmp = tempfile::tempdir().expect("tmp");
        let root = tmp.path().join("Trash");
        for _ in 0..2 {
            let src = tmp.path().join("take.mp4");
            std::fs::write(&src, b"x").expect("write");
            move_to_trash_in(&src, &root).expect("move");
        }
        assert!(root.join("files").join("take.mp4").exists());
        assert!(root.join("files").join("take.mp4.1").exists());
        let missing = tmp.path().join("gone.mp4");
        assert_eq!(move_to_trash_in(&missing, &root).expect("missing noop"), 0);
    }
}
