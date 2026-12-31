//! tw-seismic-damage-mit v0.1 — original MIT rapid damage grading model.
//! Trained only on original synthetic Taiwan-archetype data (model/train_tw_damage.py).
//! No NCREE/NTU data, code, weights, photos or labels. Synthetic metrics are
//! NOT real-world validation; output is never a red/yellow-tag determination.
use axum::{http::StatusCode, response::Json};
use serde::Deserialize;

const MODEL_JSON: &str = include_str!("../model/tw-damage-model.json");

#[derive(Deserialize, Default)]
pub struct AssessInput {
    pub component: Option<String>, // beam|column|rc_wall|brick_wall
    pub crack_width_mm: Option<f64>,
    pub spalling_pct: Option<f64>,
    pub rebar_exposed: Option<bool>,
    pub residual_drift_pct: Option<f64>,
    pub tilt_deg: Option<f64>,
    pub building_age_years: Option<f64>,
    pub built_year: Option<i64>,
    pub stories: Option<f64>,
    pub soft_story: Option<bool>,
    pub short_column: Option<bool>,
    pub pga_g: Option<f64>,
}

fn err(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({
        "status": "cannot_judge", "error": msg,
        "note": "cannot_judge 不代表安全 / cannot_judge never means safe; 須執業技師最終判斷 / licensed engineer final judgment required"
    })))
}

pub async fn api_model() -> Json<serde_json::Value> {
    Json(serde_json::from_str(MODEL_JSON).unwrap_or(serde_json::json!({"status":"cannot_judge"})))
}

