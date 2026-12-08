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

    /// Failed to parse JSON metadata (e.g. GOG or Epic manifest).
    #[error("JSON parse error: {0}")]
    JsonParse(#[from] serde_json::Error),

    /// Directory traversal error.
    #[error("directory walk error: {0}")]
    WalkDir(#[from] walkdir::Error),

    /// SQLite database error (Amazon Games local DB or ColdShelf catalog).
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Archive `spec_version` is not supported by this reader.
    #[error("unsupported coldshelf.toml spec_version: {0}")]
    UnsupportedSpecVersion(String),

    /// Unsafe or invalid relative path detected during archive or restore.
    #[error("invalid or unsafe path: {0}")]
    InvalidPath(String),

    /// Operation was cancelled cooperatively by the caller.
    #[error("operation cancelled")]
    Cancelled,

    /// BLAKE3 digest or byte length verification failed.
    #[error("checksum mismatch for '{path}': expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },

    /// Inserted volume does not match expected archive ID or volume index.
    #[error(
        "volume mismatch: expected archive '{expected_archive_id}' vol #{expected_index}, got '{actual_archive_id}' vol #{actual_index}"
    )]
    VolumeMismatch {
        expected_archive_id: String,
        actual_archive_id: String,
        expected_index: u32,
        actual_index: u32,
    },

    /// Required archive volume could not be located or supplied.
    #[error("volume not found: {0}")]
    VolumeNotFound(String),

    /// Malformed or unsupported ISO 9660 / Joliet image.
    #[error("ISO format error: {0}")]
    IsoFormat(String),

    /// Store manifest parsing or registration error.
    #[error("store adapter error: {0}")]
    StoreError(String),

    /// Invalid input supplied to a catalog operation.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// Personal data changed since it was presented to the user.
    #[error("personal game data changed; reload it before saving")]
    PersonalDataConflict,

    /// Target storage volume is not an eligible removable medium.
    #[error("ineligible cold storage target: {0}")]
    IneligibleStorageTarget(String),

    /// Target filesystem lacks enough free space for the archive (+ optional parity and metadata margin).
    #[error(
        "insufficient free space on '{target_path}': need ~{required_bytes} bytes (payload ~{estimated_payload_bytes} B + parity ~{estimated_parity_bytes} B + margin {metadata_margin_bytes} B), only {available_bytes} bytes available"
    )]
    InsufficientSpace {
        target_path: String,
        required_bytes: u64,
        available_bytes: u64,
        estimated_payload_bytes: u64,
        estimated_parity_bytes: u64,
        metadata_margin_bytes: u64,
    },

    /// Linked store account authentication or credential storage error.
    #[error("account error: {0}")]
    AccountError(String),

    /// HTTP client or upstream store API error.
    #[error("HTTP error: {0}")]
    Http(String),

    /// Filesystem write permission denied (e.g., protected Windows Program Files directory).
    #[error("permission denied writing to '{path}': {detail}")]
    PermissionDenied { path: String, detail: String },

    /// Target filesystem or layout cannot support durable rollback or resume.
    #[error("recovery strategy unsupported for target filesystem: {reason}")]
    UnsupportedRecovery { reason: String },

    /// Rollback or resume failed while preserving safety artifacts.
    #[error("restore recovery failed: {detail}")]
    RecoveryFailed { detail: String },
}

/// Convenience result alias for `coldshelf-core`.
pub type Result<T> = std::result::Result<T, ColdShelfError>;
