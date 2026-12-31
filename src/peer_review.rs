// Taiwan structural peer-review (external review) MIT screening model.
// Original code and checklist. Screening heuristics reference publicly
// published Taipei/Kaohsiung special-structure review principles (height
// >= 50 m, long span, deep excavation, liquefaction/fault, non-code system)
// as factual thresholds only; no regulation text is reproduced. This tool
// does NOT perform the statutory review, does not approve a design, and
// cannot replace the commissioned review body or licensed engineers.
// Missing evidence is cannot_judge, never a pass.
use axum::{http::StatusCode, response::{IntoResponse, Json}};
use serde::Deserialize;

pub const MODEL_ID: &str = "tw-structural-peer-review-mit";
pub const MODEL_VERSION: &str = "0.1.0";

fn err422(msg: String) -> axum::response::Response {
    (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({
        "status": "cannot_judge", "error": msg,
        "note_zh": "輸入不足或不合法，無法判讀；cannot_judge 不代表免外審、安全或合格。",
        "note_en": "Insufficient or invalid input; cannot_judge never means exempt, safe, or approved."
    }))).into_response()
}

#[derive(Deserialize, Default)]
pub struct Docs {
    #[serde(default)] pub structural_report: Option<bool>,
    #[serde(default)] pub geotech_report: Option<bool>,
    #[serde(default)] pub drawings: Option<bool>,
    #[serde(default)] pub analysis_model: Option<bool>,
    #[serde(default)] pub wind_report: Option<bool>,
    #[serde(default)] pub foundation_design: Option<bool>,
    #[serde(default)] pub construction_sequence: Option<bool>,
    #[serde(default)] pub independent_check: Option<bool>,
}

#[derive(Deserialize)]
pub struct ReviewInput {
    pub stories: u32,
    pub height_m: f64,
    /// rc | steel | src | masonry | timber | other
    #[serde(default = "d_sys")] pub structural_system: String,
    #[serde(default)] pub max_span_m: Option<f64>,
    #[serde(default)] pub excavation_depth_m: Option<f64>,
    #[serde(default)] pub basement_levels: Option<u32>,
    #[serde(default)] pub high_liquefaction: bool,
    #[serde(default)] pub active_fault_zone: bool,
    #[serde(default)] pub non_code_system: bool,
    #[serde(default)] pub transfer_structure: bool,
    #[serde(default)] pub soft_story: bool,
    #[serde(default)] pub torsional_irregularity: bool,
    #[serde(default)] pub setback: bool,
    #[serde(default)] pub isolation_or_damping: bool,
    #[serde(default)] pub period_s: Option<f64>,
    #[serde(default)] pub max_drift_ratio: Option<f64>,
    #[serde(default)] pub modal_mass_participation_pct: Option<f64>,
    #[serde(default)] pub torsion_ratio: Option<f64>,
    #[serde(default)] pub docs: Docs,
}
fn d_sys() -> String { "rc".into() }