pub async fn api_assess(Json(inp): Json<AssessInput>) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let comp = inp.component.as_deref().unwrap_or("");
    if !["beam", "column", "rc_wall", "brick_wall"].contains(&comp) {
        return Err(err("component 須為 beam|column|rc_wall|brick_wall / component required"));
    }
    // Key observations: at least crack width and one of spalling/drift/tilt.
    let crack = inp.crack_width_mm.ok_or_else(|| err("缺 crack_width_mm，無法判讀 / crack_width_mm missing"))?;
    if inp.spalling_pct.is_none() && inp.residual_drift_pct.is_none() && inp.tilt_deg.is_none() {
        return Err(err("缺剝落/殘餘層間位移/傾斜任一觀測，無法判讀 / spalling, drift or tilt observation missing"));
    }
    let range = |v: Option<f64>, lo: f64, hi: f64, name: &str| -> Result<f64, (StatusCode, Json<serde_json::Value>)> {
        match v { None => Ok(0.0), Some(x) if x.is_finite() && (lo..=hi).contains(&x) => Ok(x),
                  Some(_) => Err(err(&format!("{name} 超出合理範圍 / out of range"))) }
    };
    let crack = range(Some(crack), 0.0, 50.0, "crack_width_mm")?;
    let spall = range(inp.spalling_pct, 0.0, 100.0, "spalling_pct")?;
    let drift = range(inp.residual_drift_pct, 0.0, 10.0, "residual_drift_pct")?;
    let tilt = range(inp.tilt_deg, 0.0, 10.0, "tilt_deg")?;
    let age = range(inp.building_age_years, 0.0, 120.0, "building_age_years")?;
    let stories = range(inp.stories, 0.0, 60.0, "stories")?;
    let pga = range(inp.pga_g, 0.0, 1.5, "pga_g")?;
    let before2000 = match inp.built_year {
        Some(y) if (1900..=2100).contains(&y) => if y < 2000 { 1.0 } else { 0.0 },
        Some(_) => return Err(err("built_year 超出合理範圍 / out of range")),
        None => if age > 26.0 { 1.0 } else { 0.0 },
    };
    let b = |v: Option<bool>| if v.unwrap_or(false) { 1.0 } else { 0.0 };
    let x = [
        crack.min(10.0) / 5.0, spall.min(80.0) / 50.0, b(inp.rebar_exposed),
        drift.min(3.0) / 2.0, tilt.min(3.0) / 2.0,
        if comp == "column" { 1.0 } else { 0.0 },
        if comp == "rc_wall" || comp == "brick_wall" { 1.0 } else { 0.0 },
        if comp == "brick_wall" { 1.0 } else { 0.0 },
        age / 60.0, before2000, stories / 12.0, b(inp.soft_story),
        pga / 0.6, b(inp.short_column),
    ];
    let model: serde_json::Value = serde_json::from_str(MODEL_JSON).map_err(|_| err("model artifact unreadable"))?;
    let weights = model["weights"].as_array().ok_or_else(|| err("model artifact invalid"))?;
    let bias = model["bias"].as_array().ok_or_else(|| err("model artifact invalid"))?;
    let features = model["features"].as_array().cloned().unwrap_or_default();
    let mut logits = [0.0f64; 3];
    for c in 0..3 {
        logits[c] = bias[c].as_f64().unwrap_or(0.0)
            + weights[c].as_array().map(|row| row.iter().zip(x.iter())
                .map(|(w, v)| w.as_f64().unwrap_or(0.0) * v).sum::<f64>()).unwrap_or(0.0);
    }
    let m = logits.iter().cloned().fold(f64::MIN, f64::max);
    let exps: Vec<f64> = logits.iter().map(|z| (z - m).exp()).collect();
    let sum: f64 = exps.iter().sum();
    let probs: Vec<f64> = exps.iter().map(|e| e / sum).collect();
    let best = (0..3).max_by(|&a, &c| probs[a].partial_cmp(&probs[c]).unwrap()).unwrap();
    let (grade, grade_zh, action) = match best {
        0 => ("minor", "輕微", "初步速評輕微；仍須技師確認後使用 / preliminary minor; engineer confirmation still required"),
        1 => ("caution", "注意", "建議技師儘速現地評估，暫勿倚賴本速評進出 / prompt on-site engineer assessment advised"),
        _ => ("danger", "危險", "建議立即疏散並通報主管機關/技師鑑定，不得僅依本速評判定紅黃單 / evacuate and notify authorities/engineer; not a red/yellow-tag determination"),
    };
    // Top contributing factors for the chosen class (weight * value).
    let mut contrib: Vec<(String, f64)> = features.iter().enumerate().map(|(j, f)| {
        (f.as_str().unwrap_or("").to_string(),
         weights[best][j].as_f64().unwrap_or(0.0) * x[j])
    }).filter(|(_, v)| v.abs() > 0.05).collect();
    contrib.sort_by(|a, c| c.1.abs().partial_cmp(&a.1.abs()).unwrap());
    contrib.truncate(5);
    Ok(Json(serde_json::json!({
        "status": "ok", "model_id": "tw-seismic-damage-mit", "model_version": "0.1.0",
        "license": "MIT", "grade": grade, "grade_zh": grade_zh,
        "probabilities": {"minor": probs[0], "caution": probs[1], "danger": probs[2]},
        "confidence": probs[best],
        "top_factors": contrib.iter().map(|(f, v)| serde_json::json!({"feature": f, "contribution": v})).collect::<Vec<_>>(),
        "recommendation": action,
        "provenance": "原創合成資料訓練（台灣建物原型），未使用國震中心/台大資料、程式、權重或照片 / trained on original synthetic Taiwan-archetype data; no NCREE/NTU data, code, weights or photos",
        "validation": "合成 holdout 準確率見 /api/tw-damage/model，非真實世界驗證 / synthetic holdout only, not real-world validation",
        "limits": "非紅黃單判定；cannot_judge 不代表安全；須執業技師最終判斷 / not a red/yellow-tag determination; cannot_judge never means safe; licensed engineer final judgment required"
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn assess(v: serde_json::Value) -> Result<serde_json::Value, StatusCode> {
        let inp: AssessInput = serde_json::from_value(v).unwrap();
        futures_block(api_assess(Json(inp))).map(|Json(j)| j).map_err(|(s, _)| s)
    }
    // Minimal block_on for the async handler in tests (no extra dependency).
    fn futures_block<F: std::future::Future>(f: F) -> F::Output {
        use std::task::{Context, Poll, Wake};
        struct Nop; impl Wake for Nop { fn wake(self: std::sync::Arc<Self>) {} }
        let w = std::sync::Arc::new(Nop).into();
        let mut cx = Context::from_waker(&w);
        let mut f = Box::pin(f);
        loop { if let Poll::Ready(v) = f.as_mut().poll(&mut cx) { return v; } }
    }
    #[test]
    fn severe_column_is_danger() {
        let o = assess(serde_json::json!({"component":"column","crack_width_mm":6.0,"spalling_pct":45.0,
            "rebar_exposed":true,"residual_drift_pct":1.6,"tilt_deg":0.8,"built_year":1985,
            "stories":5,"soft_story":true,"pga_g":0.4})).unwrap();
        assert_eq!(o["grade"], "danger");
        assert!(o["probabilities"]["danger"].as_f64().unwrap() > 0.5);
    }
    #[test]
    fn hairline_beam_is_minor() {
        let o = assess(serde_json::json!({"component":"beam","crack_width_mm":0.1,"spalling_pct":0.0,
            "built_year":2018,"stories":7,"pga_g":0.08})).unwrap();
        assert_eq!(o["grade"], "minor");
    }
    #[test]
    fn missing_observation_cannot_judge() {
        assert_eq!(assess(serde_json::json!({"component":"column"})).unwrap_err(),
                   StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(assess(serde_json::json!({"component":"column","crack_width_mm":2.0})).unwrap_err(),
                   StatusCode::UNPROCESSABLE_ENTITY);
    }
    #[test]
    fn model_artifact_is_mit_synthetic() {
        let m: serde_json::Value = serde_json::from_str(MODEL_JSON).unwrap();
        assert_eq!(m["license"], "MIT");
        assert!(m["provenance"].as_str().unwrap().contains("synthetic"));
        assert_eq!(m["weights"].as_array().unwrap().len(), 3);
    }
}
