use super::{BrowserMetrics, PerformanceBudgets, QaEngine, VitalsGateResult};

impl QaEngine {
    // 6. Real Vitals Gates --------------------------------------------------
    pub fn vitals_gate(
        &self,
        vitals: &BrowserMetrics,
        budgets: &PerformanceBudgets,
    ) -> VitalsGateResult {
        let checks = [
            ("LCP", vitals.lcp_ms, budgets.max_lcp_ms),
            ("INP", vitals.inp_ms, budgets.max_inp_ms),
            ("CLS", vitals.cls, budgets.max_cls),
            ("TBT", vitals.tbt_ms, budgets.max_tbt_ms),
            ("TTFB", vitals.ttfb_ms, budgets.max_ttfb_ms),
        ];
        if vitals.synthetic {
            return VitalsGateResult {
                passed: false,
                failures: vec!["Insufficient evidence: supply measured browser vitals.".into()],
            };
        }
        if checks.iter().all(|(_, _, budget)| budget.is_none()) {
            return VitalsGateResult {
                passed: false,
                failures: vec!["Insufficient evidence: set a supported vitals threshold.".into()],
            };
        }
        let failures: Vec<_> = checks
            .into_iter()
            .filter_map(|(name, actual, budget)| {
                let budget = budget?;
                (actual > budget).then(|| format!("{name} {actual:.1} > budget {budget:.1}"))
            })
            .collect();
        VitalsGateResult {
            passed: failures.is_empty(),
            failures,
        }
    }
}
