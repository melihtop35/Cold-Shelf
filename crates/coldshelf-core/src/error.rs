use thiserror::Error;

/// Unified error type for all `coldshelf-core` operations.
#[derive(Debug, Error)]
pub enum ColdShelfError {
    /// Underlying filesystem or I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Failed to parse `coldshelf.toml` or a store manifest.
    #[error("manifest parse error: {0}")]
    ManifestParse(#[from] toml::de::Error),

    /// Failed to serialize `coldshelf.toml`.
    #[error("manifest serialize error: {0}")]
    ManifestSerialize(#[from] toml::ser::Error),

    /// Archive `spec_version` is not supported by this reader.
    #[error("unsupported coldshelf.toml spec_version: {0}")]
    UnsupportedSpecVersion(String),

    /// Unsafe or invalid relative path detected during archive or restore.
    #[error("invalid or unsafe path: {0}")]
    InvalidPath(String),

    /// Placeholder for Phase 1 pipeline operations not yet implemented in Phase 0.
    #[error("feature not yet implemented: {0}")]
    NotImplemented(&'static str),
}

/// Convenience result alias for `coldshelf-core`.
pub type Result<T> = std::result::Result<T, ColdShelfError>;