pub fn assess(inp: &ReviewInput) -> Result<serde_json::Value, String> {
    if inp.stories == 0 || inp.stories > 200 { return Err("stories must be 1..=200".into()); }
    if !(inp.height_m > 0.0 && inp.height_m <= 1000.0) { return Err("height_m must be in (0,1000]".into()); }
    for (name, v) in [("max_span_m", inp.max_span_m), ("excavation_depth_m", inp.excavation_depth_m),
        ("period_s", inp.period_s), ("max_drift_ratio", inp.max_drift_ratio),
        ("modal_mass_participation_pct", inp.modal_mass_participation_pct), ("torsion_ratio", inp.torsion_ratio)] {
        if let Some(x) = v { if !(x.is_finite() && x >= 0.0) { return Err(format!("{name} invalid")); } }
    }
    let mut triggers: Vec<serde_json::Value> = vec![];
    let mut add = |code: &str, zh: &str, en: &str, basis: &str| {
        triggers.push(serde_json::json!({"code": code, "zh": zh, "en": en, "basis": basis}));
    };
    if inp.height_m >= 50.0 { add("height_ge_50m", "高度達50公尺以上", "Height >= 50 m", "Taipei/Kaohsiung special-structure review principles (public)"); }
    let span_limit = if inp.structural_system == "rc" { 15.0 } else { 20.0 };
    if let Some(s) = inp.max_span_m { if s >= span_limit { add("long_span", "大跨度", "Long span", "RC >=15 m / prestressed-precast >=20 m screening"); } }
    if let Some(d) = inp.excavation_depth_m { if d >= 9.0 { add("deep_excavation", "地下開挖深度達9公尺以上", "Excavation depth >= 9 m", "Taipei principle screening"); } }
    if inp.high_liquefaction { add("high_liquefaction", "高度土壤液化潛勢區", "High liquefaction potential", "Taipei principle screening"); }
    if inp.active_fault_zone { add("active_fault", "活動斷層／地質敏感區", "Active fault / geologic sensitive zone", "Kaohsiung principle screening"); }
    if inp.non_code_system { add("non_code_system", "基本結構系統非規範所列系統", "Structural system outside code-listed systems", "Taipei/Kaohsiung principle screening"); }
    if inp.transfer_structure { add("transfer", "轉換結構（特殊行為，建議外審關注）", "Transfer structure (review attention)", "heuristic, not a statutory trigger by itself"); }
    if inp.isolation_or_damping { add("isolation_damping", "隔震／消能系統（特殊行為，建議外審關注）", "Isolation/damping system (review attention)", "heuristic"); }

    let statutory = triggers.iter().any(|t| !matches!(t["code"].as_str(), Some("transfer") | Some("isolation_damping")));
    let screening = if statutory { "likely_required" } else if !triggers.is_empty() { "review_attention" } else { "no_trigger_found" };

    // Document completeness: unknown (None) is cannot_judge, not present.
    let doc_items: [(&str, Option<bool>); 8] = [
        ("structural_report", inp.docs.structural_report),
        ("geotech_report", inp.docs.geotech_report),
        ("drawings", inp.docs.drawings),
        ("analysis_model", inp.docs.analysis_model),
        ("wind_report", inp.docs.wind_report),
        ("foundation_design", inp.docs.foundation_design),
        ("construction_sequence", inp.docs.construction_sequence),
        ("independent_check", inp.docs.independent_check),
    ];
    let present = doc_items.iter().filter(|(_, v)| *v == Some(true)).count();
    let absent: Vec<&str> = doc_items.iter().filter(|(_, v)| *v == Some(false)).map(|(k, _)| *k).collect();
    let unknown: Vec<&str> = doc_items.iter().filter(|(_, v)| v.is_none()).map(|(k, _)| *k).collect();
    let completeness = present as f64 / doc_items.len() as f64;

    let mut findings: Vec<serde_json::Value> = vec![];
    let mut find = |sev: &str, code: &str, zh: String, en: String| {
        findings.push(serde_json::json!({"severity": sev, "code": code, "zh": zh, "en": en}));
    };
    if !absent.is_empty() { find("major", "missing_docs", format!("缺少文件：{}", absent.join(", ")), format!("Missing documents: {}", absent.join(", "))); }
    if !unknown.is_empty() { find("cannot_judge", "unknown_docs", format!("文件狀態未知（cannot_judge）：{}", unknown.join(", ")), format!("Document status unknown (cannot_judge): {}", unknown.join(", "))); }
    if inp.soft_story { find("major", "soft_story", "軟弱層：外審應檢核勁度/強度不連續與放大設計".into(), "Soft story: review stiffness/strength discontinuity".into()); }
    if inp.torsional_irregularity { find("major", "torsion", "扭轉不規則：檢核意外扭矩與邊緣位移放大".into(), "Torsional irregularity: check accidental torsion".into()); }
    if inp.setback { find("minor", "setback", "退縮/立面不規則：檢核質量/勁度突變".into(), "Setback: check mass/stiffness change".into()); }
    // Empirical period sanity (heuristic only): T ~ 0.1*N for tall frames.
    let t_emp = 0.1 * inp.stories as f64;
    if let Some(t) = inp.period_s {
        let ratio = t / t_emp;
        if !(0.5..=2.0).contains(&ratio) {
            find("major", "period_sanity", format!("基本週期 {t:.2}s 與經驗值 {t_emp:.2}s 比值 {ratio:.2} 偏離，模型假設須說明"), format!("Period {t:.2}s vs empirical {t_emp:.2}s ratio {ratio:.2}; explain model assumptions"));
        }
    } else {
        find("cannot_judge", "period_missing", "未提供基本週期，模型合理性 cannot_judge".into(), "No period supplied; model plausibility cannot_judge".into());
    }
    if let Some(d) = inp.max_drift_ratio {
        if d > 0.02 { find("major", "drift", format!("層間位移角 {d:.4} 超過 0.02 篩選門檻（非規範判定）"), format!("Drift {d:.4} above 0.02 screening threshold (not a code verdict)")); }
    }
    if let Some(m) = inp.modal_mass_participation_pct {
        if m < 90.0 { find("major", "modal_mass", format!("振態質量參與 {m:.1}% 低於 90% 篩選門檻"), format!("Modal mass participation {m:.1}% below 90% screening threshold")); }
    }
    if let Some(tr) = inp.torsion_ratio {
        if tr > 1.2 { find("major", "torsion_ratio", format!("扭轉比 {tr:.2} 超過 1.2 篩選門檻"), format!("Torsion ratio {tr:.2} above 1.2 screening threshold")); }
    }
    let readiness = if statutory && completeness < 1.0 { "not_ready" }
        else if findings.iter().any(|f| f["severity"] == "major") { "findings_to_resolve" }
        else if !unknown.is_empty() { "cannot_judge" } else { "ready_for_review_submission" };

    Ok(serde_json::json!({
        "model": MODEL_ID, "version": MODEL_VERSION, "licence": "MIT", "creator": "HHHuang",
        "screening": screening,
        "screening_zh": match screening { "likely_required" => "可能須委託結構外審（依地方原則篩選，最終由主管機關認定）", "review_attention" => "未觸發法定篩選門檻，但有特殊行為建議外審關注", _ => "未發現篩選觸發條件（不代表免外審或安全）" },
        "triggers": triggers,
        "document_completeness": (completeness * 1000.0).round() / 1000.0,
        "documents_present": present, "documents_total": doc_items.len(),
        "documents_absent": absent, "documents_unknown_cannot_judge": unknown,
        "findings": findings,
        "readiness": readiness,
        "empirical_period_s": (t_emp * 100.0).round() / 100.0,
        "checklist_zh": ["載重路徑與結構系統", "耐震設計與動力分析模型驗證", "風力與風洞/舒適度（超高層）", "基礎與大地工程/液化", "材料與接頭細部", "施工順序與臨時支撐", "非結構構件", "審查獨立性（原設計人不得參與審查）"],
        "limits_zh": "本工具僅為外審觸發篩選與送審前檢核，非委託審查本身、不核准設計；是否須外審由地方主管機關依最新原則認定，審查由合格審查機關/團體與執照技師執行。cannot_judge 不代表免外審、安全或合格。",
        "limits_en": "Screening and pre-submission check only; not the statutory review and not an approval. The local authority decides applicability; commissioned reviewers and licensed engineers perform the review. cannot_judge never means exempt, safe, or approved."
    }))
}

