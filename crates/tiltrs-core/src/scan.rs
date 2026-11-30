//! Directory scanning.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::format::Format;

/// One supported image file in a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageEntry {
    /// Full path of the file.
    pub path: PathBuf,
    /// File name without the directory.
    pub file_name: String,
    /// Format named by the extension.
    pub format: Format,
}

/// Non-recursive scan. Keeps regular files (symlinks followed) with a supported
/// extension; ignores directories and names that start with '.'.
/// Result is in natural, case-insensitive file-name order.
pub fn scan_dir(dir: &Path) -> Result<Vec<ImageEntry>> {
    let read_err = |source| Error::ReadDir {
        path: dir.to_path_buf(),
        source,
    };
    let mut entries = Vec::new();
    for item in fs::read_dir(dir).map_err(read_err)? {
        let item = item.map_err(read_err)?;
        let file_name = item.file_name().to_string_lossy().into_owned();
        if file_name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let Some(format) = Format::from_path(&path) else {
            continue;
        };
        // `fs::metadata` follows symlinks. A broken link is skipped.
        if !fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
            continue;
        }
        entries.push(ImageEntry {
            path,
            file_name,
            format,
        });
    }
    entries.sort_by(|a, b| {
        natord::compare_ignore_case(&a.file_name, &b.file_name)
            .then_with(|| a.file_name.cmp(&b.file_name))
    });
    Ok(entries)
}
