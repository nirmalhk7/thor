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
    let threshold = opt(p, "threshold").unwrap_or(0.01);
    let masks = checked_opt::<Vec<qa::MaskRegion>>(p, "mask_regions")?.unwrap_or_default();
    if masks.is_empty() {
        return ok(f.qa().visual_regression(&baseline, &candidate, threshold));
    }
    let width = req(p, "width")?;
    if width == 0 {
        return Err("Image width must be positive when mask regions are supplied.".into());
    }
    ok(f.qa()
        .visual_regression_masked(&baseline, &candidate, width, threshold, &masks))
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
    let budgets = req(p, "budgets")?;
    let thresholds = p["budgets"]
        .as_object()
        .ok_or("Expected a browser-vitals budget object.")?;
    for (field, value) in thresholds {
        if !value.is_null()
            && !matches!(
                field.as_str(),
                "max_lcp_ms" | "max_inp_ms" | "max_cls" | "max_tbt_ms" | "max_ttfb_ms"
            )
        {
            return Err(format!("Unsupported Real Vitals Gates threshold: {field}."));
        }
    }
    ok(f.qa().vitals_gate(&req(p, "vitals")?, &budgets))
}
