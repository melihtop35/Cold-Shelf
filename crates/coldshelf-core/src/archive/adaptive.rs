use crate::error::{ColdShelfError, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const SLICE_BYTES: usize = 256 * 1024;
const MAX_FILES: usize = 12;
const BENCHMARK_BYTES: usize = 8 * 1024 * 1024;
const BENCHMARK_CHUNK_BYTES: usize = 1024 * 1024;
const INCOMPRESSIBLE_FAST_LEVEL: i32 = -3;
const LEVELS: [i32; 3] = [1, 3, 6];
const MIN_UPGRADE_RATIO_GAIN: f64 = 0.015;
const MIN_CPU_HEADROOM_FACTOR: f64 = 1.25;

fn check_cancel(cancel: Option<&AtomicBool>) -> Result<()> {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        Err(ColdShelfError::Cancelled)
    } else {
        Ok(())
    }
}

fn entropy(data: &[u8]) -> f64 {
    let mut counts = [0usize; 256];
    for &byte in data {
        counts[byte as usize] += 1;
    }
    counts
        .iter()
        .filter(|&&count| count != 0)
        .map(|&count| {
            let p = count as f64 / data.len() as f64;
            -p * p.log2()
        })
        .sum()
}

fn sample_file(path: &Path, len: u64) -> Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut sample = Vec::new();
    if len <= (SLICE_BYTES * 3) as u64 {
        sample.resize(len as usize, 0);
        file.read_exact(&mut sample)?;
    } else {
        let offsets = [
            0,
            len / 2 - SLICE_BYTES as u64 / 2,
            len - SLICE_BYTES as u64,
        ];
        for offset in offsets {
            file.seek(SeekFrom::Start(offset))?;
            let mut section = vec![0; SLICE_BYTES];
            file.read_exact(&mut section)?;
            sample.extend_from_slice(&section);
        }
    }
    Ok(sample)
}

fn benchmark_target(dir: &Path, cancel: Option<&AtomicBool>) -> Result<f64> {
    let mut file = tempfile::Builder::new()
        .prefix(".coldshelf-benchmark-")
        .tempfile_in(dir)?;
    let mut data = vec![0u8; BENCHMARK_BYTES];
    let mut seed = 0x9e3779b97f4a7c15u64;
    for byte in &mut data {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        *byte = seed as u8;
    }
    let start = Instant::now();
    for chunk in data.chunks(BENCHMARK_CHUNK_BYTES) {
        check_cancel(cancel)?;
        file.write_all(chunk)?;
    }
    file.as_file_mut().sync_all()?;
    let seconds = start.elapsed().as_secs_f64().max(0.000_001);
    file.close()?;
    let speed = BENCHMARK_BYTES as f64 / seconds;
    crate::diag::log_info(
        "adaptive",
        format!(
            "Target disk benchmark bytes={} elapsed_ms={:.1} speed_mib_s={:.2}",
            BENCHMARK_BYTES,
            seconds * 1000.0,
            speed / (1024.0 * 1024.0)
        ),
    );
    Ok(speed)
}

#[derive(Clone, Copy)]
struct Measurement {
    level: i32,
    ratio: f64,
    cpu_seconds_per_byte: f64,
}

fn estimated_cpu_seconds_per_byte(m: &Measurement, workers: u32) -> f64 {
    // Sample compression is single-threaded; parallel scaling is sublinear and higher levels
    // use larger windows whose long-range match cost grows on full streams.
    let speedup = (workers as f64 * 0.65).clamp(1.0, 5.0);
    let window_factor = if m.level >= 6 { 1.6 } else { 1.0 };
    (m.cpu_seconds_per_byte * window_factor) / speedup
}

fn choose_level(measurements: &[Measurement], target_bytes_per_second: f64, workers: u32) -> i32 {
    let estimated_time = |m: &Measurement| {
        estimated_cpu_seconds_per_byte(m, workers).max(m.ratio / target_bytes_per_second)
    };
    let fastest = measurements
        .iter()
        .map(estimated_time)
        .fold(f64::INFINITY, f64::min);

    let mut best = measurements.first().copied().expect("at least one measured level");
    for cand in measurements.iter().skip(1) {
        let cpu_sec_per_byte = estimated_cpu_seconds_per_byte(cand, workers);
        let cpu_bytes_per_sec = 1.0 / cpu_sec_per_byte.max(1e-12);
        let ratio_gain = best.ratio - cand.ratio;
        let has_meaningful_gain = ratio_gain >= MIN_UPGRADE_RATIO_GAIN;
        let time_within_budget = estimated_time(cand) <= fastest * 1.10;
        let has_cpu_headroom = cpu_bytes_per_sec >= target_bytes_per_second * MIN_CPU_HEADROOM_FACTOR;
        if has_meaningful_gain && time_within_budget && has_cpu_headroom {
            best = *cand;
        }
    }
    best.level
}

