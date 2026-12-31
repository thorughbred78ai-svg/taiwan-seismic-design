#[cfg(feature = "mimalloc")]
service_core::define_global_allocator!();

use axum::{http::StatusCode, response::{Html, IntoResponse, Json}, routing::{get, post}, Router};
use serde::{Deserialize, Serialize};

mod ai_feature;
mod fragility;
mod opensees;
mod tw_damage;
mod active_control;
mod peer_review;
mod frequency;
mod ai_status;
const INDEX: &str = include_str!("index.html");
const ZONES: &str = include_str!("../data/zones.json");

// ---- 規範計算（建築物耐震設計規範及解說，111年修正/113年部分修正）----
fn interp(x: f64, xs: &[f64], ys: &[f64]) -> f64 {
    if x <= xs[0] { return ys[0]; }
    for i in 1..xs.len() { if x <= xs[i] { let f = (x - xs[i-1]) / (xs[i] - xs[i-1]); return ys[i-1] + f * (ys[i] - ys[i-1]); } }
    *ys.last().unwrap()
}
/// 表2-4(a) Fa
fn fa(site: u8, ss: f64) -> f64 { let xs = [0.5, 0.6, 0.7, 0.8, 0.9];
    match site { 1 => 1.0, 2 => interp(ss, &xs, &[1.1, 1.1, 1.0, 1.0, 1.0]), _ => interp(ss, &xs, &[1.2, 1.2, 1.1, 1.0, 1.0]) } }
/// 表2-4(b) Fv
fn fv(site: u8, s1: f64) -> f64 { let xs = [0.30, 0.35, 0.40, 0.45, 0.50];
    match site { 1 => 1.0, 2 => interp(s1, &xs, &[1.5, 1.4, 1.3, 1.2, 1.1]), _ => interp(s1, &xs, &[1.8, 1.7, 1.6, 1.5, 1.4]) } }
/// 表3-1 阻尼修正 BS/B1（ξ %）
fn damping(xi: f64) -> (f64, f64) { let xs = [2.0, 5.0, 10.0, 20.0, 30.0, 40.0, 50.0];
    (interp(xi, &xs, &[0.80, 1.00, 1.33, 1.60, 1.79, 1.87, 1.93]), interp(xi, &xs, &[0.80, 1.00, 1.25, 1.50, 1.63, 1.70, 1.75])) }
/// 表2-5/2-7 反應譜：sds, sd1（盆地 sd1=sds*t0）, t0
fn sa(t: f64, sds: f64, sd1: f64, t0: f64) -> f64 {
    if t <= 0.2 * t0 { sds * (0.4 + 3.0 * t / t0) } else if t <= t0 { sds } else if t <= 2.5 * t0 { sd1 / t } else { 0.4 * sds }
}
/// 式(2-12) Fu（ra 為容許韌性容量；FuM 以 R 代入）
fn fu(t: f64, ra: f64, t0: f64) -> f64 {
    let sq = (2.0 * ra - 1.0).max(1.0).sqrt();
    if t <= 0.2 * t0 { 1.0 + (sq - 1.0) * (t / (0.2 * t0)) }
    else if t <= 0.6 * t0 { sq }
    else if t <= t0 { sq + (ra - sq) * ((t - 0.6 * t0) / (0.4 * t0)) }
    else { ra }
}
/// 式(2-2) (Sa/Fu)m 修正
fn corr(x: f64) -> f64 { if x <= 0.3 { x } else if x < 0.8 { 0.52 * x + 0.144 } else { 0.70 * x } }

#[derive(Deserialize, Clone)]
struct Input {
    #[serde(default)] basin: Option<String>, // 臺北一區/二區/三區
    #[serde(default)] ssd: f64, #[serde(default)] s1d: f64, #[serde(default)] ssm: f64, #[serde(default)] s1m: f64,
    #[serde(default = "d_site")] site: u8,               // 地盤 1/2/3
    #[serde(default = "d_xi")] damping_pct: f64,
    #[serde(default)] period: Option<f64>,              // 使用者 T
    #[serde(default)] hn: Option<f64>,                  // 高度 m
    #[serde(default = "d_mat")] material: String,       // steel/rc/other 經驗週期
    #[serde(default = "d_r")] r: f64,
    #[serde(default = "d_i")] importance: f64,
    #[serde(default = "d_ay")] alpha_y: f64,
    #[serde(default = "d_w")] weight: f64,              // W (tf 或 kN，自行一致)
    #[serde(default)] floors: Vec<Floor>,
}
#[derive(Deserialize, Clone)]
struct Floor { name: String, weight: f64, height: f64 }
fn d_site() -> u8 { 2 } fn d_xi() -> f64 { 5.0 } fn d_mat() -> String { "rc".into() }
fn d_r() -> f64 { 4.8 } fn d_i() -> f64 { 1.0 } fn d_ay() -> f64 { 1.5 } fn d_w() -> f64 { 1000.0 }

#[derive(Serialize)]
struct Out {
    fa_d: f64, fv_d: f64, fa_m: f64, fv_m: f64, sds: f64, sd1: f64, sms: f64, sm1: f64,
    bs: f64, b1: f64, t0d: f64, t0m: f64, period: f64, period_empirical: Option<f64>,
    sa_d: f64, sa_m: f64, ra: f64, fu: f64, fu_m: f64,
    vd: f64, v_star: f64, v_m: f64, v_design: f64, governing: String, ft: f64,
    distribution: Vec<Dist>, spectrum: Vec<[f64; 3]>, warnings: Vec<String>, warnings_en: Vec<String>, steps: Vec<String>, steps_en: Vec<String>, governing_en: String,
}
#[derive(Serialize)]
struct Dist { name: String, weight: f64, height: f64, fx: f64, shear: f64 }

fn compute(inp: &Input) -> Result<Out, String> {
    let mut warnings = vec![]; let mut warnings_en = vec![];
    let (sds0, sd10, sms0, sm10, basin_t0) = if let Some(b) = &inp.basin {
        let (sds, sms, t0) = match b.as_str() { "臺北一區" => (0.6, 0.8, 1.60), "臺北二區" => (0.6, 0.8, 1.30), "臺北三區" => (0.6, 0.8, 1.05), _ => return Err("未知臺北盆地微分區".into()) };
        (sds, sds * t0, sms, sms * t0, Some(t0))
    } else {
        if inp.ssd <= 0.0 || inp.s1d <= 0.0 { return Err("請提供 SSD/S1D（表2-1）或選臺北盆地微分區".into()); }
        let (fad, fvd) = (fa(inp.site, inp.ssd), fv(inp.site, inp.s1d));
        let (fam, fvm) = (fa(inp.site, inp.ssm), fv(inp.site, inp.s1m));
        (fad * inp.ssd, fvd * inp.s1d, fam * inp.ssm, fvm * inp.s1m, None)
    };
    let (fa_d, fv_d, fa_m, fv_m) = if basin_t0.is_some() { (1.0, 1.0, 1.0, 1.0) }
        else { (fa(inp.site, inp.ssd), fv(inp.site, inp.s1d), fa(inp.site, inp.ssm), fv(inp.site, inp.s1m)) };
    let (bs, b1) = damping(inp.damping_pct);
    let (sds, sd1, sms, sm1) = (sds0 / bs, sd10 / b1, sms0 / bs, sm10 / b1);
    let t0d = basin_t0.map(|t| t * bs / b1).unwrap_or(sd1 / sds);
    let t0m = basin_t0.map(|t| t * bs / b1).unwrap_or(sm1 / sms);
    let coeff = match inp.material.as_str() { "steel" => 0.085, "rc" => 0.070, _ => 0.050 };
    let t_emp = inp.hn.map(|h| coeff * h.powf(0.75));
    let period = inp.period.or(t_emp).ok_or("請提供基本振動週期 T 或建築物高度 hn")?;
    if let (Some(te), Some(_)) = (t_emp, inp.period) { if period > 1.4 * te { warnings.push(format!("T={period:.3}s 超過經驗公式 1.4 倍上限 {te:.3}s（2.6節），設計應取上限值")); warnings_en.push(format!("T={period:.3}s exceeds 1.4x the empirical period {te:.3}s (Sec. 2.6); use the capped value for design")); } }
    let sa_d = sa(period, sds, sd1, t0d);
    let sa_m = sa(period, sms, sm1, t0m);
    let ra = if basin_t0.is_some() { 1.0 + (inp.r - 1.0) / 2.0 } else { 1.0 + (inp.r - 1.0) / 1.5 };
    let fu_v = fu(period, ra, t0d);
    let fu_m = fu(period, inp.r, t0m);
    let md = corr(sa_d / fu_v);
    let mm = corr(sa_m / fu_m);
    let vd = inp.importance / (1.4 * inp.alpha_y) * md * inp.weight;
    let v_star = inp.importance * fu_v / (4.2 * inp.alpha_y) * md * inp.weight;
    let v_m = inp.importance / (1.4 * inp.alpha_y) * mm * inp.weight;
    let (v_design, governing, governing_en) = [(vd, "VD 設計地震（475年，式2-3）", "VD design earthquake (475-yr, Eq. 2-3)"), (v_star, "V* 中小度地震避免降伏（2.10.1節）", "V* moderate earthquake, no yielding (Sec. 2.10.1)"), (v_m, "VM 最大考量地震避免崩塌（2.10.2節）", "VM maximum considered earthquake, no collapse (Sec. 2.10.2)")]
        .into_iter().max_by(|a, b| a.0.partial_cmp(&b.0).unwrap()).map(|(v, g, ge)| (v, g.to_string(), ge.to_string())).unwrap();
    let ft = if period <= 0.7 { 0.0 } else { (0.07 * period * v_design).min(0.25 * v_design) };
    let mut distribution = vec![];
    if !inp.floors.is_empty() {
        let denom: f64 = inp.floors.iter().map(|f| f.weight * f.height).sum();
        if denom <= 0.0 { return Err("樓層重量×高度總和須大於 0".into()); }
        let n = inp.floors.len();
        let mut fxs: Vec<f64> = inp.floors.iter().map(|f| (v_design - ft) * f.weight * f.height / denom).collect();
        fxs[n - 1] += ft;
        let mut shear = 0.0;
        for i in (0..n).rev() { shear += fxs[i]; distribution.push(Dist { name: inp.floors[i].name.clone(), weight: inp.floors[i].weight, height: inp.floors[i].height, fx: fxs[i], shear }); }
        distribution.reverse();
    }
    let spectrum: Vec<[f64; 3]> = (0..=200).map(|i| { let t = i as f64 * 0.02; [t, sa(t, sds, sd1, t0d), sa(t, sms, sm1, t0m)] }).collect();
    let steps = vec![
        format!("震區係數（表2-1）：SSD={:.2} S1D={:.2} SSM={:.2} S1M={:.2}", inp.ssd, inp.s1d, inp.ssm, inp.s1m),
        format!("工址放大（表2-4）：FaD={fa_d:.3} FvD={fv_d:.3} FaM={fa_m:.3} FvM={fv_m:.3}（第{}類地盤）", inp.site),
        format!("工址譜係數（2.5節）：SDS={sds0:.3} SD1={sd10:.3} SMS={sms0:.3} SM1={sm10:.3}"),
        format!("阻尼修正（表3-1，ξ={:.1}%）：BS={bs:.3} B1={b1:.3} → SDS={sds:.3} SD1={sd1:.3}", inp.damping_pct),
        format!("轉角週期（式2-6）：T0D={t0d:.3}s T0M={t0m:.3}s；T={period:.3}s"),
        format!("反應譜（表2-5）：SaD={sa_d:.4} SaM={sa_m:.4}"),
        format!("容許韌性容量（式2-10/2-11）：R={:.2} Ra={ra:.3}；折減係數（式2-12）：Fu={fu_v:.3} FuM={fu_m:.3}", inp.r),
        format!("(SaD/Fu)m={md:.4}（式2-2）；VD=I/(1.4αy)·(SaD/Fu)m·W={vd:.2}（式2-3，I={:.2} αy={:.2} W={:.1}）", inp.importance, inp.alpha_y, inp.weight),
        format!("V*={v_star:.2}（2.10.1節）；VM={v_m:.2}（2.10.2節）；Vdesign=max={v_design:.2}，由{governing}控制"),
        format!("屋頂集中橫力（式2-14）：Ft={ft:.2}；豎向分配依式2-15"),
    ];
    let steps_en = vec![
        format!("Seismic coefficients (Table 2-1): SSD={:.2} S1D={:.2} SSM={:.2} S1M={:.2}", inp.ssd, inp.s1d, inp.ssm, inp.s1m),
        format!("Site amplification (Table 2-4): FaD={fa_d:.3} FvD={fv_d:.3} FaM={fa_m:.3} FvM={fv_m:.3} (site class {})", inp.site),
        format!("Site spectral coefficients (Sec. 2.5): SDS={sds0:.3} SD1={sd10:.3} SMS={sms0:.3} SM1={sm10:.3}"),
        format!("Damping modification (Table 3-1, xi={:.1}%): BS={bs:.3} B1={b1:.3} -> SDS={sds:.3} SD1={sd1:.3}", inp.damping_pct),
        format!("Corner period (Eq. 2-6): T0D={t0d:.3}s T0M={t0m:.3}s; T={period:.3}s"),
        format!("Response spectrum (Table 2-5): SaD={sa_d:.4} SaM={sa_m:.4}"),
        format!("Allowable ductility (Eq. 2-10/2-11): R={:.2} Ra={ra:.3}; reduction factor (Eq. 2-12): Fu={fu_v:.3} FuM={fu_m:.3}", inp.r),
        format!("(SaD/Fu)m={md:.4} (Eq. 2-2); VD=I/(1.4 alpha_y)*(SaD/Fu)m*W={vd:.2} (Eq. 2-3, I={:.2} alpha_y={:.2} W={:.1})", inp.importance, inp.alpha_y, inp.weight),
        format!("V*={v_star:.2} (Sec. 2.10.1); VM={v_m:.2} (Sec. 2.10.2); Vdesign=max={v_design:.2}, governed by {governing_en}"),
        format!("Roof concentrated force (Eq. 2-14): Ft={ft:.2}; vertical distribution per Eq. 2-15"),
    ];
    Ok(Out { fa_d, fv_d, fa_m, fv_m, sds, sd1, sms, sm1, bs, b1, t0d, t0m, period, period_empirical: t_emp,
        sa_d, sa_m, ra, fu: fu_v, fu_m, vd, v_star, v_m, v_design, governing, governing_en, ft, distribution, spectrum, warnings, warnings_en, steps, steps_en })
}

