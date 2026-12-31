// OpenSees external-engine reference integration.
//
// IMPORTANT (licence / IP): OpenSees is NOT MIT-licensed and is NOT bundled,
// copied, or redistributed by this MIT project. This module only (a) cites
// OpenSees academically, (b) generates an original OpenSeesPy input script
// from caller-supplied shear-building parameters for the caller to run with
// their own lawfully obtained OpenSees/OpenSeesPy installation, and
// (c) summarises results the caller pastes back. No OpenSees source code,
// binaries, examples, or documentation text are included here.
use axum::{http::StatusCode, response::{IntoResponse, Json}};
use serde::Deserialize;

pub const CITATION: &str = "McKenna, F., Fenves, G. L., Scott, M. H., & Jeremic, B. (2000). Open System for Earthquake Engineering Simulation (OpenSees). Pacific Earthquake Engineering Research Center, University of California, Berkeley. https://opensees.berkeley.edu/";
pub const LICENSE_NOTE_ZH: &str = "OpenSees 非 MIT 授權，本專案未打包/複製/散布其程式碼或執行檔；其條款（加州大學校董會）大致為教育/研究/非營利非商業使用、其他單位僅內部使用，商業散布須另向加州大學取得授權。實際條款以官方網站最新公告為準，本說明非法律意見，授權狀態不明時為 cannot_judge。";
pub const LICENSE_NOTE_EN: &str = "OpenSees is NOT MIT-licensed and is not bundled, copied, or redistributed by this project. Its University of California Regents terms broadly allow educational/research/non-profit noncommercial use and internal use by other entities; commercial redistribution requires a separate UC licence. Verify current terms at the official site; this is not legal advice, and unclear licence status is cannot_judge.";

#[derive(Deserialize, Clone)]
#[allow(dead_code)]
pub struct Story {
    #[serde(default)]
    pub name: String,
    pub weight_kn: f64,
    pub height_m: f64,
    pub stiffness_kn_m: f64,
    #[serde(default)]
    pub yield_shear_kn: Option<f64>,
}

#[derive(Deserialize)]
pub struct ExportInput {
    pub stories: Vec<Story>,
    #[serde(default = "d_analysis")]
    pub analysis: String, // modal | pushover | time_history
    #[serde(default = "d_damping")]
    pub damping_pct: f64,
    #[serde(default = "d_hardening")]
    pub hardening_ratio: f64,
    #[serde(default = "d_target_drift")]
    pub target_drift_ratio: f64,
    #[serde(default)]
    pub dt_s: Option<f64>,
    #[serde(default)]
    pub accel_g: Vec<f64>,
}
fn d_analysis() -> String { "modal".into() }
fn d_damping() -> f64 { 5.0 }
fn d_hardening() -> f64 { 0.03 }
fn d_target_drift() -> f64 { 0.02 }

fn finite_pos(x: f64) -> bool { x.is_finite() && x > 0.0 }

pub fn validate(i: &ExportInput) -> Result<(), String> {
    if i.stories.is_empty() || i.stories.len() > 60 {
        return Err("cannot_judge: stories must contain 1..=60 entries".into());
    }
    let mut prev_h = 0.0;
    for (idx, s) in i.stories.iter().enumerate() {
        if !finite_pos(s.weight_kn) || !finite_pos(s.height_m) || !finite_pos(s.stiffness_kn_m) {
            return Err(format!("cannot_judge: story {} weight_kn/height_m/stiffness_kn_m must be positive finite", idx + 1));
        }
        if s.height_m <= prev_h {
            return Err(format!("cannot_judge: story {} height_m must increase upward (cumulative elevation)", idx + 1));
        }
        prev_h = s.height_m;
        if let Some(y) = s.yield_shear_kn {
            if !finite_pos(y) {
                return Err(format!("cannot_judge: story {} yield_shear_kn must be positive finite when given", idx + 1));
            }
        }
    }
    if !i.damping_pct.is_finite() || !(0.0..=50.0).contains(&i.damping_pct) {
        return Err("cannot_judge: damping_pct must be within 0..=50".into());
    }
    if !i.hardening_ratio.is_finite() || !(0.0..=0.5).contains(&i.hardening_ratio) {
        return Err("cannot_judge: hardening_ratio must be within 0..=0.5".into());
    }
    match i.analysis.as_str() {
        "modal" | "pushover" => {}
        "time_history" => {
            let dt = i.dt_s.unwrap_or(0.0);
            if !finite_pos(dt) || i.accel_g.len() < 2 || i.accel_g.len() > 20000
                || i.accel_g.iter().any(|x| !x.is_finite()) {
                return Err("cannot_judge: time_history needs dt_s>0 and 2..=20000 finite accel_g values (caller-supplied ground motion; none is bundled)".into());
            }
        }
        other => return Err(format!("cannot_judge: unknown analysis '{other}' (modal|pushover|time_history)")),
    }
    if i.analysis == "pushover" && (!finite_pos(i.target_drift_ratio) || i.target_drift_ratio > 0.2) {
        return Err("cannot_judge: target_drift_ratio must be within (0, 0.2]".into());
    }
    Ok(())
}

