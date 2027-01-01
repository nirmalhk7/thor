use super::{dhash, MaskRegion, QaEngine, VisualDiff};

impl QaEngine {
    // 3. Visual Regression --------------------------------------------------
    /// Compare two pixel buffers (grayscale bytes) plus their dHash
    /// perceptual fingerprints. Returns pixel diff ratio, Hamming distance and a
    /// pass/fail against `threshold` (max allowed pixel diff ratio).
    pub fn visual_regression(
        &self,
        baseline: &[u8],
        candidate: &[u8],
        threshold: f64,
    ) -> VisualDiff {
        compare_pixels(baseline, candidate, threshold, &[])
    }

    /// Visual regression with masked regions: pixels covered by any
    /// [`MaskRegion`] (e.g. resolved from a dynamic selector's bounding box) are
    /// excluded from the diff so volatile content — timestamps, avatars, ads —
    /// does not fail the comparison. `width` is the row stride of the grayscale
    /// buffers.
    pub fn visual_regression_masked(
        &self,
        baseline: &[u8],
        candidate: &[u8],
        width: usize,
        threshold: f64,
        mask_regions: &[MaskRegion],
    ) -> VisualDiff {
        if width == 0 || mask_regions.is_empty() {
            return self.visual_regression(baseline, candidate, threshold);
        }
        let mut masked: Vec<bool> = vec![false; baseline.len().min(candidate.len())];
        for region in mask_regions {
            let end = region.x.saturating_add(region.width);
            for row in masked.chunks_mut(width).skip(region.y).take(region.height) {
                if let Some(pixels) = row.get_mut(region.x..end.min(row.len())) {
                    pixels.fill(true);
                }
            }
        }
        compare_pixels(baseline, candidate, threshold, &masked)
    }
}

fn compare_pixels(
    baseline: &[u8],
    candidate: &[u8],
    threshold: f64,
    masked: &[bool],
) -> VisualDiff {
    let masked_pixels = masked.iter().filter(|excluded| **excluded).count();
    let compared_pixels = baseline.len().min(candidate.len()) - masked_pixels;
    let diff_pixels = baseline
        .iter()
        .zip(candidate)
        .enumerate()
        .filter(|(i, (a, b))| !masked.get(*i).copied().unwrap_or(false) && a.abs_diff(**b) > 8)
        .count();
    let size_penalty = baseline.len().abs_diff(candidate.len());
    let denominator = compared_pixels + size_penalty;
    let pixel_diff_ratio = (diff_pixels + size_penalty) as f64 / denominator.max(1) as f64;
    let perceptual_distance = (dhash(baseline) ^ dhash(candidate)).count_ones();
    VisualDiff {
        pixel_diff_ratio,
        perceptual_distance,
        passed: compared_pixels > 0 && pixel_diff_ratio <= threshold,
        compared_pixels,
        masked_pixels,
    }
}