fn err_en(e: &str) -> String {
    let pairs: &[(&str,&str)] = &[
        ("未知臺北盆地微分區","Unknown Taipei Basin micro-zone"),
        ("請提供 SSD/S1D（表2-1）或選臺北盆地微分區","Provide SSD/S1D (Table 2-1) or select a Taipei Basin micro-zone"),
        ("請提供 SSD/S1D 或選臺北盆地微分區","Provide SSD/S1D or select a Taipei Basin micro-zone"),
        ("請提供基本振動週期 T 或建築物高度 hn","Provide fundamental period T or building height hn"),
        ("樓層重量×高度總和須大於 0","Sum of floor weight x height must be > 0"),
        ("未知斷層，請查 /api/zones near_fault 清單","Unknown fault; see near_fault list in /api/zones"),
        ("樓層數須為 1..60","Number of stories must be 1..60"),
        ("每層重量與勁度須大於 0","Each story weight and stiffness must be > 0"),
        ("勁度矩陣非正定","Stiffness matrix is not positive definite"),
        ("樓層高度須由下而上遞增","Story heights must increase from bottom to top"),
        ("period/dt 須大於 0","period/dt must be > 0"),
        ("步數過多","Too many time steps"),
        ("地震波點數過多（上限200000）","Too many ground-motion points (max 200000)"),
        ("每層須提供 yield_shear（降伏層剪力）","Each story must provide yield_shear"),
        ("alpha（降伏後勁度比）須 ≥ 0（軟化模型未支援）","alpha (post-yield stiffness ratio) must be >= 0 (softening not supported)"),
        ("請輸入 E，或柱/牆斷面積+樓地板面積+震區係數","Enter E, or column/wall areas + floor area + zone coefficient"),
        ("q1–q6 調整因子須為正值（依初評表查值）","q1-q6 factors must be positive (per preliminary evaluation table)"),
        ("容量/需求PGA與用途係數須大於0","Capacity/demand PGA and importance factor must be > 0"),
        ("各層面積須大於0","Each floor area must be > 0"),
    ];
    for (zh,en) in pairs { if e == *zh { return en.to_string(); } }
    e.to_string()
}
fn err_resp(e: String) -> axum::response::Response {
    (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e, "error_en": err_en(&e)}))).into_response()
}
async fn api_calc(Json(inp): Json<Input>) -> impl IntoResponse {
    match compute(&inp) { Ok(o) => Json(serde_json::to_value(o).unwrap()).into_response(),
        Err(e) => err_resp(e) }
}
async fn api_spectrum(Json(inp): Json<Input>) -> impl IntoResponse {
    match compute(&inp) { Ok(o) => Json(serde_json::json!({"sds":o.sds,"sd1":o.sd1,"sms":o.sms,"sm1":o.sm1,"t0d":o.t0d,"t0m":o.t0m,"period":o.period,"sa_d":o.sa_d,"sa_m":o.sa_m,"spectrum":o.spectrum})).into_response(),
        Err(e) => err_resp(e) }
}


// ---- 擴充功能：近斷層內插 / 多振態反應譜 / SDOF歷時 / Pushover ----
// 演算法參考國外 MIT 套件作法（公式為學界標準方法）：
// Pynite (MIT) modal/pushover 介面、Linear-Structural-Dynamics (code MIT) 剪力建築 modal RSA 與 Newmark、
// structdyn (MIT) 剪力建築 RSA；CQC 為 Der Kiureghian (1981)，Newmark 平均加速度法。
#[derive(Deserialize, Clone)]
struct SpecParams {
    #[serde(default)] basin: Option<String>,
    #[serde(default)] ssd: f64, #[serde(default)] s1d: f64, #[serde(default)] ssm: f64, #[serde(default)] s1m: f64,
    #[serde(default = "d_site")] site: u8,
    #[serde(default = "d_xi")] damping_pct: f64,
}
fn spec_params(p: &SpecParams) -> Result<(f64,f64,f64,f64,f64,f64), String> {
    let (sds0, sd10, sms0, sm10, bt0) = if let Some(b) = &p.basin {
        let (sds, sms, t0) = match b.as_str() { "臺北一區" => (0.6,0.8,1.60), "臺北二區" => (0.6,0.8,1.30), "臺北三區" => (0.6,0.8,1.05), _ => return Err("未知臺北盆地微分區".into()) };
        (sds, sds*t0, sms, sms*t0, Some(t0))
    } else {
        if p.ssd <= 0.0 || p.s1d <= 0.0 { return Err("請提供 SSD/S1D 或選臺北盆地微分區".into()); }
        (fa(p.site,p.ssd)*p.ssd, fv(p.site,p.s1d)*p.s1d, fa(p.site,p.ssm)*p.ssm, fv(p.site,p.s1m)*p.s1m, None)
    };
    let (bs,b1) = damping(p.damping_pct);
    let (sds,sd1,sms,sm1) = (sds0/bs, sd10/b1, sms0/bs, sm10/b1);
    Ok((sds, sd1, bt0.map(|t| t*bs/b1).unwrap_or(sd1/sds), sms, sm1, bt0.map(|t| t*bs/b1).unwrap_or(sm1/sms)))
}

#[derive(Deserialize)]
struct NearFaultInput { fault: String, r_km: f64, #[serde(default)] group: String }
async fn api_near_fault(Json(inp): Json<NearFaultInput>) -> impl IntoResponse {
    let doc: serde_json::Value = serde_json::from_str(ZONES).unwrap();
    let arr = doc["near_fault"].as_array().cloned().unwrap_or_default();
    let found = arr.iter().find(|e| e["fault"].as_str().map(|f| f.contains(&inp.fault) || inp.fault.contains(f)).unwrap_or(false));
    match found {
        None => err_resp("未知斷層，請查 /api/zones near_fault 清單".to_string()),
        Some(e) => {
            let rs: Vec<f64> = e["r_km"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let mut out = serde_json::json!({"fault": e["fault"], "r_km": inp.r_km, "group": if inp.group=="alt" {"alt"} else {"main"},
                "note":"表2-3-1~2-3-4 線性內插；alt 為尾段分組（對應鄉鎮市區下列）值，請依規範表確認所屬列別","note_en":"Linear interpolation of Tables 2-3-1 to 2-3-4; alt is the tail-group value (lower rows of listed districts); confirm your row in the code table"});
            for key in ["ssd","s1d","ssm","s1m"] {
                let mut vals: Vec<f64> = e[key]["values"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
                if inp.group == "alt" {
                    if let (Some(alt), Some(from)) = (e[key]["alt_tail"].as_f64(), e[key]["alt_from_index"].as_u64()) {
                        for i in (from as usize)..vals.len() { vals[i] = alt; }
                    }
                }
                out[key] = serde_json::json!(interp(inp.r_km, &rs, &vals));
            }
            Json(out).into_response()
        }
    }
}

#[derive(Deserialize, Clone)]
struct Story { name: String, weight: f64, height: f64, stiffness: f64,
    #[serde(default)] yield_shear: Option<f64>, #[serde(default = "d_alpha")] alpha: f64 }
fn d_alpha() -> f64 { 0.05 }

/// Jacobi 對稱特徵值：回傳 (eigenvalues, eigenvectors as columns)
fn jacobi_eigen(a_in: &Vec<Vec<f64>>) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a_in.len();
    let mut a = a_in.clone();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| if i==j {1.0} else {0.0}).collect()).collect();
    for _ in 0..200 {
        let mut off = 0.0;
        for i in 0..n { for j in i+1..n { off += a[i][j]*a[i][j]; } }
        if off.sqrt() < 1e-12 { break; }
        for p in 0..n { for q in p+1..n {
            if a[p][q].abs() < 1e-14 { continue; }
            let theta = 0.5 * (2.0*a[p][q]).atan2(a[q][q]-a[p][p]);
            let (c,s) = (theta.cos(), theta.sin());
            for k in 0..n {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = c*akp - s*akq; a[k][q] = s*akp + c*akq;
            }
            for k in 0..n {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c*apk - s*aqk; a[q][k] = s*apk + c*aqk;
            }
            for k in 0..n {
                let (vkp, vkq) = (v[k][p], v[k][q]);
                v[k][p] = c*vkp - s*vkq; v[k][q] = s*vkp + c*vkq;
            }
        } }
    }
    ((0..n).map(|i| a[i][i]).collect(), v)
}

struct Modes { omega: Vec<f64>, phi: Vec<Vec<f64>>, gamma: Vec<f64>, eff_ratio: Vec<f64> }
fn shear_modes(stories: &[Story]) -> Result<Modes, String> {
    let n = stories.len();
    if n == 0 || n > 60 { return Err("樓層數須為 1..60".into()); }
    if stories.iter().any(|s| s.weight <= 0.0 || s.stiffness <= 0.0) { return Err("每層重量與勁度須大於 0".into()); }
    let g = 9.81;
    let m: Vec<f64> = stories.iter().map(|s| s.weight / g).collect();
    let k: Vec<f64> = stories.iter().map(|s| s.stiffness).collect();
    let mut a = vec![vec![0.0; n]; n];
    for i in 0..n {
        let kii = k[i] + if i+1 < n { k[i+1] } else { 0.0 };
        a[i][i] = kii / m[i];
        if i+1 < n { let v = -k[i+1] / (m[i]*m[i+1]).sqrt(); a[i][i+1] = v; a[i+1][i] = v; }
    }
    let (evals, vecs) = jacobi_eigen(&a);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&x,&y| evals[x].partial_cmp(&evals[y]).unwrap());
    let total_w: f64 = stories.iter().map(|s| s.weight).sum();
    let (mut omega, mut phi, mut gamma, mut eff) = (vec![], vec![], vec![], vec![]);
    for &r in &order {
        if evals[r] <= 0.0 { return Err("勁度矩陣非正定".into()); }
        let mut ph: Vec<f64> = (0..n).map(|i| vecs[i][r] / m[i].sqrt()).collect();
        if ph[n-1] < 0.0 { for x in ph.iter_mut() { *x = -*x; } }
        let roof = ph[n-1];
        if roof.abs() > 1e-12 { for x in ph.iter_mut() { *x /= roof; } }
        let l: f64 = (0..n).map(|i| ph[i] * m[i]).sum();
        let mm: f64 = (0..n).map(|i| ph[i]*ph[i]*m[i]).sum();
        let gam = l / mm;
        omega.push(evals[r].sqrt()); phi.push(ph); gamma.push(gam);
        eff.push(gam * l * g / total_w);
    }
    Ok(Modes { omega, phi, gamma, eff_ratio: eff })
}

fn cqc_rho(wi: f64, wj: f64, zeta: f64) -> f64 {
    let beta = (wi/wj).min(wj/wi);
    let z2 = zeta*zeta;
    8.0*z2*(1.0+beta)*beta.powf(1.5) / ((1.0-beta*beta).powi(2) + 4.0*z2*beta*(1.0+beta).powi(2))
}
fn combine(vals: &[f64], omega: &[f64], zeta: f64, method: &str) -> f64 {
    if method == "srss" { return vals.iter().map(|v| v*v).sum::<f64>().sqrt(); }
    let mut s = 0.0;
    for i in 0..vals.len() { for j in 0..vals.len() {
        s += cqc_rho(omega[i], omega[j], zeta) * vals[i] * vals[j];
    } }
    s.max(0.0).sqrt()
}

