use super::qa;
use super::{checked_opt, json, ok, op, opt, opt_str, req, reqv, str_req, FeatureEngine, Value};

pub(in crate::features) fn resilient_locators(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    ok(f.qa().rank_locators(&req(p, "signals")?))
}

pub(in crate::features) fn flake_radar(f: &FeatureEngine, p: &Value) -> Result<Value, String> {
    if let Some(scenario) = opt::<crate::load::ThorScenario>(p, "scenario") {
        ok(f.qa()
            .flake_radar_replay(&scenario, opt(p, "n").unwrap_or(3)))
    } else {
        ok(f.qa().flake_radar(
            opt_str(p, "test").unwrap_or_default().as_str(),
            &reqv(p, "results")?,
        ))
    }
}

pub(in crate::features) fn visual_regression(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    let baseline: Vec<u8> = req(p, "baseline")?;
    let candidate: Vec<u8> = req(p, "candidate")?;
    let threshold = checked_opt(p, "threshold")?.unwrap_or(0.01);
    match checked_opt::<Vec<qa::MaskRegion>>(p, "mask_regions")? {
        Some(masks) => ok(f.qa().visual_regression_masked(
            &baseline,
            &candidate,
            checked_opt(p, "width")?.unwrap_or(0),
            threshold,
            &masks,
        )?),
        None => ok(f.qa().visual_regression(&baseline, &candidate, threshold)?),
    }
}

pub(in crate::features) fn identity_fixtures(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    match op(p) {
        "add" => {
            let fixture: qa::IdentityFixture = req(p, "fixture")?;
            let name = fixture.name.clone();
            f.qa().add_fixture(fixture);
            ok(json!({ "setup": f.qa().fixture_setup_script(&name) }))
        }
        _ => {
            let name = str_req(p, "name")?;
            let setup = f.qa().fixture_setup_script(name).ok_or_else(|| {
                format!(
                    "Identity fixture {name:?} was not found. Check the fixture name or add it first."
                )
            })?;
            ok(json!({ "setup": setup }))
        }
    }
}

pub(in crate::features) fn data_driven_scenarios(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    ok(f.qa()
        .expand_data_driven(str_req(p, "template")?, &reqv(p, "dataset")?))
}

pub(in crate::features) fn real_vitals_gates(
    f: &FeatureEngine,
    p: &Value,
) -> Result<Value, String> {
    let vitals: crate::load::BrowserMetrics = req(p, "vitals")?;
    let raw = req::<serde_json::Map<String, Value>>(p, "budgets")?;
    for name in raw.keys() {
        if !matches!(
            name.as_str(),
            "max_lcp_ms" | "max_inp_ms" | "max_cls" | "max_tbt_ms" | "max_ttfb_ms"
        ) {
            return Err(format!("Unsupported Real Vitals Gates threshold: {name}"));
        }
    }
    let report = f.qa().vitals_gate(&vitals, &req(p, "budgets")?);
    if report.checked == 0 {
        let reason = if vitals.synthetic {
            "Insufficient evidence: supply measured browser vitals."
        } else {
            "Insufficient evidence: supply at least one supported vitals threshold."
        };
        return Err(reason.into());
    }
    ok(report)
}