#[derive(Debug, Clone, Copy)]
pub(super) struct AdaptiveCompressionPlan {
    pub level: i32,
    pub estimated_ratio: f64,
}

/// Chooses one level for the whole standard Zstd frame; samples are size-weighted.
pub(super) fn select_level_plan(
    files: &[(String, PathBuf, u64)],
    target: &Path,
    workers: u32,
    cancel: Option<&AtomicBool>,
) -> Result<AdaptiveCompressionPlan> {
    let mut nonempty: Vec<_> = files.iter().filter(|(_, _, len)| *len > 0).collect();
    if nonempty.is_empty() {
        return Ok(AdaptiveCompressionPlan {
            level: 1,
            estimated_ratio: 1.0,
        });
    }
    nonempty.sort_by_key(|(_, _, len)| std::cmp::Reverse(*len));
    let mut selected: Vec<(usize, f64)> = (0..nonempty.len().min(8))
        .map(|idx| (idx, nonempty[idx].2 as f64))
        .collect();
    let remaining = nonempty.len().saturating_sub(selected.len());
    let groups = remaining.min(MAX_FILES - selected.len());
    for i in 0..groups {
        let start = 8 + i * remaining / groups;
        let end = 8 + (i + 1) * remaining / groups;
        let weight = nonempty[start..end]
            .iter()
            .map(|entry| entry.2 as f64)
            .sum();
        selected.push((start + (end - start) / 2, weight));
    }

    let mut samples = Vec::with_capacity(selected.len());
    for (idx, weight) in selected {
        check_cancel(cancel)?;
        let (_, path, len) = nonempty[idx];
        let bytes = sample_file(path, *len)?;
        if bytes.is_empty() {
            return Err(ColdShelfError::InvalidPath(format!(
                "Could not sample nonempty file: {}",
                path.display()
            )));
        }
        let file_type_weight = crate::advisor::extension_weight(path);
        let sample_entropy = entropy(&bytes);
        samples.push((bytes, weight, file_type_weight, sample_entropy));
    }
    let disk_speed = benchmark_target(target, cancel)?;
    let total_weight: f64 = samples.iter().map(|(_, weight, _, _)| weight).sum();
    let mut measurements = Vec::new();
    for level in LEVELS {
        let mut weighted_ratio = 0.0;
        let mut weighted_cpu = 0.0;
        let mut weighted_entropy = 0.0;
        let mut compressed_type_weight = 0.0;
        for (sample, weight, file_type_weight, sample_entropy) in &samples {
            check_cancel(cancel)?;
            let start = Instant::now();
            let compressed = zstd::bulk::compress(sample, level)?;
            let seconds = start.elapsed().as_secs_f64().max(0.000_001);
            weighted_ratio += weight * compressed.len() as f64 / sample.len() as f64;
            weighted_cpu += weight * seconds / sample.len() as f64;
            weighted_entropy += weight * sample_entropy;
            if *file_type_weight >= 0.98 {
                compressed_type_weight += weight;
            }
        }
        let ratio = weighted_ratio / total_weight;
        let cpu_seconds_per_byte = weighted_cpu / total_weight;
        let avg_entropy = weighted_entropy / total_weight;
        let m = Measurement {
            level,
            ratio,
            cpu_seconds_per_byte,
        };
        let single_mib_s = (1.0 / cpu_seconds_per_byte.max(1e-12)) / (1024.0 * 1024.0);
        let est_parallel_mib_s =
            (1.0 / estimated_cpu_seconds_per_byte(&m, workers).max(1e-12)) / (1024.0 * 1024.0);
        crate::diag::log_info(
            "adaptive",
            format!(
                "Measured zstd level={level} ratio={ratio:.4} entropy={avg_entropy:.3} single_mib_s={single_mib_s:.2} est_parallel_mib_s={est_parallel_mib_s:.2} ext_compressed_share={:.2}",
                compressed_type_weight / total_weight
            ),
        );
        measurements.push(m);
        if level == 1 && (ratio >= 0.98 || (ratio >= 0.96 && avg_entropy >= 7.85)) {
            crate::diag::log_info(
                "adaptive",
                format!(
                    "Incompressible payload detected (ratio={ratio:.4}, entropy={avg_entropy:.3}); selecting fast level={INCOMPRESSIBLE_FAST_LEVEL}"
                ),
            );
            return Ok(AdaptiveCompressionPlan {
                level: INCOMPRESSIBLE_FAST_LEVEL,
                estimated_ratio: ratio.clamp(0.05, 1.005),
            });
        }
    }
    let chosen = choose_level(&measurements, disk_speed, workers);
    let estimated_ratio = measurements
        .iter()
        .find(|m| m.level == chosen)
        .map(|m| m.ratio)
        .unwrap_or(1.0)
        .clamp(0.05, 1.005);
    crate::diag::log_info(
        "adaptive",
        format!(
            "Chosen zstd level={chosen} workers={workers} target_mib_s={:.2} est_ratio={estimated_ratio:.4}",
            disk_speed / (1024.0 * 1024.0)
        ),
    );
    Ok(AdaptiveCompressionPlan {
        level: chosen,
        estimated_ratio,
    })
}

