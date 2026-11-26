//! Quantized 0/1 knapsack and greedy max-count packing solvers.

use super::SizedGameCandidate;

const KNAPSACK_BUCKETS: usize = 2000;

/// Quantized 0/1 Knapsack selecting items maximizing utilized bytes without exceeding `budget`.
pub(crate) fn knapsack_maximize_bytes<'a>(
    items: &[&'a SizedGameCandidate],
    budget: u64,
) -> Vec<&'a SizedGameCandidate> {
    let eligible: Vec<&SizedGameCandidate> = items
        .iter()
        .copied()
        .filter(|c| c.required_bytes_with_margin <= budget && c.required_bytes_with_margin > 0)
        .collect();
    if eligible.is_empty() || budget == 0 {
        return Vec::new();
    }

    let unit = (budget / KNAPSACK_BUCKETS as u64).max(1);
    let max_cap = (budget / unit).min(KNAPSACK_BUCKETS as u64) as usize;
    if max_cap == 0 {
        return Vec::new();
    }

    let n = eligible.len();
    let weights: Vec<usize> = eligible
        .iter()
        .map(|c| {
            c.required_bytes_with_margin
                .div_ceil(unit)
                .clamp(1, max_cap as u64) as usize
        })
        .collect();

    let mut dp = vec![0u64; max_cap + 1];
    let mut keep = vec![vec![false; max_cap + 1]; n];

    for (i, item) in eligible.iter().enumerate() {
        let w = weights[i];
        let val = item.required_bytes_with_margin;
        for cap in (w..=max_cap).rev() {
            let cand_val = dp[cap - w].saturating_add(val);
            if cand_val > dp[cap] {
                dp[cap] = cand_val;
                keep[i][cap] = true;
            }
        }
    }

    let mut chosen = Vec::new();
    let mut cap = max_cap;
    let mut running_bytes = 0u64;
    for i in (0..n).rev() {
        if keep[i][cap] {
            let candidate = eligible[i];
            if running_bytes.saturating_add(candidate.required_bytes_with_margin) <= budget {
                running_bytes = running_bytes.saturating_add(candidate.required_bytes_with_margin);
                chosen.push(candidate);
                cap = cap.saturating_sub(weights[i]);
            }
        }
    }
    chosen.reverse();
    chosen
}

pub(crate) fn greedy_max_count<'a>(
    items: &[&'a SizedGameCandidate],
    budget: u64,
) -> Vec<&'a SizedGameCandidate> {
    let mut sorted: Vec<&SizedGameCandidate> = items
        .iter()
        .copied()
        .filter(|c| c.required_bytes_with_margin <= budget)
        .collect();
    sorted.sort_by_key(|c| (c.required_bytes_with_margin, c.game.title.to_lowercase()));

    let mut chosen = Vec::new();
    let mut used = 0u64;
    for item in sorted {
        if used.saturating_add(item.required_bytes_with_margin) <= budget {
            used = used.saturating_add(item.required_bytes_with_margin);
            chosen.push(item);
        }
    }
    chosen
}