pub async fn api_info() -> impl IntoResponse {
    Json(serde_json::json!({
        "model": MODEL_ID, "version": MODEL_VERSION, "licence": "MIT", "creator": "HHHuang",
        "description_zh": "台灣專用結構外審篩選 MIT 模型：依台北/高雄特殊結構委託審查原則公開門檻（高度50m、大跨度、深開挖、液化/斷層、非規範系統）篩選，含文件完整度、模型合理性與送審檢核清單。",
        "description_en": "Taiwan structural peer-review screening MIT model using published Taipei/Kaohsiung thresholds, document completeness, and model-plausibility checks.",
        "endpoint": "POST /api/peer-review/assess",
        "benchmark": "docs/BENCHMARK-PEER-REVIEW.md (Taipei 101 / Ohtori 20-story / low-rise cases)",
        "limits": "cannot_judge never means exempt, safe, or approved; not the statutory review."
    }))
}

pub async fn api_assess(Json(inp): Json<ReviewInput>) -> axum::response::Response {
    match assess(&inp) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err422(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> ReviewInput {
        ReviewInput { stories: 4, height_m: 14.0, structural_system: "rc".into(), max_span_m: Some(8.0),
            excavation_depth_m: Some(3.0), basement_levels: Some(1), high_liquefaction: false,
            active_fault_zone: false, non_code_system: false, transfer_structure: false,
            soft_story: false, torsional_irregularity: false, setback: false,
            isolation_or_damping: false, period_s: Some(0.4), max_drift_ratio: Some(0.005),
            modal_mass_participation_pct: Some(95.0), torsion_ratio: Some(1.05),
            docs: Docs { structural_report: Some(true), geotech_report: Some(true), drawings: Some(true),
                analysis_model: Some(true), wind_report: Some(true), foundation_design: Some(true),
                construction_sequence: Some(true), independent_check: Some(true) } }
    }
    #[test]
    fn low_rise_no_trigger() {
        let v = assess(&base()).unwrap();
        assert_eq!(v["screening"], "no_trigger_found");
        assert_eq!(v["readiness"], "ready_for_review_submission");
    }
    #[test]
    fn taipei101_like_triggers() {
        let mut i = base(); i.stories = 101; i.height_m = 508.0; i.isolation_or_damping = true; i.period_s = Some(6.7);
        let v = assess(&i).unwrap();
        assert_eq!(v["screening"], "likely_required");
    }
    #[test]
    fn missing_docs_cannot_judge_not_pass() {
        let mut i = base(); i.height_m = 80.0; i.docs = Docs::default();
        let v = assess(&i).unwrap();
        assert_eq!(v["screening"], "likely_required");
        assert_eq!(v["readiness"], "not_ready");
        assert!(v["documents_unknown_cannot_judge"].as_array().unwrap().len() == 8);
    }
    #[test]
    fn invalid_input_rejected() {
        let mut i = base(); i.height_m = 0.0;
        assert!(assess(&i).is_err());
    }
}
