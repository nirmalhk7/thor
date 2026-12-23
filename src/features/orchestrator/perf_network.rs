use super::perf_features::{CompressionEntry, MediaResource};
use super::{checked_opt, ok, reqv, FeatureEngine, Value};

pub(in crate::features) fn conn_pool_inspector(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    ok(f.perf().conn_pool_inspect(&reqv(p, "entries")?))
}

pub(in crate::features) fn http3_path_audit(f: &FeatureEngine, p: &Value) -> Result<Value, String> {
    ok(f.perf().http3_path_audit(&reqv(p, "samples")?))
}

pub(in crate::features) fn compression_budget(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    let entries = reqv::<CompressionEntry>(p, "entries")?;
    if entries.iter().all(|entry| entry.transfer_bytes == 0) {
        return Err(
            "Insufficient evidence: record at least one entry with transferred bytes.".into(),
        );
    }
    let max_inflation_ratio = checked_opt::<Option<f64>>(p, "max_inflation_ratio")?
        .flatten()
        .unwrap_or(4.0);
    ok(f.perf().compression_budget(&entries, max_inflation_ratio))
}

pub(in crate::features) fn media_weight_gate(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    let resources = reqv::<MediaResource>(p, "resources")?;
    if resources.is_empty() {
        return Err(
            "Insufficient evidence: supply captured resources to check media weight.".into(),
        );
    }
    let max_image_bytes = checked_opt::<Option<u64>>(p, "max_image_bytes")?
        .flatten()
        .unwrap_or(1_500_000);
    let max_video_bytes = checked_opt::<Option<u64>>(p, "max_video_bytes")?
        .flatten()
        .unwrap_or(5_000_000);
    let max_lcp_media_bytes = checked_opt::<Option<u64>>(p, "max_lcp_media_bytes")?
        .flatten()
        .unwrap_or(500_000);
    ok(f.perf().media_weight_gate(
        &resources,
        max_image_bytes,
        max_video_bytes,
        max_lcp_media_bytes,
    ))
}
