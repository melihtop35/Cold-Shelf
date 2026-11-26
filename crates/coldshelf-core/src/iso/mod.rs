//! Pure-Rust ISO 9660 (+ Joliet / Rock Ridge) split optical image builder.
//!
//! Phase 1 will emit burn-ready sequential `Disk1.iso`, `Disk2.iso`, ... files
//! without requiring a physical optical drive.

use crate::model::MediaPreset;

/// Target optical disc layout parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoBuildTarget {
    pub preset: MediaPreset,
    pub custom_capacity_bytes: Option<u64>,
}