#[derive(Deserialize)]
struct ModalInput { #[serde(flatten)] spec: SpecParams, stories: Vec<Story>,
    #[serde(default = "d_cqc")] combination: String }
fn d_cqc() -> String { "cqc".into() }

fn modal_compute(inp: &ModalInput) -> Result<serde_json::Value, String> {
    let (sds, sd1, t0d, ..) = spec_params(&inp.spec)?;
    let md = shear_modes(&inp.stories)?;
    let n = inp.stories.len();
    let zeta = inp.spec.damping_pct / 100.0;
    let mut modes_json = vec![];
    // per-mode responses [mode][floor]
    let (mut disp, mut drift, mut shear, mut moment) = (vec![], vec![], vec![], vec![]);
    let mut base_shears = vec![];
    for r in 0..n {
        let t = 2.0*std::f64::consts::PI / md.omega[r];
        let sa_r = sa(t, sds, sd1, t0d);
        let sd_r = sa_r * 9.81 / (md.omega[r]*md.omega[r]);
        let u: Vec<f64> = (0..n).map(|i| md.gamma[r]*md.phi[r][i]*sd_r).collect();
        let f: Vec<f64> = (0..n).map(|i| md.gamma[r]*sa_r*inp.stories[i].weight*md.phi[r][i]).collect();
        let (mut dr, mut sh, mut mo) = (vec![], vec![], vec![]);
        for i in 0..n {
            let h_below = if i==0 {0.0} else {inp.stories[i-1].height};
            let story_h = inp.stories[i].height - h_below;
            if story_h <= 0.0 { return Err("樓層高度須由下而上遞增".into()); }
            dr.push((u[i] - if i==0 {0.0} else {u[i-1]}) / story_h);
            sh.push((i..n).map(|j| f[j]).sum::<f64>());
            mo.push((i..n).map(|j| f[j]*(inp.stories[j].height - h_below)).sum::<f64>());
        }
        base_shears.push(sh[0]);
        modes_json.push(serde_json::json!({"mode":r+1,"period":t,"omega":md.omega[r],"sa":sa_r,
            "gamma":md.gamma[r],"eff_mass_ratio":md.eff_ratio[r],"phi":md.phi[r],"base_shear":sh[0]}));
        disp.push(u); drift.push(dr); shear.push(sh); moment.push(mo);
    }
    let comb = |mat: &Vec<Vec<f64>>, i: usize| combine(&(0..n).map(|r| mat[r][i]).collect::<Vec<_>>(), &md.omega, zeta, &inp.combination);
    let floors: Vec<_> = (0..n).map(|i| serde_json::json!({
        "name": inp.stories[i].name, "height": inp.stories[i].height,
        "disp_m": comb(&disp,i), "drift_ratio": comb(&drift,i),
        "shear": comb(&shear,i), "overturning": comb(&moment,i)})).collect();
    Ok(serde_json::json!({"combination": inp.combination, "sds": sds, "sd1": sd1, "t0d": t0d,
        "modes": modes_json, "floors": floors,
        "base_shear": combine(&base_shears, &md.omega, zeta, &inp.combination),
        "note":"剪力建築模型多振態反應譜（設計譜 SaD）；各量為峰值包絡、不同時滿足平衡；層間位移角先算振態層間位移再疊加。未含規範動力分析基底剪力縮放/扭矩等規定，須依規範第三章檢核。","note_en":"Shear-building modal response spectrum (design spectrum SaD); values are peak envelopes, not simultaneous equilibrium; drift combined from modal drifts. Code base-shear scaling/torsion checks (Chapter 3) not included."}))
}
async fn api_modal(Json(inp): Json<ModalInput>) -> impl IntoResponse {
    match modal_compute(&inp) { Ok(o) => Json(o).into_response(),
        Err(e) => err_resp(e) }
}

#[derive(Deserialize)]
struct SdofInput { period: f64, #[serde(default = "d_xi")] damping_pct: f64,
    #[serde(default = "d_dt")] dt: f64, #[serde(default)] accel_g: Vec<f64>,
    #[serde(default)] builtin: Option<String>, #[serde(default = "d_dur")] duration: f64,
    #[serde(default = "d_amp")] amplitude_g: f64 }
fn d_dt() -> f64 { 0.01 } fn d_dur() -> f64 { 10.0 } fn d_amp() -> f64 { 0.4 }
fn sdof_compute(inp: &SdofInput) -> Result<serde_json::Value, String> {
    if inp.period <= 0.0 || inp.dt <= 0.0 { return Err("period/dt 須大於 0".into()); }
    let ag: Vec<f64> = if !inp.accel_g.is_empty() { inp.accel_g.clone() } else {
        let steps = (inp.duration / inp.dt) as usize;
        if steps > 200_000 { return Err("步數過多".into()); }
        (0..=steps).map(|i| { let t = i as f64 * inp.dt;
            match inp.builtin.as_deref() {
                Some("pulse") => if t < inp.period/2.0 { inp.amplitude_g * (std::f64::consts::PI*t/(inp.period/2.0)).sin() } else { 0.0 },
                _ => inp.amplitude_g * (2.0*std::f64::consts::PI*t/inp.period).sin() * (-0.15*t).exp(),
            } }).collect()
    };
    if ag.len() > 200_000 { return Err("地震波點數過多（上限200000）".into()); }
    let w = 2.0*std::f64::consts::PI / inp.period;
    let zeta = inp.damping_pct / 100.0;
    let (m, k) = (1.0, w*w);
    let c = 2.0*zeta*w;
    let (beta, gamma_n) = (0.25, 0.5);
    let dt = inp.dt;
    let a0 = 1.0/(beta*dt*dt); let a1 = gamma_n/(beta*dt); let a2 = 1.0/(beta*dt);
    let a3 = 1.0/(2.0*beta)-1.0; let a4 = gamma_n/beta-1.0; let a5 = dt*(gamma_n/(2.0*beta)-1.0);
    let khat = k + a0*m + a1*c;
    let (mut u, mut v, mut acc): (f64,f64,f64) = (0.0, 0.0, -ag[0]*9.81);
    let (mut peak_u, mut peak_v, mut peak_a) = (0.0f64, 0.0f64, 0.0f64);
    let stride = (ag.len()/500).max(1);
    let mut series = vec![];
    for i in 0..ag.len() {
        if i % stride == 0 { series.push(serde_json::json!([i as f64*dt, u, v, (acc + ag[i]*9.81)/9.81])); }
        peak_u = peak_u.max(u.abs()); peak_v = peak_v.max(v.abs());
        peak_a = peak_a.max(((acc + ag[i]*9.81)/9.81).abs());
        if i+1 >= ag.len() { break; }
        let p = -m * ag[i+1] * 9.81;
        let phat = p + m*(a0*u + a2*v + a3*acc) + c*(a1*u + a4*v + a5*acc);
        let u_new = phat / khat;
        let acc_new = a0*(u_new-u) - a2*v - a3*acc;
        v = v + dt*((1.0-gamma_n)*acc + gamma_n*acc_new);
        u = u_new; acc = acc_new;
    }
    Ok(serde_json::json!({"period":inp.period,"dt":dt,"points":ag.len(),
        "peak_disp_m":peak_u,"peak_vel_m_s":peak_v,"peak_abs_accel_g":peak_a,
        "series":series,"note":"Newmark 平均加速度法（β=1/4,γ=1/2）；series=[t,u(m),v(m/s),絕對加速度(g)]；dt 建議 ≤ T/20","note_en":"Newmark average-acceleration method (beta=1/4, gamma=1/2); series=[t, u(m), v(m/s), absolute acceleration(g)]; dt <= T/20 recommended"}))
}
async fn api_sdof(Json(inp): Json<SdofInput>) -> impl IntoResponse {
    match sdof_compute(&inp) { Ok(o) => Json(o).into_response(),
        Err(e) => err_resp(e) }
}

#[derive(Deserialize)]
struct PushoverInput { #[serde(flatten)] spec: SpecParams, stories: Vec<Story> }
fn pushover_compute(inp: &PushoverInput) -> Result<serde_json::Value, String> {
    let (sds, sd1, t0d, ..) = spec_params(&inp.spec)?;
    let md = shear_modes(&inp.stories)?;
    let n = inp.stories.len();
    if inp.stories.iter().any(|s| s.yield_shear.map(|y| y<=0.0).unwrap_or(true)) {
        return Err("每層須提供 yield_shear（降伏層剪力）".into());
    }
    if inp.stories.iter().any(|s| s.alpha < 0.0) { return Err("alpha（降伏後勁度比）須 ≥ 0（軟化模型未支援）".into()); }
    let total_w: f64 = inp.stories.iter().map(|s| s.weight).sum();
    let mut pattern: Vec<f64> = (0..n).map(|i| inp.stories[i].weight * md.phi[0][i]).collect();
    let psum: f64 = pattern.iter().sum();
    for x in pattern.iter_mut() { *x /= psum; }
    let cum: Vec<f64> = (0..n).map(|i| pattern[i..].iter().sum()).collect();
    let yield_lambda: Vec<f64> = (0..n).map(|i| inp.stories[i].yield_shear.unwrap() / cum[i]).collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&x,&y| yield_lambda[x].partial_cmp(&yield_lambda[y]).unwrap());
    let lam_max = yield_lambda.iter().cloned().fold(0.0, f64::max) * 1.6;
    let roof_at = |lam: f64| -> f64 {
        (0..n).map(|i| { let vi = lam * cum[i]; let vy = inp.stories[i].yield_shear.unwrap();
            let ki = inp.stories[i].stiffness;
            if vi <= vy { vi/ki } else if inp.stories[i].alpha > 0.0 { vy/ki + (vi-vy)/(inp.stories[i].alpha*ki) } else { vy/ki } }).sum()
    };
    let alpha1 = md.eff_ratio[0];
    let curve: Vec<_> = (0..=50).map(|i| { let lam = lam_max * i as f64 / 50.0; let roof = roof_at(lam);
        serde_json::json!({"base_shear":lam,"roof_disp_m":roof,
            "sa_g":(lam/total_w)/alpha1,"sd_m":roof/md.gamma[0]}) }).collect();
    let t1 = 2.0*std::f64::consts::PI/md.omega[0];
    let sa_d = sa(t1, sds, sd1, t0d);
    let sd_demand = sa_d * 9.81 / (md.omega[0]*md.omega[0]);
    let roof_demand = md.gamma[0] * sd_demand;
    let first = order[0];
    let roof_yield = roof_at(yield_lambda[first]);
    Ok(serde_json::json!({"period1":t1,"gamma1":md.gamma[0],"alpha1":alpha1,"pattern":pattern,
        "yield_order": order.iter().map(|&i| serde_json::json!({"name":inp.stories[i].name,"base_shear_at_yield":yield_lambda[i]})).collect::<Vec<_>>(),
        "curve":curve,"demand":{"sa_g":sa_d,"sd_m":sd_demand,"roof_disp_m":roof_demand},
        "ductility_approx": roof_demand/roof_yield,
        "note":"簡化 pushover：雙線性層彈簧、一階振態載重型式、等位移需求估計；非 ATC-40/FEMA440 性能點程序，僅供初步評估","note_en":"Simplified pushover: bilinear story springs, first-mode load pattern, equal-displacement demand estimate; not an ATC-40/FEMA 440 performance-point procedure; preliminary use only"}))
}
async fn api_pushover(Json(inp): Json<PushoverInput>) -> impl IntoResponse {
    match pushover_compute(&inp) { Ok(o) => Json(o).into_response(),
        Err(e) => err_resp(e) }
}


// ---- 學校耐震初評/詳評 + 規範關鍵字查詢 ----
// 依據：教育部國教署校舍耐震能力初步評估作業規範（106年）、NCREE 校舍初評方法、
// 詳評容量需求比 CDR（容量譜法 TEASPA）、材料試驗取樣數量（詳評契約範本）。
#[derive(Deserialize)]
struct SchoolPrelimInput {
    #[serde(default)] e: Option<f64>,           // 基本耐震性能 E（直接輸入）
    #[serde(default)] a_c: f64, #[serde(default)] a_rcw: f64, // 一樓柱/RC牆斷面積 cm2
    #[serde(default)] a_bw4: f64, #[serde(default)] a_bw3: f64, // 磚牆四面/三面圍束 cm2
    #[serde(default)] floor_area_cm2: f64,      // 二樓以上樓地板總面積 cm2
    #[serde(default)] z_code: f64,              // 震區係數
    #[serde(default="d_one")] q1: f64, #[serde(default="d_one")] q2: f64,
    #[serde(default="d_one")] q3: f64, #[serde(default="d_one")] q4: f64,
    #[serde(default="d_one")] q5: f64, #[serde(default="d_one")] q6: f64,
}
fn d_one() -> f64 { 1.0 }
fn school_prelim(inp: &SchoolPrelimInput) -> Result<serde_json::Value, String> {
    let e = if let Some(e) = inp.e { e } else {
        if inp.floor_area_cm2 <= 0.0 || inp.z_code <= 0.0 { return Err("請輸入 E，或柱/牆斷面積+樓地板面積+震區係數".into()); }
        // E = (0.5*Ac + 5*ARCW + 8*ABW4 + 4*ABW3) / (Af * Zcode) * 10 （NCREE 初評表，單位強度法簡化式）
        (0.5*inp.a_c + 5.0*inp.a_rcw + 8.0*inp.a_bw4 + 4.0*inp.a_bw3) / (inp.floor_area_cm2 * inp.z_code) * 10.0
    };
    let qs = [inp.q1, inp.q2, inp.q3, inp.q4, inp.q5, inp.q6];
    if qs.iter().any(|q| *q <= 0.0 || *q > 1.5) { return Err("q1–q6 調整因子須為正值（依初評表查值）".into()); }
    let q: f64 = qs.iter().product();
    let is = e * q;
    let (level, advice, level_en, advice_en) = if is < 80.0 { ("確有疑慮", "耐震能力不足、嚴重損壞疑慮，優先辦理詳細評估", "Serious concern", "Inadequate seismic capacity / serious damage concern; detailed evaluation first") }
        else if is < 100.0 { ("有疑慮", "耐震能力不足疑慮，排入詳細評估", "Concern", "Possible inadequate seismic capacity; schedule detailed evaluation") }
        else { ("尚無疑慮", "尚無耐震安全疑慮，定期檢視維護", "Acceptable", "No seismic safety concern; inspect and maintain periodically") };
    Ok(serde_json::json!({"e":e,"q":q,"is":is,"level":level,"advice":advice,"level_en":level_en,"advice_en":advice_en,
        "q_factors":{"q1_symmetry":inp.q1,"q2_soft_story":inp.q2,"q3_crack_corrosion":inp.q3,"q4_deformation":inp.q4,"q5_plan":inp.q5,"q6_short_column":inp.q6},
        "thresholds":"Is<80 確有疑慮優先詳評；80–100 有疑慮；≥100 尚無疑慮（475年回歸期）",
        "thresholds_en":"Is<80 serious concern, detailed evaluation first; 80-100 concern; >=100 acceptable (475-yr return period)",
        "note":"初評僅供篩選排序，結論須經專業技師評估簽證；q 值依國教署106年初評作業規範/NCREE初評表查值",
        "note_en":"Preliminary evaluation is for screening/prioritization only; conclusions require licensed engineer certification; q values per MOE 2017 preliminary specification / NCREE table"}))
}
async fn api_school_prelim(Json(inp): Json<SchoolPrelimInput>) -> impl IntoResponse {
    match school_prelim(&inp) { Ok(o)=>Json(o).into_response(), Err(e)=>err_resp(e) }
}

#[derive(Deserialize)]
struct SchoolDetailInput {
    capacity_pga_g: f64, demand_pga_g: f64, #[serde(default="d_i")] importance: f64,
    #[serde(default)] floor_areas_m2: Vec<f64>,   // 各層樓地板面積
    #[serde(default)] total_area_m2: f64,
    #[serde(default)] unit_cost_ntd_m2: Option<f64>, // 補強單價（使用者輸入現行值）
    #[serde(default)] stories: u32,
}
fn school_detail(inp: &SchoolDetailInput) -> Result<serde_json::Value, String> {
    if inp.capacity_pga_g <= 0.0 || inp.demand_pga_g <= 0.0 || inp.importance <= 0.0 { return Err("容量/需求PGA與用途係數須大於0".into()); }
    let cdr = inp.capacity_pga_g / (inp.demand_pga_g * inp.importance);
    let (level, advice, level_en, advice_en) = if cdr >= 1.0 { ("合格", "耐震容量達需求，無須補強", "Pass", "Seismic capacity meets demand; no retrofit needed") }
        else if cdr >= 0.5 { ("不合格", "須補強（目標 CDR≥1）或拆建評估", "Fail", "Retrofit required (target CDR>=1) or evaluate rebuild") }
        else { ("高震損風險", "優先處理：補強或拆建，必要時限制使用", "High damage risk", "Priority action: retrofit or rebuild; restrict use if necessary") };
    // 材料試驗數量（詳評契約範本）：鑽心 每層 A≤600 至少3，A>600 N=3+(A-600)/400 無條件進位；氯離子每層至少1；中性化同鑽心；保護層/鋼筋探測梁柱各至少3處
    let mut tests = vec![];
    let (mut tc, mut tcl, mut tcover) = (0u32, 0u32, 0u32);
    for (i,a) in inp.floor_areas_m2.iter().enumerate() {
        if *a <= 0.0 { return Err("各層面積須大於0".into()); }
        let cores = if *a <= 600.0 { 3 } else { 3 + ((*a-600.0)/400.0).ceil() as u32 };
        tc += cores; tcl += 1; tcover += 6;
        tests.push(serde_json::json!({"floor":i+1,"area_m2":a,"cores":cores,"chloride":1,"carbonation":cores,"cover_beam_column_each":3,"rebar_scan_beam_column_each":3}));
    }
    let area = if inp.total_area_m2 > 0.0 { inp.total_area_m2 } else { inp.floor_areas_m2.iter().sum() };
    let unit = inp.unit_cost_ntd_m2.unwrap_or(4000.0);
    let methods = serde_json::json!([
        {"method":"擴柱","en":"Column jacketing","適用":"柱強度/韌性不足","applicable_en":"Inadequate column strength/ductility","優點":"施工單純、影響空間小","pros_en":"Simple construction, small space impact","限制":"增重、基礎負擔增加","limits_en":"Added weight and foundation load"},
        {"method":"翼牆","en":"Wing walls","適用":"柱兩側增設、提升強度勁度","applicable_en":"Added beside columns to raise strength/stiffness","優點":"效果佳、常見於校舍","pros_en":"Effective; common in school buildings","限制":"開窗面受限、短柱效應注意","limits_en":"Limited by window walls; watch short-column effect"},
        {"method":"剪力牆","en":"Shear walls","適用":"整體強度勁度大幅不足","applicable_en":"Major overall strength/stiffness deficiency","優點":"提升最大","pros_en":"Largest improvement","限制":"基礎補強、平面配置影響","limits_en":"Foundation strengthening; plan layout impact"},
        {"method":"鋼斜撐","en":"Steel braces","適用":"勁度不足、採光需求","applicable_en":"Stiffness deficiency with daylighting needs","優點":"乾式施工、工期短","pros_en":"Dry construction, short schedule","限制":"接頭設計、挫屈","limits_en":"Connection design and buckling"},
        {"method":"碳纖維包覆","en":"CFRP wrapping","適用":"柱韌性/剪力補強","applicable_en":"Column ductility/shear retrofit","優點":"不增斷面、施工快","pros_en":"No section enlargement, fast","限制":"防火、防撞、強度提升有限","limits_en":"Fire/impact protection; limited strength gain"},
        {"method":"隔震/消能","en":"Isolation/damping","適用":"重要建築","applicable_en":"Important buildings","優點":"降低地震力","pros_en":"Reduces seismic force","限制":"六層以下一般校舍不宜、造價高","limits_en":"Not recommended for ordinary school buildings up to 6 stories; high cost"}]);
    Ok(serde_json::json!({"cdr":cdr,"level":level,"advice":advice,"level_en":level_en,"advice_en":advice_en,
        "target":"補強後 CDR≥1","target_en":"Post-retrofit CDR>=1","tests_per_floor":tests,
        "tests_total":{"cores":tc,"chloride":tcl,"carbonation":tc,"cover_points":tcover},
        "methods":methods,
        "cost_estimate":{"area_m2":area,"unit_cost_ntd_m2":unit,"total_ntd":area*unit,
            "basis":"補強單價原則≤4,000元/m²（108年）；現行單價請以使用者輸入為準，修復費另計","basis_en":"Unit-cost principle <= NT$4,000/m2 (2019); use current entered unit cost; repair cost extra"},
        "note":"詳評以容量譜法（TEASPA）求容量PGA；結論與補強設計須經專業技師簽證。CDR<0.5為計畫分流優先，非拆除硬門檻","note_en":"Capacity PGA from capacity-spectrum method (TEASPA); conclusions and retrofit design require licensed engineer certification. CDR<0.5 is program triage priority, not a hard demolition threshold"}))
}
async fn api_school_detail(Json(inp): Json<SchoolDetailInput>) -> impl IntoResponse {
    match school_detail(&inp) { Ok(o)=>Json(o).into_response(), Err(e)=>err_resp(e) }
}

// 規範摘要庫（摘要非全文；來源：建築物耐震設計規範及解說111年修正/113年部分修正、校舍評估相關規定）
struct CodeEntry { id:&'static str, title_zh:&'static str, title_en:&'static str, ref_:&'static str, keywords:&'static str, summary_zh:&'static str, summary_en:&'static str }
const CODE_ENTRIES: &[CodeEntry] = &[
CodeEntry{id:"1.1",title_zh:"耐震設計基本原則",title_en:"Seismic design philosophy",ref_:"規範第1章",keywords:"原則 中震不壞 大震不倒 philosophy",summary_zh:"中度地震保持彈性、設計地震容許塑性變形但韌性需求不超過容量、最大考量地震不崩塌。",summary_en:"Elastic under moderate quakes, ductile yielding under design quake, no collapse under MCE."},
CodeEntry{id:"1.3",title_zh:"結構系統與韌性容量R",title_en:"Structural systems and ductility R",ref_:"表1-3",keywords:"R 韌性容量 結構系統 抗彎矩構架 剪力牆 ductility",summary_zh:"依系統別查R：特殊抗彎矩構架4.8、二元系統4.8、RC牆3.6等。",summary_en:"R by system: SMRF 4.8, dual system 4.8, RC wall 3.6, etc."},
CodeEntry{id:"1.6",title_zh:"平面立面不規則性",title_en:"Plan/vertical irregularity",ref_:"1.6節 表1-2",keywords:"不規則 凹角 軟弱層 扭矩 irregularity soft story",summary_zh:"凹角、軟弱層、扭矩不規則等判定與設計要求。",summary_en:"Re-entrant corner, soft story and torsional irregularity checks."},
CodeEntry{id:"2.1",title_zh:"靜力與動力分析適用範圍",title_en:"Static vs dynamic analysis scope",ref_:"2.1節",keywords:"靜力 動力 50m 15層 static dynamic",summary_zh:"靜力適用高度未達50m或未達15層規則性建築；其餘動力分析。",summary_en:"Static method for regular buildings <50m or <15 stories; otherwise dynamic."},
CodeEntry{id:"2.2",title_zh:"設計水平總橫力V",title_en:"Design base shear V",ref_:"式2-1~2-3",keywords:"地震力 基底剪力 V VD base shear",summary_zh:"VD=I/(1.4αy)·(SaD/Fu)m·W，另檢核V*與VM取大。",summary_en:"VD=I/(1.4αy)·(SaD/Fu)m·W, checked against V* and VM."},
CodeEntry{id:"2.3",title_zh:"震區劃分與譜係數",title_en:"Seismic zones and spectral coefficients",ref_:"表2-1",keywords:"震區 SSD S1D SSM S1M 鄉鎮市區 zone",summary_zh:"全國327鄉鎮市區475/2500年短週期與1秒譜加速度係數。",summary_en:"SSD/S1D/SSM/S1M for all 327 townships/districts."},
CodeEntry{id:"2.3f",title_zh:"鄰近斷層工址",title_en:"Near-fault sites",ref_:"表2-3-1~2-3-4",keywords:"斷層 近斷層 距離內插 fault",summary_zh:"鄰近活動斷層依距離內插譜係數，13組斷層。",summary_en:"Near-fault coefficients interpolated by distance, 13 fault groups."},
CodeEntry{id:"2.5",title_zh:"工址地盤分類與放大係數",title_en:"Site class and amplification Fa/Fv",ref_:"2.5節 表2-4",keywords:"地盤 VS30 Fa Fv 放大 site class",summary_zh:"第一類≥270、第二類180–270、第三類<180 m/s；Fa/Fv依表內插。",summary_en:"Site classes by VS30; Fa/Fv interpolated from tables."},
CodeEntry{id:"2.6",title_zh:"基本振動週期",title_en:"Fundamental period",ref_:"2.6節",keywords:"週期 經驗公式 hn period",summary_zh:"鋼0.085hn^3/4、RC0.070hn^3/4、其他0.050hn^3/4；動力週期上限1.4倍。",summary_en:"Empirical period formulas; dynamic period capped at 1.4× empirical."},
CodeEntry{id:"2.7",title_zh:"臺北盆地微分區",title_en:"Taipei Basin micro-zones",ref_:"2.7節 表2-6",keywords:"臺北盆地 微分區 SDS T0 basin",summary_zh:"三微分區SDS=0.6、SMS=0.8，T0=1.60/1.30/1.05s。",summary_en:"Three basin zones, SDS=0.6, SMS=0.8, T0=1.60/1.30/1.05s."},
CodeEntry{id:"2.8",title_zh:"用途係數I",title_en:"Importance factor I",ref_:"2.8節",keywords:"用途係數 重要性 學校 醫院 importance",summary_zh:"第一/二類1.5、第三類1.25、第四類1.0；學校屬第二類。",summary_en:"I=1.5/1.25/1.0 by occupancy; schools are category 2."},
CodeEntry{id:"2.9",title_zh:"韌性折減Fu與αy",title_en:"Ductility reduction Fu and αy",ref_:"2.9節 式2-10~2-12",keywords:"Fu Ra 折減 alpha_y ductility reduction",summary_zh:"Ra=1+(R-1)/1.5（盆地/2）；Fu依週期與T0分段；αy RC1.5、鋼1.2/1.0。",summary_en:"Ra and Fu period-dependent reduction; αy by material/design method."},
CodeEntry{id:"2.10",title_zh:"最小設計地震力V*與VM",title_en:"Minimum design forces V* and VM",ref_:"2.10節",keywords:"V* VM 中小度 最大考量 避免降伏 崩塌 minimum",summary_zh:"V*中小度地震避免降伏、VM最大考量避免崩塌，與VD取大。",summary_en:"V* avoids yielding, VM avoids collapse; governing is the maximum."},
CodeEntry{id:"2.11",title_zh:"地震力豎向分配",title_en:"Vertical distribution of seismic force",ref_:"2.11節 式2-14/2-15",keywords:"豎向分配 Ft 屋頂集中橫力 Fx distribution",summary_zh:"Ft=0.07TV≤0.25V（T>0.7s）；Fx依重量×高度分配。",summary_en:"Ft top force and Fx distributed by weight×height."},
CodeEntry{id:"2.12",title_zh:"層間位移角限制",title_en:"Story drift limits",ref_:"第2章",keywords:"層間位移角 drift 位移限制",summary_zh:"設計地震下層間變位角限制，依規範值檢核。",summary_en:"Inter-story drift ratio limits under design earthquake."},
CodeEntry{id:"3.1",title_zh:"動力分析方法",title_en:"Dynamic analysis method",ref_:"第3章",keywords:"動力 多振態 反應譜疊加 CQC SRSS modal",summary_zh:"多振態反應譜疊加，振態數與疊加法則依規範；基底剪力縮放檢核。",summary_en:"Modal response spectrum analysis with base shear scaling."},
CodeEntry{id:"3.2",title_zh:"阻尼修正BS/B1",title_en:"Damping modification BS/B1",ref_:"表3-1",keywords:"阻尼 damping BS B1",summary_zh:"ξ=5%為1.0；ξ=10% BS=1.33、B1=1.25，表內插。",summary_en:"Damping factors interpolated; 1.0 at 5% damping."},
CodeEntry{id:"3.3",title_zh:"意外扭矩",title_en:"Accidental torsion",ref_:"第3章",keywords:"扭矩 意外扭矩 torsion eccentricity",summary_zh:"質量中心偏移意外扭矩之動力效應計入。",summary_en:"Accidental eccentricity torsional effects included."},
CodeEntry{id:"4",title_zh:"非結構構材與設備",title_en:"Nonstructural components",ref_:"第4章",keywords:"非結構 設備 固定 nonstructural",summary_zh:"非結構牆、設備與管線之耐震設計與固定。",summary_en:"Seismic design and anchorage of nonstructural components."},
CodeEntry{id:"5",title_zh:"雜項工作物",title_en:"Miscellaneous structures",ref_:"第5章",keywords:"雜項工作物 水塔 招牌 miscellaneous",summary_zh:"水塔、招牌、圍牆等雜項工作物地震力。",summary_en:"Seismic forces for tanks, signs, walls and similar structures."},
CodeEntry{id:"6",title_zh:"既有建築耐震評估",title_en:"Existing building evaluation",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第8章",keywords:"既有建築 第八章 評估 補強 existing evaluation retrofit",summary_zh:"既有建築耐震能力評估與補強原則。",summary_en:"Evaluation and retrofit principles for existing buildings."},
CodeEntry{id:"7",title_zh:"隔震建築設計",title_en:"Seismically isolated buildings",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第9章",keywords:"隔震 第九章 支承 位移 isolation bearing",summary_zh:"隔震層設計位移、等效阻尼與檢核。",summary_en:"Isolation design displacement and effective damping."},
CodeEntry{id:"8",title_zh:"消能建築設計",title_en:"Energy-dissipation buildings",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第10章",keywords:"消能 第十章 阻尼器 damper energy dissipation",summary_zh:"消能元件等效阻尼與設計要求。",summary_en:"Dampers and equivalent damping requirements."},
CodeEntry{id:"9",title_zh:"工址地盤與液化",title_en:"Site soil and liquefaction",ref_:"相關章節",keywords:"液化 地盤 土壤 liquefaction soil",summary_zh:"液化潛勢評估與地盤改良考量。",summary_en:"Liquefaction potential assessment and ground improvement."},
CodeEntry{id:"10",title_zh:"基礎耐震設計",title_en:"Foundation seismic design",ref_:"相關章節",keywords:"基礎 樁 foundation pile",summary_zh:"基礎與樁之地震力傳遞與檢核。",summary_en:"Foundation and pile seismic load transfer checks."},
CodeEntry{id:"11",title_zh:"鋼結構韌性設計",title_en:"Steel ductile design",ref_:"相關規範",keywords:"鋼結構 韌性 接頭 steel ductile",summary_zh:"鋼構架韌性細部、強柱弱梁與接頭要求。",summary_en:"Steel frame ductile detailing and strong-column weak-beam."},
CodeEntry{id:"12",title_zh:"RC韌性設計",title_en:"RC ductile design",ref_:"混凝土結構設計規範",keywords:"RC 圍束 箍筋 塑鉸 confinement",summary_zh:"柱圍束、梁柱接頭剪力與塑鉸區細部。",summary_en:"Confinement, joint shear and plastic hinge detailing."},
CodeEntry{id:"13",title_zh:"短柱效應",title_en:"Short column effect",ref_:"評估/設計要點",keywords:"短柱 窗台 short column",summary_zh:"窗台造成短柱剪力破壞，校舍常見缺失。",summary_en:"Window-sill short columns prone to shear failure in schools."},
CodeEntry{id:"14",title_zh:"軟弱層",title_en:"Soft story",ref_:"表1-2",keywords:"軟弱層 牆體中斷 soft story",summary_zh:"牆體於下一樓層中斷比例判定軟弱層顯著性。",summary_en:"Soft story judged by wall discontinuity ratio."},
CodeEntry{id:"15",title_zh:"反應譜形狀",title_en:"Design response spectrum shape",ref_:"表2-5",keywords:"反應譜 Sa T0 平台 spectrum shape",summary_zh:"四段譜型：上升、平台SDS、SD1/T、0.4SDS下限。",summary_en:"Four-segment spectrum: rise, plateau, SD1/T, 0.4SDS floor."},
CodeEntry{id:"16",title_zh:"容量譜法",title_en:"Capacity spectrum method",ref_:"詳評方法",keywords:"容量譜 pushover 側推 capacity spectrum",summary_zh:"側推曲線轉容量譜與需求譜交點求性能點。",summary_en:"Pushover curve converted to capacity spectrum vs demand."},
CodeEntry{id:"17",title_zh:"歷時分析",title_en:"Time history analysis",ref_:"動力分析",keywords:"歷時 Newmark 地震波 time history",summary_zh:"輸入地震波逐步積分求反應歷時。",summary_en:"Step-by-step integration under ground motion records."},
CodeEntry{id:"18",title_zh:"P-Δ效應",title_en:"P-Delta effect",ref_:"分析要點",keywords:"P-Delta 二階 穩定 stability",summary_zh:"重力載重與側移二階效應檢核。",summary_en:"Second-order gravity-drift stability check."},
CodeEntry{id:"19",title_zh:"傾覆力矩",title_en:"Overturning moment",ref_:"分析要點",keywords:"傾覆 overturning 基礎",summary_zh:"各層地震力對基面力矩與基礎抗傾倒。",summary_en:"Overturning moment at base and foundation stability."},
CodeEntry{id:"20",title_zh:"設計地震與最大考量地震",title_en:"DBE and MCE",ref_:"2.2節",keywords:"475年 2500年 DBE MCE 回歸期",summary_zh:"設計地震475年、最大考量約2500年回歸期。",summary_en:"Design earthquake 475-yr, MCE about 2500-yr return period."},
CodeEntry{id:"21",title_zh:"強柱弱梁",title_en:"Strong column weak beam",ref_:"韌性設計",keywords:"強柱弱梁 塑鉸機制 mechanism",summary_zh:"梁端先降伏形成韌性機制，避免柱鉸崩塌。",summary_en:"Beam hinging mechanism avoids column-hinge collapse."},
CodeEntry{id:"22",title_zh:"剪力牆設計",title_en:"Shear wall design",ref_:"相關規範",keywords:"剪力牆 邊界構材 shear wall boundary",summary_zh:"牆剪力強度、邊界構材圍束與開口補強。",summary_en:"Wall shear strength, boundary confinement, openings."},
CodeEntry{id:"23",title_zh:"斜撐與BRB",title_en:"Braces and BRB",ref_:"相關規範",keywords:"斜撐 BRB 挫屈束制 brace",summary_zh:"挫屈束制支撐R=4.8，接頭與核心設計。",summary_en:"Buckling-restrained braces R=4.8, connection design."},
CodeEntry{id:"24",title_zh:"補強工法選擇",title_en:"Retrofit method selection",ref_:"補強要點",keywords:"補強 擴柱 翼牆 鋼斜撐 碳纖維 retrofit",summary_zh:"擴柱/翼牆/剪力牆/鋼斜撐/碳纖維依缺失與空間選擇。",summary_en:"Jacketing, wing walls, shear walls, braces, CFRP by deficiency."},
CodeEntry{id:"25",title_zh:"耐震指標Is",title_en:"Seismic index Is",ref_:"校舍初評",keywords:"Is 初評 E Q 耐震指標 school preliminary",summary_zh:"Is=E×Q；<80確有疑慮、80–100有疑慮、≥100尚無疑慮。",summary_en:"Is=E×Q; <80 serious concern, 80–100 concern, ≥100 acceptable."},
CodeEntry{id:"26",title_zh:"初評調整因子q1–q6",title_en:"Preliminary factors q1–q6",ref_:"國教署106年",keywords:"q1 q2 q3 q4 q5 q6 對稱 軟弱層 裂縫 短柱 factors",summary_zh:"對稱性/軟弱層/裂縫鏽蝕/變形/平面耐震性/短柱六因子乘積Q。",summary_en:"Six adjustment factors product Q for school screening."},
CodeEntry{id:"27",title_zh:"詳評CDR",title_en:"Detailed evaluation CDR",ref_:"校舍詳評",keywords:"CDR 容量需求比 詳評 容量PGA capacity demand ratio",summary_zh:"CDR=容量PGA/(475年需求PGA×I)；≥1合格、<1補強、<0.5優先。",summary_en:"CDR=capacity PGA/(demand PGA×I); ≥1 pass, <1 retrofit."},
CodeEntry{id:"28",title_zh:"材料試驗取樣",title_en:"Material testing sampling",ref_:"詳評契約範本",keywords:"鑽心 氯離子 中性化 保護層 鋼筋探測 cores chloride",summary_zh:"鑽心每層A≤600至少3、A>600加(A-600)/400進位；氯離子每層至少1。",summary_en:"Core sampling formula; at least one chloride test per floor."},
CodeEntry{id:"29",title_zh:"補強經費概估",title_en:"Retrofit cost estimate",ref_:"108年原則",keywords:"經費 單價 4000 補強費用 cost",summary_zh:"補強單價原則≤4,000元/m²（108年），現行以核定單價為準。",summary_en:"Retrofit unit cost principle ≤NT$4,000/m² (2019), use current rates."},
CodeEntry{id:"30",title_zh:"學校用途係數",title_en:"School importance factor",ref_:"2.8節",keywords:"學校 I=1.5 用途係數 school importance",summary_zh:"學校建築屬第二類，I=1.5。",summary_en:"School buildings category 2, I=1.5."},
CodeEntry{id:"BLD-1",title_zh:"建築物耐震設計規範總覽（十章）",title_en:"Building seismic code overview (10 chapters)",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第1–10章及附錄A–C",keywords:"建築物耐震設計規範 總覽 十章 building seismic code overview",summary_zh:"第1章原則與系統、第2章靜力、第3章動力、第4章非結構、第5章雜項、第6章詳細要求、第7章品管、第8章既有評估補強、第9章隔震、第10章消能。",summary_en:"Chapters 1-10: principles, static/dynamic analysis, nonstructural, miscellaneous, detailing, QC, existing buildings, isolation and damping."},
CodeEntry{id:"BLD-2",title_zh:"近斷層效應與研修警示",title_en:"Near-fault effect and revision warning",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜表2-3；監察院114/12/18糾正",keywords:"近斷層 監察院 糾正 第一類活動斷層 研修 near fault warning",summary_zh:"現行近斷層效應僅計第一類活動斷層，監察院114/12/18糾正後研修中；使用表2-3應留意後續修正公告。",summary_en:"Near-fault provisions currently cover category-1 active faults; under revision after the 2025 Control Yuan correction."},
CodeEntry{id:"BLD-3",title_zh:"耐震工程品管與附錄",title_en:"Seismic construction quality control and appendices",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第7章、附錄A–C",keywords:"品管 施工 附錄 檢驗 quality control appendix",summary_zh:"耐震工程材料、施工與檢驗品管要求，附錄提供補充方法與資料。",summary_en:"Material, construction and inspection QC for seismic works, with appendices."},
CodeEntry{id:"REG-1",title_zh:"建築技術規則耐震授權與抗震系統",title_en:"Building Technical Regulations: authorization and systems",ref_:"建築技術規則建築構造編｜內政部｜112/5/10修正、113/1/1施行｜第41-1、42條",keywords:"建築技術規則 構造編 第42條 抗震系統 technical regulations article 42",summary_zh:"第41-1條授權耐震規範另定；第42條規定三級性能、任意方向地震力、韌性與六種抵抗地震力結構系統。",summary_en:"Article 41-1 authorizes the seismic code; Article 42 defines performance levels and six seismic-force-resisting systems."},
CodeEntry{id:"REG-2",title_zh:"建築技術規則靜力分析門檻",title_en:"Technical Regulations static analysis threshold",ref_:"建築技術規則建築構造編｜內政部｜112/5/10修正｜第43、43-1條",keywords:"建築技術規則 第43-1條 靜力 50公尺 15層 static threshold",summary_zh:"震區劃分由地震主管機關公告；靜力法適用高度未達50m或未達15層規則性建築，最小總橫力考慮危害度、用途、反應譜與韌性折減。",summary_en:"Static method for regular buildings under 50m or 15 stories, with hazard, importance, spectrum and ductility factors."},
CodeEntry{id:"REG-3",title_zh:"建築技術規則動力分析與鋼構韌性",title_en:"Technical Regulations dynamic analysis and steel ductility",ref_:"建築技術規則建築構造編｜內政部｜112/5/10修正｜第43-2、235-1、240條",keywords:"建築技術規則 第43-2條 動力分析 鋼結構韌性 dynamic steel",summary_zh:"高度50m以上或15層以上採動力分析（多振態反應譜疊加、意外扭矩）；鋼結構韌性另依第235-1、240條。",summary_en:"Dynamic modal analysis for tall buildings; steel ductility per Articles 235-1 and 240."},
CodeEntry{id:"CON-1",title_zh:"混凝土耐震結構物（第十八章）",title_en:"Concrete seismic structures (Chapter 18)",ref_:"建築物混凝土結構設計規範｜內政部｜112/8/10修正、113/1/1生效｜第十八章",keywords:"混凝土規範 第十八章 特殊抗彎矩構架 SMRF concrete chapter 18",summary_zh:"特殊抗彎矩構架、特殊結構牆等耐震系統之設計與細部，基礎於18.10。",summary_en:"Special moment frames and structural walls; foundations in 18.10."},
CodeEntry{id:"CON-2",title_zh:"混凝土強柱弱梁與圍束",title_en:"Concrete strong-column weak-beam and confinement",ref_:"建築物混凝土結構設計規範｜內政部｜112/8/10修正｜第十八章、容量設計",keywords:"混凝土 強柱弱梁 圍束 Mpr 容量設計 confinement capacity design",summary_zh:"容量設計塑性彎矩Mpr以1.25fy計，柱圍束、接頭剪力與塑鉸區細部確保韌性機制。",summary_en:"Capacity design with Mpr at 1.25fy, confinement and joint shear detailing."},
CodeEntry{id:"CON-3",title_zh:"耐震錨栓",title_en:"Seismic anchoring to concrete",ref_:"建築物混凝土結構設計規範｜內政部｜112/8/10修正｜17.10",keywords:"錨栓 17.10 設備固定 anchoring anchor bolt",summary_zh:"混凝土錨栓耐震設計，設備與非結構構材固定應檢核拉剪與破壞模式。",summary_en:"Seismic design of anchors to concrete for equipment and components."},
CodeEntry{id:"STL-1",title_zh:"鋼結構設計技術規範版次警示",title_en:"Steel design specification edition warning",ref_:"鋼構造建築物鋼結構設計技術規範｜內政部｜版次待主管機關確認（88年訂定、96年修訂沿用；公報亦見2010年標示）",keywords:"鋼結構規範 版次待確認 容許應力 極限設計 steel specification edition",summary_zh:"容許應力與極限設計兩冊沿用中，公開版次標示不一致；修正草案（AISC 360/341-16、BRB、鋼板剪力牆）查無頒布紀錄，使用前核對主管機關公告。",summary_en:"Edition records are inconsistent and the AISC-based draft is not promulgated; verify the official edition before use."},
CodeEntry{id:"STL-2",title_zh:"鋼構架韌性細部",title_en:"Steel frame ductile detailing",ref_:"鋼構造建築物鋼結構設計技術規範｜內政部｜版次待確認｜韌性設計相關章節",keywords:"鋼結構 韌性細部 梁柱接頭 強柱弱梁 steel detailing",summary_zh:"抗彎矩構架梁柱接頭、 panel zone、強柱弱梁與局部挫屈限制確保塑性轉角容量。",summary_en:"Moment connections, panel zones, strong-column weak-beam and local buckling limits."},
CodeEntry{id:"STL-3",title_zh:"鋼斜撐與挫屈束制支撐",title_en:"Steel braces and BRB",ref_:"鋼構造建築物鋼結構設計技術規範（草案未頒布）｜內政部｜版次待確認",keywords:"鋼斜撐 BRB 挫屈束制 鋼板剪力牆 brace BRB shear plate",summary_zh:"BRB與鋼板剪力牆見於修正草案，查無頒布；現行設計應依已頒布規範與耐震規範R值並經技師確認。",summary_en:"BRB and steel plate shear walls are in an unpromulgated draft; confirm applicable provisions with the engineer."},
CodeEntry{id:"SRC-1",title_zh:"SRC構造設計規範總覽",title_en:"SRC design specification overview",ref_:"鋼骨鋼筋混凝土構造設計規範與解說｜內政部｜100年版（修正草案研擬中）",keywords:"SRC 鋼骨鋼筋混凝土 100年版 composite",summary_zh:"SRC梁柱、接頭與耐震設計，基礎參照ACI 318-05與AISC 341-05；查無新版頒布。",summary_en:"Composite SRC members and joints based on ACI 318-05/AISC 341-05; no newer edition promulgated."},
CodeEntry{id:"SRC-2",title_zh:"SRC柱與CFT柱",title_en:"SRC and CFT columns",ref_:"鋼骨鋼筋混凝土構造設計規範與解說｜內政部｜100年版",keywords:"SRC柱 CFT 鋼管混凝土 column filled tube",summary_zh:"包覆型SRC柱與鋼管混凝土（CFT）柱之軸壓、彎矩與圍束設計。",summary_en:"Encased SRC and concrete-filled tube column design."},
CodeEntry{id:"SRC-3",title_zh:"SRC韌性容量R",title_en:"SRC ductility capacity R",ref_:"鋼骨鋼筋混凝土構造設計規範與解說｜內政部｜100年版；建築物耐震設計規範表1-3",keywords:"SRC R值 韌性容量 比照鋼造 ductility",summary_zh:"SRC結構系統韌性容量原則比照鋼造系統查耐震規範表1-3。",summary_en:"SRC system ductility generally follows steel systems in Table 1-3."},
CodeEntry{id:"ISO-1",title_zh:"非結構構材耐震（第四章）",title_en:"Nonstructural components (Chapter 4)",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第4章",keywords:"非結構 第四章 設備 管線 nonstructural chapter 4",summary_zh:"非結構牆、機電設備、管線與天花之地震力、位移相容與固定要求；無獨立規範。",summary_en:"Seismic forces, drift compatibility and anchorage for nonstructural components; no separate code."},
CodeEntry{id:"ISO-2",title_zh:"雜項工作物耐震（第五章）",title_en:"Miscellaneous structures (Chapter 5)",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第5章",keywords:"雜項工作物 第五章 水塔 招牌 miscellaneous chapter 5",summary_zh:"水塔、煙囪、招牌、圍牆等雜項工作物之地震力與設計；無獨立規範。",summary_en:"Tanks, chimneys, signs and walls; no separate code."},
CodeEntry{id:"ISO-3",title_zh:"隔震建築（第九章）",title_en:"Seismic isolation (Chapter 9)",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第9章、附錄B",keywords:"隔震 第九章 支承 設計位移 isolation chapter 9",summary_zh:"隔震層設計/最大位移、等效阻尼、支承試驗與上部結構設計地震力折減；無獨立規範。",summary_en:"Isolation displacement, effective damping, bearing tests and superstructure force reduction."},
CodeEntry{id:"ISO-4",title_zh:"消能建築（第十章）",title_en:"Energy dissipation (Chapter 10)",ref_:"建築物耐震設計規範及解說｜內政部國土管理署｜113/3/1部分修正｜第10章、附錄C",keywords:"消能 第十章 阻尼器 等效阻尼 damper chapter 10",summary_zh:"黏滯、摩擦、金屬降伏等消能元件等效阻尼、設計與試驗要求；無獨立規範。",summary_en:"Viscous, friction and yielding dampers: equivalent damping, design and testing."},
CodeEntry{id:"BRH-1",title_zh:"公路橋梁耐震設計規範總覽",title_en:"Highway bridge seismic code overview",ref_:"公路橋梁耐震設計規範｜交通部｜108/1/14頒布｜共8章",keywords:"公路橋梁 橋梁耐震 交通部 highway bridge seismic",summary_zh:"靜力/動力分析、RC與鋼橋柱韌性、隔震消能、液化與防落長度；無單一跨運具橋梁規範。",summary_en:"Static/dynamic analysis, pier ductility, isolation/damping, liquefaction and unseating prevention."},
CodeEntry{id:"BRH-2",title_zh:"公路橋墩韌性容量R",title_en:"Highway bridge pier ductility R",ref_:"公路橋梁耐震設計規範｜交通部｜108/1/14頒布",keywords:"公路橋梁 橋墩 R值 壁式墩 單柱 多柱 pier ductility",summary_zh:"108年版R值：壁式墩2.5、單柱4.0、多柱實心5.0（依規範條件適用）。",summary_en:"2019 R values: wall pier 2.5, single column 4.0, multi-column solid 5.0."},
CodeEntry{id:"BRH-3",title_zh:"公路橋梁隔震消能與防落",title_en:"Highway bridge isolation, damping and unseating",ref_:"公路橋梁耐震設計規範｜交通部｜108/1/14頒布｜第7、8章",keywords:"公路橋梁 隔震 消能 液化 防落長度 LN unseating liquefaction",summary_zh:"第7章隔震消能設計，第8章液化評估與支承防落長度LN檢核。",summary_en:"Chapter 7 isolation/damping; Chapter 8 liquefaction and seat length LN."},
CodeEntry{id:"BRR-1",title_zh:"鐵路橋梁耐震設計規範總覽",title_en:"Railway bridge seismic code overview",ref_:"鐵路橋梁耐震設計規範｜交通部｜110年9月三版、110/11/30頒布",keywords:"鐵路橋梁 橋梁耐震 等級地震 railway bridge seismic",summary_zh:"等級I/II/III地震水準、結構與軌道變位檢核、防落設施與消能互制。",summary_en:"Level I/II/III earthquakes, structural and track displacement checks, unseating prevention."},
CodeEntry{id:"BRR-2",title_zh:"鐵路橋梁用途係數",title_en:"Railway bridge importance factor",ref_:"鐵路橋梁耐震設計規範｜交通部｜110年三版",keywords:"鐵路橋梁 用途係數 高鐵 1.2 importance railway",summary_zh:"高鐵與重要鐵路用途係數1.2，依路線重要性分級適用。",summary_en:"Importance factor 1.2 for high-speed and important railways."},
CodeEntry{id:"BRR-3",title_zh:"鐵路軌道變位與防落",title_en:"Railway track displacement and unseating",ref_:"鐵路橋梁耐震設計規範｜交通部｜110年三版｜第7章、8.9節",keywords:"鐵路橋梁 軌道變位 防落 消能互制 track displacement",summary_zh:"第7章軌道變位檢核為鐵路特有要求；防落設施與8.9消能互制設計。",summary_en:"Track displacement checks unique to railways; unseating and damper interaction in 8.9."},
CodeEntry{id:"SCHP-1",title_zh:"校舍初評作業規範總覽",title_en:"School preliminary evaluation specification",ref_:"高中職及國中小校舍結構耐震能力初步評估作業規範｜教育部國教署｜106/5/10函頒",keywords:"校舍初評 作業規範 國教署 Is school preliminary specification",summary_zh:"現場量測、Is=E×Q計算、分級與審查上傳；Is<80優先詳評。",summary_en:"Field survey, Is=E×Q, grading, review and upload; Is<80 prioritized for detailed evaluation."},
CodeEntry{id:"SCHP-2",title_zh:"校舍初評現場量測",title_en:"School preliminary field survey",ref_:"校舍初步評估作業規範｜教育部國教署｜106/5/10函頒",keywords:"校舍初評 現場量測 柱牆斷面 裂縫 field survey",summary_zh:"量測柱/RC牆/磚牆斷面積、樓地板面積與缺失（對稱、軟弱層、裂縫鏽蝕、短柱等）供E與q1–q6判定。",summary_en:"Measure column/wall sections, floor area and deficiencies for E and q1-q6."},
CodeEntry{id:"SCHP-3",title_zh:"校舍初評審查與分流",title_en:"School preliminary review and triage",ref_:"校舍初步評估作業規範｜教育部國教署｜106/5/10函頒",keywords:"校舍初評 審查 分流 詳評優先 review triage",summary_zh:"初評結果經審查登錄系統，依Is分級排定詳評優先順序。",summary_en:"Reviewed results are registered and prioritized for detailed evaluation by Is."},
CodeEntry{id:"SCHD-1",title_zh:"校舍詳評作業規範總覽",title_en:"School detailed evaluation specification",ref_:"高中職及國中小校舍結構耐震能力詳細評估作業規範｜教育部國教署｜98年頒布、修正至108/7/17",keywords:"校舍詳評 作業規範 CDR 側推 school detailed specification",summary_zh:"材料試驗、側推/容量譜分析、CDR判定與補強或拆除建議。",summary_en:"Material tests, pushover/capacity spectrum, CDR judgment and retrofit/rebuild advice."},
CodeEntry{id:"SCHD-2",title_zh:"校舍詳評補強經費原則",title_en:"School retrofit budget principle",ref_:"校舍詳細評估作業規範｜教育部國教署｜修正至108/7/17",keywords:"校舍詳評 補強經費 4000 傳統工法優先 budget",summary_zh:"補強經費原則≤4,000元/m²（108年），傳統工法優先；現行單價以核定值為準。",summary_en:"Retrofit budget principle ≤NT$4,000/m² (2019), conventional methods preferred."},
CodeEntry{id:"SCHD-3",title_zh:"校舍補強後目標CDR",title_en:"School post-retrofit target CDR",ref_:"校舍詳細評估作業規範｜教育部國教署｜修正至108/7/17",keywords:"校舍補強 目標CDR CDR大於1 target",summary_zh:"補強設計應使補強後CDR≥1，並複核施工可行性與校園使用影響。",summary_en:"Retrofit design shall achieve post-retrofit CDR≥1."},
CodeEntry{id:"PUB-1",title_zh:"公有建築耐震評估補強方案",title_en:"Public building evaluation and retrofit program",ref_:"建築物實施耐震能力評估及補強方案｜行政院核定、內政部推動｜106/12/28修正同意",keywords:"公有建築 評估補強方案 88年底前 public building program",summary_zh:"88年底前公有建築耐震評估與補強推動方案，分期辦理初評、詳評與補強。",summary_en:"Program for pre-2000 public buildings: screening, detailed evaluation and retrofit."},
CodeEntry{id:"PUB-2",title_zh:"公有建築用途係數",title_en:"Public building importance factors",ref_:"公有建築耐震評估補強方案｜內政部｜106/12/28修正",keywords:"公有建築 用途係數 重要公有 1.5 公眾使用 1.25 importance",summary_zh:"重要公有建築I=1.5、公眾使用建築I=1.25（依方案分類）。",summary_en:"I=1.5 for important public buildings, 1.25 for public-use buildings."},
CodeEntry{id:"PUB-3",title_zh:"公有建築補強優先順序",title_en:"Public building retrofit prioritization",ref_:"公有建築耐震評估補強方案｜內政部｜106/12/28修正",keywords:"公有建築 優先順序 補強 拆除 prioritization",summary_zh:"依評估結果、用途重要性與風險排定補強或拆除重建優先順序。",summary_en:"Prioritize retrofit or rebuild by evaluation results, importance and risk."},
CodeEntry{id:"URB-1",title_zh:"危老條例與結構安全性能評估",title_en:"Urban dangerous/old buildings act and assessment",ref_:"都市危險及老舊建築物加速重建條例｜內政部｜112/12/6修正；結構安全性能評估辦法107/10/11修正",keywords:"危老條例 結構安全性能評估 重建 dangerous old building",summary_zh:"危險及老舊建築經結構安全性能評估判定後申請加速重建。",summary_en:"Accelerated reconstruction after structural safety performance assessment."},
CodeEntry{id:"URB-2",title_zh:"危老初評危險度R分級",title_en:"Dangerous/old building risk grade R",ref_:"結構安全性能評估辦法｜內政部｜107/10/11修正",keywords:"危老 危險度 R 甲級 乙級 30 45 risk grade",summary_zh:"初評危險度R：甲級R≦30、乙級30<R≦45、R>45未達最低等級。",summary_en:"Preliminary risk R: grade A ≤30, B 30-45, >45 below minimum grade."},
CodeEntry{id:"URB-3",title_zh:"危老重建申請期限",title_en:"Dangerous/old reconstruction application deadline",ref_:"都市危險及老舊建築物加速重建條例｜內政部｜112/12/6修正",keywords:"危老 申請期限 116年5月31日 deadline",summary_zh:"重建計畫申請期限至116/5/31，逾期依屆時法規辦理。",summary_en:"Reconstruction plan applications until 2027-05-31."},
CodeEntry{id:"REN-1",title_zh:"都市更新耐震劃定",title_en:"Urban renewal seismic designation",ref_:"都市更新條例｜內政部｜113/11/13修正｜第6、7條",keywords:"都市更新 劃定 耐震不足 urban renewal designation",summary_zh:"建築物耐震能力不足等情形得劃定更新地區或迅行劃定。",summary_en:"Areas with seismically deficient buildings may be designated for renewal."},
CodeEntry{id:"REN-2",title_zh:"都更強制拆除準用",title_en:"Urban renewal compulsory demolition",ref_:"都市更新條例｜內政部｜113/11/13修正｜第57條",keywords:"都市更新 強制拆除 建築法81條 demolition",summary_zh:"第57條強制拆除準用建築法第81條程序。",summary_en:"Compulsory demolition follows Building Act Article 81 procedures."},
CodeEntry{id:"REN-3",title_zh:"都更耐震容積獎勵",title_en:"Urban renewal seismic floor-area bonus",ref_:"都市更新條例｜內政部｜113/11/13修正｜第65條",keywords:"都市更新 容積獎勵 耐震不足 1.3倍 floor area bonus",summary_zh:"耐震能力不足建築更新後容積獎勵得達原容積1.3倍（依條文條件）。",summary_en:"Floor-area bonus up to 1.3× original for seismically deficient buildings."},
CodeEntry{id:"SAF-1",title_zh:"公安檢查耐震申報對象",title_en:"Public safety seismic declaration scope",ref_:"建築物公共安全檢查簽證及申報辦法｜內政部｜111/12/28修正",keywords:"公安檢查 耐震申報 88年底前 1000平方公尺 public safety declaration",summary_zh:"88年底前建照、特定用途組別、樓地板面積≥1,000m²者應申報耐震能力評估。",summary_en:"Pre-2000 permits, specified uses and floor area ≥1,000m² must declare seismic evaluation."},
CodeEntry{id:"SAF-2",title_zh:"耐震申報週期",title_en:"Seismic declaration cycle",ref_:"建築物公共安全檢查簽證及申報辦法｜內政部｜111/12/28修正",keywords:"公安 耐震申報 每2年 週期 declaration cycle",summary_zh:"符合對象每2年申報一次耐震能力評估結果。",summary_en:"Declaration every two years for in-scope buildings."},
CodeEntry{id:"SAF-3",title_zh:"公安簽證申報程序",title_en:"Public safety certification procedure",ref_:"建築物公共安全檢查簽證及申報辦法｜內政部｜111/12/28修正",keywords:"公安檢查 簽證 申報 程序 certification procedure",summary_zh:"由專業檢查人/技師簽證後向主管機關申報，評估方法依辦法規定。",summary_en:"Certified by qualified inspectors/engineers and filed with the authority."},
CodeEntry{id:"WAT-1",title_zh:"水利建造物安全評估（蓄水引水）",title_en:"Water structure safety assessment (storage/diversion)",ref_:"水利建造物檢查及安全評估技術規範—蓄水與引水篇｜經濟部水利署｜113/2/1修正附表（實質111/9/23修正）",keywords:"水利建造物 安全評估 蓄水 引水 水庫 water structure dam",summary_zh:"蓄水與引水建造物檢查及安全評估，含地震安全評估；查無獨立水庫壩體耐震設計規範，新建依個案危害度分析。",summary_en:"Safety assessment for storage/diversion structures; no separate dam seismic design code."},
CodeEntry{id:"WAT-2",title_zh:"水壩地震分級MCE/DBE/OBE",title_en:"Dam earthquake levels MCE/DBE/OBE",ref_:"水利建造物檢查及安全評估技術規範—蓄水與引水篇｜經濟部水利署｜111/9/23修正",keywords:"水壩 MCE DBE OBE 10000年 950年 475年 dam earthquake levels",summary_zh:"最大可能地震MCE約10,000年、設計基準DBE 950年、運轉基準OBE 475年回歸期分級檢核。",summary_en:"MCE ~10,000-yr, DBE 950-yr and OBE 475-yr return period checks."},
CodeEntry{id:"WAT-3",title_zh:"水利建造物定期檢查",title_en:"Water structure periodic inspection",ref_:"水利建造物檢查及安全評估技術規範｜經濟部水利署｜113/2/1修正附表",keywords:"水利建造物 定期檢查 安全評估 inspection",summary_zh:"依建造物類別定期檢查與安全評估，異常時辦理特別檢查。",summary_en:"Periodic inspection and safety assessment by structure type."},
CodeEntry{id:"HAR-1",title_zh:"港灣構造物設計基準版次警示",title_en:"Harbor structure design criteria edition warning",ref_:"港灣構造物設計基準（防波堤/碼頭）｜交通部運研所研訂｜現行有效版次待交通部/運研所確認",keywords:"港灣構造物 設計基準 防波堤 碼頭 版次待確認 harbor breakwater wharf",summary_zh:"85/86年頒、89年921修訂、99/102年材料修訂；94年草案與96年耐震增補研究未全數報部頒布，不宜將研究內容標示為現行規範。",summary_en:"Edition status needs MOTC/IOT confirmation; research drafts are not promulgated criteria."},
CodeEntry{id:"HAR-2",title_zh:"防波堤耐震設計",title_en:"Breakwater seismic design",ref_:"港灣構造物設計基準—防波堤｜交通部運研所｜版次待確認",keywords:"防波堤 耐震 港灣 breakwater seismic",summary_zh:"防波堤地震力、液化與滑動/傾倒穩定檢核，參數依頒布版基準與工址條件。",summary_en:"Breakwater seismic force, liquefaction and sliding/overturning stability."},
CodeEntry{id:"HAR-3",title_zh:"碼頭耐震設計",title_en:"Wharf seismic design",ref_:"港灣構造物設計基準—碼頭｜交通部運研所｜版次待確認",keywords:"碼頭 耐震 港灣 岸壁 wharf quay seismic",summary_zh:"碼頭岸壁、樁基與後線設施地震力及變形檢核。",summary_en:"Quay wall, pile and backland facility seismic checks."},
CodeEntry{id:"POW-1",title_zh:"輸配電設備裝置規則耐震",title_en:"Transmission/distribution installation rules seismic",ref_:"輸配電設備裝置規則｜經濟部能源署｜106/10/24修正｜第4條",keywords:"輸配電 裝置規則 支持物 基本耐震 power transmission",summary_zh:"第4條支持物基本耐震要求；查無公開電力設施耐震設計規範，變電所結構依建築耐震規範、設備依CNS/IEC。",summary_en:"Article 4 support seismic requirements; substation structures follow building code, equipment CNS/IEC."},
CodeEntry{id:"POW-2",title_zh:"變電所裝置耐震",title_en:"Substation installation seismic",ref_:"輸配電設備裝置規則｜經濟部能源署｜106/10/24修正｜第十八章",keywords:"變電所 第十八章 設備固定 substation",summary_zh:"第十八章變電所裝置規定，設備固定與間距應考量地震作用。",summary_en:"Chapter 18 substation installations, anchorage and clearances under earthquakes."},
CodeEntry{id:"POW-3",title_zh:"電力設備耐震標準定位",title_en:"Power equipment seismic standards positioning",ref_:"輸配電設備裝置規則｜經濟部能源署｜106/10/24修正；CNS/IEC",keywords:"電力設備 CNS IEC 耐震試驗 equipment qualification",summary_zh:"電力設備耐震性能依CNS/IEC試驗與製造廠資格驗證，非建築規範範疇。",summary_en:"Equipment seismic qualification per CNS/IEC testing and manufacturer certification."},
];
fn ref_en(r: &str) -> String {
    let pairs: &[(&str,&str)] = &[
        ("現行有效版次待交通部/運研所確認","current effective edition to be confirmed by MOTC/IOT"),
        ("行政院核定、內政部推動","approved by Executive Yuan, promoted by MOI"),
        ("建築物耐震設計規範","Building Seismic Design Code"),
        ("混凝土結構設計規範","Concrete Structure Design Code"),
        ("草案未頒布","draft not promulgated"),("修正草案研擬中","amendment draft in preparation"),
        ("三版","3rd edition"),("同意","approved"),("推動","promoted"),
        ("建築物耐震設計規範及解說","Building Seismic Design Code and Commentary"),
        ("建築技術規則建築構造編","Building Technical Regulations, Structural Part"),
        ("建築物混凝土結構設計規範","Concrete Structure Design Code for Buildings"),
        ("鋼構造建築物鋼結構設計技術規範","Steel Structure Design Specification for Buildings"),
        ("鋼骨鋼筋混凝土構造設計規範與解說","SRC Structure Design Code and Commentary"),
        ("公路橋梁耐震設計規範","Highway Bridge Seismic Design Code"),
        ("鐵路橋梁耐震設計規範","Railway Bridge Seismic Design Code"),
        ("高中職及國中小校舍結構耐震能力初步評估作業規範","School Building Preliminary Seismic Evaluation Specification"),
        ("高中職及國中小校舍結構耐震能力詳細評估作業規範","School Building Detailed Seismic Evaluation Specification"),
        ("校舍初步評估作業規範","School Preliminary Evaluation Specification"),
        ("校舍詳細評估作業規範","School Detailed Evaluation Specification"),
        ("建築物實施耐震能力評估及補強方案","Public Building Seismic Evaluation and Retrofit Program"),
        ("公有建築耐震評估補強方案","Public Building Evaluation and Retrofit Program"),
        ("都市危險及老舊建築物加速重建條例","Urban Dangerous and Old Buildings Reconstruction Act"),
        ("結構安全性能評估辦法","Structural Safety Performance Assessment Regulations"),
        ("都市更新條例","Urban Renewal Act"),
        ("建築物公共安全檢查簽證及申報辦法","Building Public Safety Inspection Certification and Declaration Regulations"),
        ("水利建造物檢查及安全評估技術規範—蓄水與引水篇","Water Structure Inspection and Safety Assessment Technical Code - Storage/Diversion"),
        ("水利建造物檢查及安全評估技術規範","Water Structure Inspection and Safety Assessment Technical Code"),
        ("港灣構造物設計基準（防波堤/碼頭）","Harbor Structure Design Criteria (Breakwater/Wharf)"),
        ("港灣構造物設計基準—防波堤","Harbor Structure Design Criteria - Breakwater"),
        ("港灣構造物設計基準—碼頭","Harbor Structure Design Criteria - Wharf"),
        ("輸配電設備裝置規則","Transmission and Distribution Equipment Installation Rules"),
        ("內政部國土管理署","National Land Management Agency, MOI"),
        ("內政部","Ministry of the Interior"),
        ("交通部運研所研訂","Institute of Transportation, MOTC (drafted)"),
        ("交通部運研所","Institute of Transportation, MOTC"),
        ("交通部","Ministry of Transportation and Communications"),
        ("教育部國教署","K-12 Education Administration, MOE"),
        ("經濟部水利署","Water Resources Agency, MOEA"),
        ("經濟部能源署","Energy Administration, MOEA"),
        ("行政院核定、內政部推動","Approved by Executive Yuan, promoted by MOI"),
        ("監察院114/12/18糾正","Control Yuan corrective measure 2025-12-18"),
        ("部分修正","partial amendment"),("修正至","amended through"),("修正附表","amended appendix table"),
        ("實質","substantive"),("修正","amended"),("頒布","promulgated"),("函頒","issued"),
        ("施行","effective"),("生效","effective"),("勘誤","errata"),
        ("版次待主管機關確認","edition to be confirmed by competent authority"),
        ("版次待確認","edition to be confirmed"),
        ("現行有效版次待交通部/運研所確認","current effective edition to be confirmed by MOTC/IOT"),
        ("修正草案研擬中","amendment draft in preparation"),
        ("草案未頒布","draft not promulgated"),
        ("沿用","still in use"),("訂定","established"),("修訂","revised"),
        ("公報亦見2010年標示","gazette also shows 2010 edition"),
        ("第1–10章及附錄A–C","Chapters 1-10 and Appendices A-C"),
        ("第7章、附錄A–C","Chapter 7, Appendices A-C"),
        ("第9章、附錄B","Chapter 9, Appendix B"),("第10章、附錄C","Chapter 10, Appendix C"),
        ("第7、8章","Chapters 7-8"),("第7章、8.9節","Chapter 7, Sec. 8.9"),
        ("第十八章、容量設計","Chapter 18, capacity design"),
        ("第十八章","Chapter 18"),("第十六章","Chapter 16"),
        ("第8章","Chapter 8"),("第9章","Chapter 9"),("第10章","Chapter 10"),
        ("第7章","Chapter 7"),("第4章","Chapter 4"),("第5章","Chapter 5"),
        ("第1章","Chapter 1"),("第2章","Chapter 2"),("第3章","Chapter 3"),
        ("第41-1、42條","Articles 41-1, 42"),("第43、43-1條","Articles 43, 43-1"),
        ("第43-2、235-1、240條","Articles 43-2, 235-1, 240"),
        ("第6、7條","Articles 6, 7"),("第57條","Article 57"),("第65條","Article 65"),
        ("第4條","Article 4"),("共8章","8 chapters"),
        ("規範","Code"),("表","Table "),("節"," Sec. "),("式","Eq. "),("章","Chapter "),
        ("相關章節","related chapters"),("相關規範","related code"),
        ("評估/設計要點","evaluation/design notes"),("分析要點","analysis notes"),
        ("韌性設計","ductile design"),("補強要點","retrofit notes"),
        ("校舍初評","school preliminary evaluation"),("校舍詳評","school detailed evaluation"),
        ("詳評方法","detailed evaluation method"),("動力分析","dynamic analysis"),
        ("詳評契約範本","detailed evaluation contract template"),
        ("108年原則","2019 principle"),("國教署106年","MOE 2017"),
        ("年版"," edition"),("年",""),("月","-"),("日",""),
    ];
    let mut out = r.to_string();
    let mut sorted: Vec<_> = pairs.iter().collect(); sorted.sort_by_key(|(zh,_)| std::cmp::Reverse(zh.chars().count()));
    for (zh,en) in sorted { out = out.replace(zh, en); }
    out
}
#[derive(Deserialize)]
struct CodeSearchQ { #[serde(default)] q: String }
async fn api_code_search(axum::extract::Query(p): axum::extract::Query<CodeSearchQ>) -> impl IntoResponse {
    let q = p.q.trim().to_lowercase();
    let hits: Vec<_> = CODE_ENTRIES.iter().filter(|e| q.is_empty() ||
        e.title_zh.contains(&p.q) || e.title_en.to_lowercase().contains(&q) ||
        e.keywords.to_lowercase().contains(&q) || e.summary_zh.contains(&p.q) || e.ref_.contains(&p.q) || e.id == p.q)
        .map(|e| serde_json::json!({"id":e.id,"title_zh":e.title_zh,"title_en":e.title_en,"ref":e.ref_,"ref_en":ref_en(e.ref_),
            "summary_zh":e.summary_zh,"summary_en":e.summary_en})).collect();
    Json(serde_json::json!({"query":p.q,"count":hits.len(),"total":CODE_ENTRIES.len(),"results":hits,
        "note":"摘要非規範全文，著作權歸主管機關；設計依最新公告規範原文","note_en":"Summaries only, not full code text; copyright belongs to the competent authority; design per the latest official code"}))
}


// ---- Batch B flagship rollout: local AI gate + evidence ----
fn ai_gate_b() -> &'static std::sync::atomic::AtomicBool {
    static GATE: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();
    GATE.get_or_init(|| std::sync::atomic::AtomicBool::new(
        std::env::var("AI_ENABLED").map(|v| v.trim() != "0").unwrap_or(true)))
}
fn ai_enabled_b() -> bool { ai_gate_b().load(std::sync::atomic::Ordering::Relaxed) }
async fn ai_status_h() -> axum::Json<serde_json::Value> {
    axum::Json(ai_feature::status(ai_enabled_b(), "127.0.0.1:11434"))
}
async fn ai_start_h() -> axum::Json<serde_json::Value> {
    ai_gate_b().store(true, std::sync::atomic::Ordering::Relaxed);
    axum::Json(ai_feature::status(ai_enabled_b(), "127.0.0.1:11434"))
}
async fn ai_stop_h() -> axum::Json<serde_json::Value> {
    ai_gate_b().store(false, std::sync::atomic::Ordering::Relaxed);
    axum::Json(ai_feature::status(false, "127.0.0.1:11434"))
}
async fn ai_task_h(axum::Json(req): axum::Json<serde_json::Value>) -> axum::Json<serde_json::Value> {
    let enabled = ai_enabled_b();
    axum::Json(tokio::task::spawn_blocking(move || {
        ai_feature::run_task(enabled, &req, "Taiwan seismic design code and school building evaluation (preliminary, licensed engineer sign-off required)", "127.0.0.1:11434")
    }).await.unwrap_or_else(|_| serde_json::json!({"status":"cannot_judge","cannot_judge":true,"reason":"task_panicked"})))
}
async fn evidence_h() -> axum::Json<serde_json::Value> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0);
    axum::Json(serde_json::json!({
        "service": "taiwan-seismic-design",
        "evidence_status": "partial",
        "provenance_zh": "資料來源清單見 README.md 與 docs/API.md；本服務未儲存逐筆來源紀錄，未記錄者為 cannot_judge，不代表安全/正常/合格",
        "provenance_en": "Sources are listed in README.md and docs/API.md; per-record provenance is not stored by this service and unrecorded provenance is cannot_judge, never safe",
        "per_record_provenance": "cannot_judge",
        "ai_status_endpoint": "/api/ai/status",
        "generated_at_unix": now
    }))
}

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/api/ai/status", axum::routing::get(ai_status_h))
        .route("/api/ai/start", axum::routing::post(ai_start_h))
        .route("/api/ai/stop", axum::routing::post(ai_stop_h))
        .route("/api/ai/task", axum::routing::post(ai_task_h))
        .route("/api/evidence", axum::routing::get(evidence_h))
        .route("/api/health", get(|| async { Json(serde_json::json!({"ok": true})) }))
        .route("/api/zones", get(|| async { ([("content-type", "application/json")], ZONES) }))
        .route("/api/spectrum", post(api_spectrum))
        .route("/api/base-shear", post(api_calc))
        .route("/api/near-fault", post(api_near_fault))
        .route("/api/modal", post(api_modal))
        .route("/api/sdof", post(api_sdof))
        .route("/api/pushover", post(api_pushover))
        .route("/api/fragility/ida", post(fragility::api_fragility))
        .route("/api/opensees/info", get(opensees::api_info))
        .route("/api/opensees/export", post(opensees::api_export))
        .route("/api/opensees/import", post(opensees::api_import))
        .route("/api/tw-damage/model", get(tw_damage::api_model))
        .route("/api/tw-damage/assess", post(tw_damage::api_assess))
        .route("/api/active-control/info", get(active_control::api_info))
        .route("/api/active-control/simulate", post(active_control::api_simulate))
        .route("/api/peer-review/info", get(peer_review::api_info))
        .route("/api/peer-review/assess", post(peer_review::api_assess))
        .route("/api/frequency/info", get(frequency::api_info))
        .route("/api/frequency/assess", post(frequency::api_assess))
        .route("/api/school/prelim", post(api_school_prelim))
        .route("/api/school/detail", post(api_school_detail))
        .route("/api/code-search", get(api_code_search))
        ;
    let addr = service_core::bind_from_env(8898);
    let l = match service_core::runtime::make_listener(&addr).await {
        Ok(v) => v,
        Err(e) => { eprintln!("error: cannot bind {addr}: {e} (address already in use or invalid; set PORT or BIND_ADDR to a free address)"); std::process::exit(1); }
    };
    let activity = std::sync::Arc::new(service_core::Activity::new());
    let idle_secs = service_core::idle_secs_from_env();
    let app = service_core::runtime::with_activity_tracking(app, activity.clone());
    if let Err(e) = axum::serve(l, app)
        .with_graceful_shutdown(service_core::runtime::shutdown_signal(activity, idle_secs))
        .await { eprintln!("error: server failed: {e }"); std::process::exit(1); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Input { serde_json::from_value(serde_json::json!({"ssd":0.5,"s1d":0.3,"ssm":0.8,"s1m":0.4,"site":1,"period":0.5,"r":4.8,"importance":1.0,"alpha_y":1.5,"weight":1000.0})).unwrap() }
    #[test]
    fn case_taoyuan_first_site() {
        // 桃園區 第一類地盤 Fa=Fv=1: SDS=0.5 SD1=0.3 T0D=0.6, T=0.5 在平台 SaD=0.5
        let o = compute(&base()).unwrap();
        assert!((o.sds - 0.5).abs() < 1e-9 && (o.t0d - 0.6).abs() < 1e-9 && (o.sa_d - 0.5).abs() < 1e-9);
        // Ra=1+3.8/1.5=3.5333, T=0.5 在 0.6T0=0.36..T0=0.6 段
        let sq = (2.0f64 * o.ra - 1.0).sqrt();
        let expect_fu = sq + (o.ra - sq) * ((0.5 - 0.36) / 0.24);
        assert!((o.fu - expect_fu).abs() < 1e-9);
    }
    #[test]
    fn case_reference_example() {
        // 參考計算例: SSD=0.8 S1D=0.45 SSM=1.0 S1M=0.55, Fa=1.0 FvD=1.5 FvM=1.4(第三類地盤)
        // SDS=0.8 SD1=0.675 SMS=1.0 SM1=0.77; R=4 Ra=3; T=0.295 SaD=0.8 Fu=sqrt(5)=2.236
        // VD=0.157W, V*=0.117W, VM=0.162W (W=520 => VM=84.32)
        let inp: Input = serde_json::from_value(serde_json::json!({"ssd":0.8,"s1d":0.45,"ssm":1.0,"s1m":0.55,"site":3,"period":0.295,"r":4.0,"importance":1.0,"alpha_y":1.5,"weight":520.0})).unwrap();
        let o = compute(&inp).unwrap();
        assert!((o.sd1 - 0.675).abs() < 1e-9 && (o.sm1 - 0.77).abs() < 1e-9);
        assert!((o.fu - 2.236).abs() < 0.001 && (o.fu_m - 2.646).abs() < 0.001);
        assert!((o.vd / 520.0 - 0.157).abs() < 0.001, "vd={}", o.vd);
        assert!((o.v_star / 520.0 - 0.117).abs() < 0.001, "v*={}", o.v_star);
        assert!((o.v_m - 84.32).abs() < 0.5, "vm={}", o.v_m);
    }

    #[test]
    fn modal_two_story_hand() {
        // 2層等質量等勁度 k/m=100: W=1000, k=1000/9.81*100=10193.68
        let inp: ModalInput = serde_json::from_value(serde_json::json!({
            "ssd":0.5,"s1d":0.3,"ssm":0.8,"s1m":0.4,"site":1,"combination":"srss",
            "stories":[{"name":"1F","weight":1000,"height":3.0,"stiffness":10193.68},
                       {"name":"2F","weight":1000,"height":6.0,"stiffness":10193.68}]})).unwrap();
        let o = modal_compute(&inp).unwrap();
        let t1 = o["modes"][0]["period"].as_f64().unwrap();
        let t2 = o["modes"][1]["period"].as_f64().unwrap();
        assert!((t1-1.017).abs()<0.01, "t1={t1}");
        assert!((t2-0.388).abs()<0.01, "t2={t2}");
        assert!((o["modes"][0]["eff_mass_ratio"].as_f64().unwrap()-0.947).abs()<0.01);
        assert!(o["base_shear"].as_f64().unwrap() > 0.0);
    }
    #[test]
    fn sdof_free_decay_and_pulse() {
        // 內建正弦共振衰減波: 峰值位移應為正且有限
        let inp: SdofInput = serde_json::from_value(serde_json::json!({"period":1.0,"dt":0.005,"builtin":"sine","duration":10})).unwrap();
        let o = sdof_compute(&inp).unwrap();
        assert!(o["peak_disp_m"].as_f64().unwrap() > 0.05);
        // 零輸入 -> 零反應
        let inp2: SdofInput = serde_json::from_value(serde_json::json!({"period":1.0,"dt":0.01,"accel_g":[0.0,0.0,0.0]})).unwrap();
        assert!(sdof_compute(&inp2).unwrap()["peak_disp_m"].as_f64().unwrap() < 1e-12);
    }
    #[test]
    fn pushover_yield_order() {
        let inp: PushoverInput = serde_json::from_value(serde_json::json!({
            "ssd":0.5,"s1d":0.3,"ssm":0.8,"s1m":0.4,"site":1,
            "stories":[{"name":"1F","weight":1000,"height":3.0,"stiffness":10000,"yield_shear":800},
                       {"name":"2F","weight":1000,"height":6.0,"stiffness":10000,"yield_shear":500}]})).unwrap();
        let o = pushover_compute(&inp).unwrap();
        assert_eq!(o["yield_order"][0]["name"], "1F");
        assert!((o["yield_order"][0]["base_shear_at_yield"].as_f64().unwrap()-800.0).abs()<1.0);
    }
    #[test]
    fn zones_count_327() {
        let doc: serde_json::Value = serde_json::from_str(ZONES).unwrap();
        assert_eq!(doc["zones"].as_array().unwrap().len(), 327);
        assert_eq!(doc["near_fault"].as_array().unwrap().len(), 13);
    }

    #[test]
    fn school_prelim_and_detail() {
        let inp: SchoolPrelimInput = serde_json::from_value(serde_json::json!({"e":120.0,"q1":0.95,"q2":0.9,"q3":0.95,"q5":1.1})).unwrap();
        let o = school_prelim(&inp).unwrap();
        assert!((o["is"].as_f64().unwrap() - 120.0*0.95*0.9*0.95*1.1).abs() < 1e-9);
        assert_eq!(o["level"], "尚無疑慮");
        let d: SchoolDetailInput = serde_json::from_value(serde_json::json!({"capacity_pga_g":0.24,"demand_pga_g":0.32,"importance":1.5,"floor_areas_m2":[500,1000]})).unwrap();
        let o = school_detail(&d).unwrap();
        assert!((o["cdr"].as_f64().unwrap()-0.5).abs()<1e-9);
        assert_eq!(o["tests_total"]["cores"], 7); // 3 + (3+1)
        assert_eq!(CODE_ENTRIES.len(), 97);
        for kw in ["公路橋梁","鐵路橋梁","危老","都市更新","公安","水利","港灣","輸配電","SRC","鋼結構","混凝土","建築技術規則","公有建築","校舍初評","校舍詳評","隔震","消能"] {
            assert!(CODE_ENTRIES.iter().any(|e| e.keywords.contains(kw) || e.title_zh.contains(kw) || e.ref_.contains(kw)), "missing category {kw}");
        }
    }
}
