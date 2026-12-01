use super::{dhash, MaskRegion, QaEngine, VisualDiff};

impl QaEngine {
    // 3. Visual Regression --------------------------------------------------
    /// Compare two equal-length grayscale buffers and their dHash fingerprints.
    pub fn visual_regression(
        &self,
        baseline: &[u8],
        candidate: &[u8],
        threshold: f64,
    ) -> Result<VisualDiff, String> {
        self.visual_regression_masked(baseline, candidate, 0, threshold, &[])
    }

    /// Compare equal-length grayscale buffers, clipping mask rectangles to the
    /// image dimensions. With masks present, width must describe a full row.
    pub fn visual_regression_masked(
        &self,
        baseline: &[u8],
        candidate: &[u8],
        width: usize,
        threshold: f64,
        mask_regions: &[MaskRegion],
    ) -> Result<VisualDiff, String> {
        if baseline.len() != candidate.len() {
            return Err(
                "Image dimension mismatch: baseline and candidate have different pixel counts."
                    .into(),
            );
        }
        if baseline.is_empty() {
            return Err("Insufficient visual evidence: the images contain no pixels.".into());
        }

        let mut masked = Vec::new();
        if !mask_regions.is_empty() {
            if width == 0 || baseline.len() % width != 0 {
                return Err(
                    "Image width must be positive and divide the pixel count into full rows."
                        .into(),
                );
            }
            masked.resize(baseline.len(), false);
            let height = baseline.len() / width;
            for region in mask_regions {
                let left = region.x.min(width);
                let right = region.x.saturating_add(region.width).min(width);
                let bottom = region.y.saturating_add(region.height).min(height);
                for row in region.y.min(height)..bottom {
                    let row_start = row * width;
                    masked[row_start + left..row_start + right].fill(true);
                }
            }
        }

        let masked_pixels = masked.iter().filter(|&&pixel| pixel).count();
        let compared = baseline.len() - masked_pixels;
        if compared == 0 {
            return Err("Insufficient visual evidence: every pixel is masked.".into());
        }
        let diff_pixels = baseline
            .iter()
            .zip(candidate)
            .enumerate()
            .filter(|(index, (a, b))| {
                !masked.get(*index).copied().unwrap_or(false) && a.abs_diff(**b) > 8
            })
            .count();
        let pixel_diff_ratio = diff_pixels as f64 / compared as f64;
        let perceptual_distance = (dhash(baseline) ^ dhash(candidate)).count_ones();
        Ok(VisualDiff {
            pixel_diff_ratio,
            perceptual_distance,
            passed: pixel_diff_ratio <= threshold,
            masked_pixels,
        })
    }
}
