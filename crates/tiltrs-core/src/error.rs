//! Error type of the crate.

use std::path::PathBuf;

/// Result alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// All errors that `tiltrs-core` can return.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A directory could not be read.
    #[error("cannot read directory {path}: {source}")]
    ReadDir {
        /// The directory.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: std::io::Error,
    },
    /// The file is not in a supported format.
    #[error("unsupported image format: {path}")]
    UnsupportedFormat {
        /// The file.
        path: PathBuf,
    },
    /// The file could not be decoded.
    #[error("cannot decode {path}: {source}")]
    Decode {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: image::ImageError,
    },
    /// The image could not be encoded.
    #[error("cannot encode {path}: {source}")]
    Encode {
        /// The destination file.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: image::ImageError,
    },
    /// A file-system operation failed.
    #[error("I/O error on {path}: {source}")]
    Io {
        /// The file or directory.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: std::io::Error,
    },
    /// The save would lose data that the user did not agree to lose.
    #[error("cannot replace {path}: {reason}")]
    SaveRefused {
        /// The file that would be replaced.
        path: PathBuf,
        /// Why the save was refused.
        reason: &'static str,
    },
    /// The edit parameters are not valid for the image.
    #[error("invalid edit parameters: {0}")]
    InvalidParams(String),
}