fn nums(v: &[f64]) -> String {
    v.iter().map(|x| format!("{x:.10e}")).collect::<Vec<_>>().join(", ")
}

pub fn generate_script(i: &ExportInput) -> String {
    let weights: Vec<f64> = i.stories.iter().map(|s| s.weight_kn).collect();
    let heights: Vec<f64> = i.stories.iter().map(|s| s.height_m).collect();
    let stiff: Vec<f64> = i.stories.iter().map(|s| s.stiffness_kn_m).collect();
    let yields: Vec<String> = i.stories.iter()
        .map(|s| s.yield_shear_kn.map(|y| format!("{y:.10e}")).unwrap_or_else(|| "None".into()))
        .collect();
    let analysis_block = match i.analysis.as_str() {
        "pushover" => format!(r#"
# --- Pushover: lateral pattern proportional to weight*height ---
ops.timeSeries('Linear', 1)
ops.pattern('Plain', 1, 1)
pattern = [w * h for w, h in zip(WEIGHT_KN, HEIGHT_M)]
scale = sum(WEIGHT_KN) / sum(pattern)
for idx, p in enumerate(pattern):
    ops.load(idx + 2, p * scale, 0.0, 0.0)
ops.system('BandGeneral'); ops.numberer('Plain'); ops.constraints('Plain')
ops.test('NormDispIncr', 1.0e-8, 50); ops.algorithm('Newton')
target = {target:.10e} * HEIGHT_M[-1]
steps = 200
ops.integrator('DisplacementControl', N + 1, 1, target / steps)
ops.analysis('Static')
curve = []
for _ in range(steps):
    if ops.analyze(1) != 0:
        result['status'] = 'cannot_judge: pushover did not converge; partial curve only'
        break
    ops.reactions()
    curve.append([ops.nodeDisp(N + 1, 1), -ops.nodeReaction(1, 1)])
result['pushover_roof_disp_m_base_shear_kn'] = curve
"#, target = i.target_drift_ratio),
        "time_history" => format!(r#"
# --- Time history: caller-supplied ground motion (accel in g -> m/s^2) ---
ACCEL_G = [{accel}]
DT = {dt:.10e}
zeta = {zeta:.10e}
omega1 = 2.0 * math.pi / result['periods_s'][0]
ops.rayleigh(2.0 * zeta * omega1, 0.0, 0.0, 0.0)  # mass-proportional only (simplification)
ops.timeSeries('Path', 1, '-dt', DT, '-values', *[a * 9.80665 for a in ACCEL_G])
ops.pattern('UniformExcitation', 1, 1, '-accel', 1)
ops.system('BandGeneral'); ops.numberer('Plain'); ops.constraints('Plain')
ops.test('NormDispIncr', 1.0e-8, 50); ops.algorithm('Newton')
ops.integrator('Newmark', 0.5, 0.25); ops.analysis('Transient')
max_drift = [0.0] * N
max_roof = 0.0
for _ in range(len(ACCEL_G)):
    if ops.analyze(1, DT) != 0:
        result['status'] = 'cannot_judge: time history did not converge; partial maxima only'
        break
    disp = [0.0] + [ops.nodeDisp(idx + 2, 1) for idx in range(N)]
    for idx in range(N):
        story_h = HEIGHT_M[idx] - (HEIGHT_M[idx - 1] if idx else 0.0)
        max_drift[idx] = max(max_drift[idx], abs(disp[idx + 1] - disp[idx]) / story_h)
    max_roof = max(max_roof, abs(disp[-1]))
result['max_interstory_drift_ratio'] = max_drift
result['max_roof_disp_m'] = max_roof
"#, accel = nums(&i.accel_g), dt = i.dt_s.unwrap_or(0.01), zeta = i.damping_pct / 100.0),
        _ => String::new(),
    };
    format!(r#"#!/usr/bin/env python3
# Generated by taiwan-seismic-design (MIT, creator HHHuang) from caller-supplied
# shear-building parameters. This generated script is original output of that
# MIT generator; OpenSees/OpenSeesPy itself is NOT MIT-licensed and is NOT
# included. Obtain and use OpenSees only under its own University of
# California Regents terms (see https://opensees.berkeley.edu/); commercial
# redistribution requires a separate UC licence. Verify current terms.
# Academic citation: {citation}
# Preliminary model only (lumped-mass shear building, zero-length story
# springs); not a design approval. Licensed-engineer review required.
# Units: kN, m, tonne (mass = weight_kN / 9.80665), s.
import json, math
import openseespy.opensees as ops

WEIGHT_KN = [{weights}]
HEIGHT_M = [{heights}]          # cumulative floor elevations
STIFFNESS_KN_M = [{stiff}]
YIELD_SHEAR_KN = [{yields}]     # None = elastic story spring
HARDENING = {hardening:.10e}
N = len(WEIGHT_KN)

ops.wipe()
ops.model('basic', '-ndm', 2, '-ndf', 3)
ops.node(1, 0.0, 0.0)
ops.fix(1, 1, 1, 1)
for idx in range(N):
    tag = idx + 2
    ops.node(tag, 0.0, HEIGHT_M[idx])
    ops.fix(tag, 0, 1, 1)       # horizontal DOF free; vertical/rotation fixed
    ops.mass(tag, WEIGHT_KN[idx] / 9.80665, 0.0, 0.0)
    if YIELD_SHEAR_KN[idx] is None:
        ops.uniaxialMaterial('Elastic', idx + 1, STIFFNESS_KN_M[idx])
    else:
        ops.uniaxialMaterial('Steel01', idx + 1, YIELD_SHEAR_KN[idx],
                             STIFFNESS_KN_M[idx], HARDENING)
    ops.element('zeroLength', idx + 1, tag - 1, tag, '-mat', idx + 1, '-dir', 1)

result = {{'engine': 'OpenSees (external, caller-run)', 'analysis': '{analysis}'}}
eigenvalues = ops.eigen('-fullGenLapack', N)
result['periods_s'] = [2.0 * math.pi / math.sqrt(ev) for ev in eigenvalues if ev > 0]
{analysis_block}
print(json.dumps(result))
"#, citation = CITATION, weights = nums(&weights), heights = nums(&heights),
        stiff = nums(&stiff), yields = yields.join(", "),
        hardening = i.hardening_ratio, analysis = i.analysis,
        analysis_block = analysis_block)
}

pub fn info() -> serde_json::Value {
    serde_json::json!({
        "integration_mode": "external_engine_reference_only",
        "bundled": false,
        "opensees_license": "not_mit_uc_regents_terms",
        "license_note_zh": LICENSE_NOTE_ZH,
        "license_note_en": LICENSE_NOTE_EN,
        "this_project_license": "MIT (generator/import code only; no OpenSees code, binary, example, or documentation text included)",
        "official_site": "https://opensees.berkeley.edu/",
        "source_repository": "https://github.com/OpenSees/OpenSees",
        "academic_citation": CITATION,
        "taiwan_academic_use_zh": "台灣學術使用以耐震研究為主：國家地震工程研究中心複合實驗（OpenSees 數值子結構＋OpenFresco）、RC 構架耐震補強與火害後耐震、填充磚牆倒塌風險等研究；業界正式設計使用較少，且無國際認證，結果須技師簽證。",
        "taiwan_academic_use_en": "Taiwan academic use centres on seismic research (NCREE hybrid testing with OpenSees numerical substructures, RC retrofitting/fire-damage seismic studies, masonry-infill collapse risk). Formal industry design use is uncommon; there is no international certification, and licensed-engineer sign-off is required.",
        "endpoints": {
            "export": "POST /api/opensees/export {stories:[{name?,weight_kn,height_m,stiffness_kn_m,yield_shear_kn?}],analysis:modal|pushover|time_history,damping_pct?,hardening_ratio?,target_drift_ratio?,dt_s?,accel_g?} -> generated OpenSeesPy script for caller to run externally",
            "import": "POST /api/opensees/import {periods_s?,max_interstory_drift_ratio?,max_roof_disp_m?,base_shear_kn?,collapse_intensities_g?,engine_version?} -> summary (+IDA fragility fit when >=3 collapse intensities)"
        },
        "status_if_not_run": "cannot_judge",
        "note_zh": "未實際以合法取得之 OpenSees 執行前，模擬結果為 cannot_judge，不代表安全或合格；剪力建築簡化模型非完整有限元素設計。",
        "note_en": "Until actually run with a lawfully obtained OpenSees, simulation results are cannot_judge, never safe or compliant; the shear-building model is a simplification, not full FE design."
    })
}

#[derive(Deserialize, Default)]
pub struct ImportInput {
    #[serde(default)]
    pub periods_s: Vec<f64>,
    #[serde(default)]
    pub max_interstory_drift_ratio: Vec<f64>,
    #[serde(default)]
    pub max_roof_disp_m: Option<f64>,
    #[serde(default)]
    pub base_shear_kn: Option<f64>,
    #[serde(default)]
    pub collapse_intensities_g: Vec<f64>,
    #[serde(default)]
    pub engine_version: Option<String>,
}

pub fn summarise(i: &ImportInput) -> Result<serde_json::Value, String> {
    let has_any = !i.periods_s.is_empty() || !i.max_interstory_drift_ratio.is_empty()
        || i.max_roof_disp_m.is_some() || i.base_shear_kn.is_some()
        || !i.collapse_intensities_g.is_empty();
    if !has_any {
        return Err("cannot_judge: no external-engine results supplied; nothing was simulated here".into());
    }
    let bad = |v: &[f64]| v.iter().any(|x| !x.is_finite() || *x < 0.0);
    if bad(&i.periods_s) || bad(&i.max_interstory_drift_ratio)
        || i.max_roof_disp_m.map(|x| !x.is_finite() || x < 0.0).unwrap_or(false)
        || i.base_shear_kn.map(|x| !x.is_finite()).unwrap_or(false) {
        return Err("cannot_judge: result values must be finite and non-negative".into());
    }
    let mut out = serde_json::json!({
        "evidence": "caller_supplied_external_engine",
        "authenticity": "cannot_judge",
        "engine": "OpenSees (external, caller-run; not bundled, not MIT)",
        "engine_version": i.engine_version.clone().unwrap_or_else(|| "cannot_judge".into()),
        "academic_citation": CITATION,
        "periods_s": i.periods_s,
        "fundamental_period_s": i.periods_s.first().copied(),
        "max_interstory_drift_ratio": i.max_interstory_drift_ratio,
        "max_drift_ratio": i.max_interstory_drift_ratio.iter().copied().reduce(f64::max),
        "max_roof_disp_m": i.max_roof_disp_m,
        "base_shear_kn": i.base_shear_kn,
        "note_zh": "僅彙整使用者貼回之外部引擎結果，真實性與模型正確性為 cannot_judge；非耐震合格判定，須專業技師依台灣規範最終判斷並簽證",
        "note_en": "Summarises caller-pasted external-engine results only; authenticity and model correctness are cannot_judge. No compliance judgment; licensed-engineer review under Taiwan codes required."
    });
    if i.collapse_intensities_g.len() >= 3 {
        let frag = crate::fragility::compute(&crate::fragility::FragilityInput {
            collapse_intensities_g: i.collapse_intensities_g.clone(),
            intensities_g: vec![],
        })?;
        out["ida_fragility"] = frag;
    } else if !i.collapse_intensities_g.is_empty() {
        out["ida_fragility"] = serde_json::json!({"status":"cannot_judge","reason":"need >=3 collapse intensities"});
    }
    Ok(out)
}

fn err422(e: String) -> axum::response::Response {
    (StatusCode::UNPROCESSABLE_ENTITY,
     Json(serde_json::json!({"status":"cannot_judge","error":e}))).into_response()
}

pub async fn api_info() -> impl IntoResponse { Json(info()) }

pub async fn api_export(Json(i): Json<ExportInput>) -> impl IntoResponse {
    if let Err(e) = validate(&i) { return err422(e); }
    Json(serde_json::json!({
        "status": "script_generated_not_run",
        "simulation_result": "cannot_judge",
        "filename": "opensees_shear_building.py",
        "script": generate_script(&i),
        "run_instructions_zh": "以合法取得之 OpenSeesPy 環境自行執行：python3 opensees_shear_building.py；輸出 JSON 可貼至 POST /api/opensees/import。本服務未執行 OpenSees。",
        "run_instructions_en": "Run it yourself in a lawfully obtained OpenSeesPy environment: python3 opensees_shear_building.py; paste the JSON output to POST /api/opensees/import. This service did not run OpenSees.",
        "license_note_zh": LICENSE_NOTE_ZH,
        "license_note_en": LICENSE_NOTE_EN,
        "academic_citation": CITATION
    })).into_response()
}

pub async fn api_import(Json(i): Json<ImportInput>) -> impl IntoResponse {
    match summarise(&i) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err422(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> ExportInput {
        serde_json::from_value(serde_json::json!({
            "analysis":"pushover",
            "stories":[
                {"name":"1F","weight_kn":1000,"height_m":3.0,"stiffness_kn_m":10000,"yield_shear_kn":800},
                {"name":"2F","weight_kn":1000,"height_m":6.0,"stiffness_kn_m":10000}
            ]})).unwrap()
    }
    #[test]
    fn export_script_licence_and_model() {
        let i = sample();
        validate(&i).unwrap();
        let s = generate_script(&i);
        assert!(s.contains("NOT MIT-licensed"));
        assert!(s.contains("McKenna"));
        assert!(s.contains("Steel01") && s.contains("zeroLength"));
        assert!(s.contains("DisplacementControl"));
        assert!(!s.contains("MIT License\n\nCopyright (c) The Regents"));
    }
    #[test]
    fn export_validation_cannot_judge() {
        let mut i = sample();
        i.stories[1].height_m = 3.0; // not increasing
        assert!(validate(&i).unwrap_err().contains("cannot_judge"));
        let th: ExportInput = serde_json::from_value(serde_json::json!({
            "analysis":"time_history",
            "stories":[{"weight_kn":1000,"height_m":3.0,"stiffness_kn_m":10000}]})).unwrap();
        assert!(validate(&th).is_err()); // no ground motion bundled/supplied
    }
    #[test]
    fn import_summary_and_fragility() {
        let i: ImportInput = serde_json::from_value(serde_json::json!({
            "periods_s":[1.02,0.39],"max_interstory_drift_ratio":[0.008,0.005],
            "collapse_intensities_g":[0.4,0.5,0.6,0.8]})).unwrap();
        let o = summarise(&i).unwrap();
        assert_eq!(o["authenticity"], "cannot_judge");
        assert!(o["ida_fragility"]["median_collapse_g"].as_f64().unwrap() > 0.0);
        assert!(summarise(&ImportInput::default()).is_err());
    }
    #[test]
    fn info_states_not_mit_not_bundled() {
        let v = info();
        assert_eq!(v["bundled"], false);
        assert_eq!(v["opensees_license"], "not_mit_uc_regents_terms");
    }
}