#[cfg(test)]
pub(super) fn select_level(
    files: &[(String, PathBuf, u64)],
    target: &Path,
    workers: u32,
    cancel: Option<&AtomicBool>,
) -> Result<i32> {
    select_level_plan(files, target, workers, cancel).map(|plan| plan.level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_smaller_archive_only_when_time_is_close_and_gain_is_meaningful() {
        let measurements = [
            Measurement {
                level: 1,
                ratio: 0.9,
                cpu_seconds_per_byte: 0.1,
            },
            Measurement {
                level: 6,
                ratio: 0.5,
                cpu_seconds_per_byte: 0.3,
            },
        ];
        // Very fast target (100 B/s): CPU bound -> stay at level 1
        assert_eq!(choose_level(&measurements, 100.0, 1), 1);
        // Slow target (1 B/s): plenty of CPU headroom and 40% space gain -> upgrade to level 6
        assert_eq!(choose_level(&measurements, 1.0, 1), 6);

        // Negligible space gain (< 1.5%) stays at level 1 even on slow target
        let small_gain = [
            Measurement {
                level: 1,
                ratio: 0.900,
                cpu_seconds_per_byte: 0.1,
            },
            Measurement {
                level: 3,
                ratio: 0.892,
                cpu_seconds_per_byte: 0.12,
            },
        ];
        assert_eq!(choose_level(&small_gain, 1.0, 4), 1);
    }

    #[test]
    fn benchmark_cleans_up_and_sampling_covers_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.bin");
        let mut content = vec![0; SLICE_BYTES * 4];
        content[SLICE_BYTES * 3..].fill(42);
        std::fs::write(&path, &content).unwrap();
        let sampled = sample_file(&path, content.len() as u64).unwrap();
        assert_eq!(
            &sampled[sampled.len() - SLICE_BYTES..],
            &content[SLICE_BYTES * 3..]
        );
        assert!(benchmark_target(dir.path(), None).unwrap() > 0.0);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn incompressible_data_selects_fast_level_and_cancel_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        for ext in ["zip", "cak"] {
            let path = dir.path().join(format!("random.{ext}"));
            let mut data = vec![0u8; 512 * 1024];
            let mut state = 123456789u64;
            for byte in &mut data {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                *byte = state as u8;
            }
            std::fs::write(&path, &data).unwrap();
            let files = vec![(format!("random.{ext}"), path, data.len() as u64)];
            assert_eq!(
                select_level(&files, dir.path(), 2, None).unwrap(),
                INCOMPRESSIBLE_FAST_LEVEL
            );
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        let cancel = AtomicBool::new(true);
        let path = dir.path().join("random.zip");
        let files = vec![("random.zip".to_owned(), path, 512 * 1024)];
        assert!(matches!(
            select_level(&files, dir.path(), 2, Some(&cancel)),
            Err(ColdShelfError::Cancelled)
        ));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        assert!(select_level(&files, &dir.path().join("missing"), 2, None).is_err());
    }
}
