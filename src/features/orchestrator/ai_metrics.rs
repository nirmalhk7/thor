use super::ai;
use super::{
    checked_opt, ok, opt_str, req, reqv, stream_chunks_from_tamper, AppState, FeatureEngine, Value,
};

pub(in crate::features) fn cache_hit_ledger(f: &FeatureEngine, p: &Value) -> Result<Value, String> {
    if let Some(usage) = p.get("usage").cloned() {
        let model = opt_str(p, "model").unwrap_or_else(|| "gpt-4o".into());
        let key = opt_str(p, "key").unwrap_or_else(|| "usage".into());
        let ev = ai::AiEngine::cache_hit_event_from_usage(&usage, &model, &key);
        ok(f.ai().cache_hit_ledger(&[ev]))
    } else {
        ok(f.ai().cache_hit_ledger(&reqv(p, "events")?))
    }
}

pub(in crate::features) fn token_waste_auditor(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    ok(f.ai().token_waste_auditor(&reqv(p, "segments")?))
}

pub(in crate::features) fn streaming_slo_gates(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    let from_tamper = checked_opt::<bool>(p, "from_tamper")?.unwrap_or(false);
    let from_active_tab = checked_opt::<bool>(p, "from_active_tab")?.unwrap_or(false);
    let waterfall = if let Some(waterfall) = checked_opt::<ai::StreamWaterfall>(p, "waterfall")? {
        Some(waterfall)
    } else if from_tamper || from_active_tab {
        let chunks = stream_chunks_from_tamper(AppState::global().tamper().get_history());
        Some(f.ai().streaming_waterfall(&chunks))
    } else {
        None
    };
    let ttft_budget_ms = checked_opt(p, "ttft_budget_ms")?.unwrap_or(500);
    let min_tokens_per_sec = checked_opt(p, "min_tokens_per_sec")?.unwrap_or(20.0);
    let max_gap_budget_ms = checked_opt(p, "max_gap_budget_ms")?.unwrap_or(200);
    let input = if let Some(waterfall) = waterfall {
        if waterfall.total_tokens == 0 {
            return Err("Insufficient streaming evidence: the waterfall has no tokens.".into());
        }
        ai::StreamingSloInput {
            ttft_ms: waterfall.ttft_ms,
            tokens_per_sec: waterfall.tokens_per_sec,
            max_gap_ms: waterfall.max_gap_ms,
            ttft_budget_ms,
            min_tokens_per_sec,
            max_gap_budget_ms,
        }
    } else if let Some(input) = checked_opt::<ai::StreamingSloInput>(p, "input")? {
        input
    } else {
        ai::StreamingSloInput {
            ttft_ms: req(p, "ttft_ms")?,
            tokens_per_sec: req(p, "tokens_per_sec")?,
            max_gap_ms: req(p, "max_gap_ms")?,
            ttft_budget_ms,
            min_tokens_per_sec,
            max_gap_budget_ms,
        }
    };
    if input.tokens_per_sec < 0.0 || input.min_tokens_per_sec < 0.0 {
        return Err("tokens_per_sec and min_tokens_per_sec must be non-negative.".into());
    }
    ok(f.ai().streaming_slo_gates(&input))
}

pub(in crate::features) fn router_decision_trace(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    ok(f.ai().router_decision_trace(&reqv(p, "decisions")?))
}

pub(in crate::features) fn protocol_quirk_diff(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    ok(f.ai().protocol_quirk_diff(&reqv(p, "samples")?))
}

pub(in crate::features) fn local_cloud_parity(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    ok(f.ai().local_cloud_parity(&reqv(p, "runs")?))
}
