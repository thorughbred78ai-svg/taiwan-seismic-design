use axum::{extract::Request, http::StatusCode, middleware::{self, Next}, response::{Html, IntoResponse, Json}, routing::{get, post}, Router};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

const INDEX: &str = include_str!("index.html");
const ZONES: &str = include_str!("../data/zones.json");
static LAST: AtomicU64 = AtomicU64::new(0);
fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
async fn track(req: Request, next: Next) -> axum::response::Response { LAST.store(now(), Ordering::Relaxed); next.run(req).await }
fn spawn_idle() {
    LAST.store(now(), Ordering::Relaxed);
    let t: u64 = std::env::var("IDLE_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
    if t == 0 { return; }
    tokio::spawn(async move { loop { tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        if now().saturating_sub(LAST.load(Ordering::Relaxed)) >= t { std::process::exit(0); } } });
}
async fn listener(addr: &str) -> std::io::Result<tokio::net::TcpListener> {
    let fds: i32 = std::env::var("LISTEN_FDS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    if fds >= 1 { use std::os::unix::io::FromRawFd; let s = unsafe { std::net::TcpListener::from_raw_fd(3) }; s.set_nonblocking(true)?; return tokio::net::TcpListener::from_std(s); }
    tokio::net::TcpListener::bind(addr).await
}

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
    distribution: Vec<Dist>, spectrum: Vec<[f64; 3]>, warnings: Vec<String>, steps: Vec<String>,
}
#[derive(Serialize)]
struct Dist { name: String, weight: f64, height: f64, fx: f64, shear: f64 }

fn compute(inp: &Input) -> Result<Out, String> {
    let mut warnings = vec![];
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
    if let (Some(te), Some(_)) = (t_emp, inp.period) { if period > 1.4 * te { warnings.push(format!("T={period:.3}s 超過經驗公式 1.4 倍上限 {te:.3}s（2.6節），設計應取上限值")); } }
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
    let (v_design, governing) = [(vd, "VD 設計地震（475年，式2-3）"), (v_star, "V* 中小度地震避免降伏（2.10.1節）"), (v_m, "VM 最大考量地震避免崩塌（2.10.2節）")]
        .into_iter().max_by(|a, b| a.0.partial_cmp(&b.0).unwrap()).map(|(v, g)| (v, g.to_string())).unwrap();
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
    Ok(Out { fa_d, fv_d, fa_m, fv_m, sds, sd1, sms, sm1, bs, b1, t0d, t0m, period, period_empirical: t_emp,
        sa_d, sa_m, ra, fu: fu_v, fu_m, vd, v_star, v_m, v_design, governing, ft, distribution, spectrum, warnings, steps })
}

async fn api_calc(Json(inp): Json<Input>) -> impl IntoResponse {
    match compute(&inp) { Ok(o) => Json(serde_json::to_value(o).unwrap()).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e}))).into_response() }
}
async fn api_spectrum(Json(inp): Json<Input>) -> impl IntoResponse {
    match compute(&inp) { Ok(o) => Json(serde_json::json!({"sds":o.sds,"sd1":o.sd1,"sms":o.sms,"sm1":o.sm1,"t0d":o.t0d,"t0m":o.t0m,"period":o.period,"sa_d":o.sa_d,"sa_m":o.sa_m,"spectrum":o.spectrum})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e}))).into_response() }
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
        None => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":"未知斷層，請查 /api/zones near_fault 清單"}))).into_response(),
        Some(e) => {
            let rs: Vec<f64> = e["r_km"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let mut out = serde_json::json!({"fault": e["fault"], "r_km": inp.r_km, "group": if inp.group=="alt" {"alt"} else {"main"},
                "note":"表2-3-1~2-3-4 線性內插；alt 為尾段分組（對應鄉鎮市區下列）值，請依規範表確認所屬列別"});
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
        "note":"剪力建築模型多振態反應譜（設計譜 SaD）；各量為峰值包絡、不同時滿足平衡；層間位移角先算振態層間位移再疊加。未含規範動力分析基底剪力縮放/扭矩等規定，須依規範第三章檢核。"}))
}
async fn api_modal(Json(inp): Json<ModalInput>) -> impl IntoResponse {
    match modal_compute(&inp) { Ok(o) => Json(o).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":e}))).into_response() }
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
        "series":series,"note":"Newmark 平均加速度法（β=1/4,γ=1/2）；series=[t,u(m),v(m/s),絕對加速度(g)]；dt 建議 ≤ T/20"}))
}
async fn api_sdof(Json(inp): Json<SdofInput>) -> impl IntoResponse {
    match sdof_compute(&inp) { Ok(o) => Json(o).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":e}))).into_response() }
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
        "note":"簡化 pushover：雙線性層彈簧、一階振態載重型式、等位移需求估計；非 ATC-40/FEMA440 性能點程序，僅供初步評估"}))
}
async fn api_pushover(Json(inp): Json<PushoverInput>) -> impl IntoResponse {
    match pushover_compute(&inp) { Ok(o) => Json(o).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":e}))).into_response() }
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
    let (level, advice) = if is < 80.0 { ("確有疑慮", "耐震能力不足、嚴重損壞疑慮，優先辦理詳細評估") }
        else if is < 100.0 { ("有疑慮", "耐震能力不足疑慮，排入詳細評估") }
        else { ("尚無疑慮", "尚無耐震安全疑慮，定期檢視維護") };
    Ok(serde_json::json!({"e":e,"q":q,"is":is,"level":level,"advice":advice,
        "q_factors":{"q1_symmetry":inp.q1,"q2_soft_story":inp.q2,"q3_crack_corrosion":inp.q3,"q4_deformation":inp.q4,"q5_plan":inp.q5,"q6_short_column":inp.q6},
        "thresholds":"Is<80 確有疑慮優先詳評；80–100 有疑慮；≥100 尚無疑慮（475年回歸期）",
        "note":"初評僅供篩選排序，結論須經專業技師評估簽證；q 值依國教署106年初評作業規範/NCREE初評表查值"}))
}
async fn api_school_prelim(Json(inp): Json<SchoolPrelimInput>) -> impl IntoResponse {
    match school_prelim(&inp) { Ok(o)=>Json(o).into_response(), Err(e)=>(StatusCode::BAD_REQUEST,Json(serde_json::json!({"error":e}))).into_response() }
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
    let (level, advice) = if cdr >= 1.0 { ("合格", "耐震容量達需求，無須補強") }
        else if cdr >= 0.5 { ("不合格", "須補強（目標 CDR≥1）或拆建評估") }
        else { ("高震損風險", "優先處理：補強或拆建，必要時限制使用") };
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
        {"method":"擴柱","en":"Column jacketing","適用":"柱強度/韌性不足","優點":"施工單純、影響空間小","限制":"增重、基礎負擔增加"},
        {"method":"翼牆","en":"Wing walls","適用":"柱兩側增設、提升強度勁度","優點":"效果佳、常見於校舍","限制":"開窗面受限、短柱效應注意"},
        {"method":"剪力牆","en":"Shear walls","適用":"整體強度勁度大幅不足","優點":"提升最大","限制":"基礎補強、平面配置影響"},
        {"method":"鋼斜撐","en":"Steel braces","適用":"勁度不足、採光需求","優點":"乾式施工、工期短","限制":"接頭設計、挫屈"},
        {"method":"碳纖維包覆","en":"CFRP wrapping","適用":"柱韌性/剪力補強","優點":"不增斷面、施工快","限制":"防火、防撞、強度提升有限"},
        {"method":"隔震/消能","en":"Isolation/damping","適用":"重要建築","優點":"降低地震力","限制":"六層以下一般校舍不宜、造價高"}]);
    Ok(serde_json::json!({"cdr":cdr,"level":level,"advice":advice,
        "target":"補強後 CDR≥1","tests_per_floor":tests,
        "tests_total":{"cores":tc,"chloride":tcl,"carbonation":tc,"cover_points":tcover},
        "methods":methods,
        "cost_estimate":{"area_m2":area,"unit_cost_ntd_m2":unit,"total_ntd":area*unit,
            "basis":"補強單價原則≤4,000元/m²（108年）；現行單價請以使用者輸入為準，修復費另計"},
        "note":"詳評以容量譜法（TEASPA）求容量PGA；結論與補強設計須經專業技師簽證。CDR<0.5為計畫分流優先，非拆除硬門檻"}))
}
async fn api_school_detail(Json(inp): Json<SchoolDetailInput>) -> impl IntoResponse {
    match school_detail(&inp) { Ok(o)=>Json(o).into_response(), Err(e)=>(StatusCode::BAD_REQUEST,Json(serde_json::json!({"error":e}))).into_response() }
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
CodeEntry{id:"6",title_zh:"既有建築耐震評估",title_en:"Existing building evaluation",ref_:"第6章",keywords:"既有建築 評估 補強 existing evaluation retrofit",summary_zh:"既有建築耐震能力評估與補強原則。",summary_en:"Evaluation and retrofit principles for existing buildings."},
CodeEntry{id:"7",title_zh:"隔震建築設計",title_en:"Seismically isolated buildings",ref_:"第7章",keywords:"隔震 支承 位移 isolation bearing",summary_zh:"隔震層設計位移、等效阻尼與檢核。",summary_en:"Isolation design displacement and effective damping."},
CodeEntry{id:"8",title_zh:"消能建築設計",title_en:"Energy-dissipation buildings",ref_:"第8章",keywords:"消能 阻尼器 damper energy dissipation",summary_zh:"消能元件等效阻尼與設計要求。",summary_en:"Dampers and equivalent damping requirements."},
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
];
#[derive(Deserialize)]
struct CodeSearchQ { #[serde(default)] q: String }
async fn api_code_search(axum::extract::Query(p): axum::extract::Query<CodeSearchQ>) -> impl IntoResponse {
    let q = p.q.trim().to_lowercase();
    let hits: Vec<_> = CODE_ENTRIES.iter().filter(|e| q.is_empty() ||
        e.title_zh.contains(&p.q) || e.title_en.to_lowercase().contains(&q) ||
        e.keywords.to_lowercase().contains(&q) || e.summary_zh.contains(&p.q) || e.id == p.q)
        .map(|e| serde_json::json!({"id":e.id,"title_zh":e.title_zh,"title_en":e.title_en,"ref":e.ref_,
            "summary_zh":e.summary_zh,"summary_en":e.summary_en})).collect();
    Json(serde_json::json!({"query":p.q,"count":hits.len(),"total":CODE_ENTRIES.len(),"results":hits,
        "note":"摘要非規範全文，著作權歸主管機關；設計依最新公告規範原文"}))
}

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/api/health", get(|| async { Json(serde_json::json!({"ok": true})) }))
        .route("/api/zones", get(|| async { ([("content-type", "application/json")], ZONES) }))
        .route("/api/spectrum", post(api_spectrum))
        .route("/api/base-shear", post(api_calc))
        .route("/api/near-fault", post(api_near_fault))
        .route("/api/modal", post(api_modal))
        .route("/api/sdof", post(api_sdof))
        .route("/api/pushover", post(api_pushover))
        .route("/api/school/prelim", post(api_school_prelim))
        .route("/api/school/detail", post(api_school_detail))
        .route("/api/code-search", get(api_code_search))
        .layer(middleware::from_fn(track));
    spawn_idle();
    let l = listener("127.0.0.1:8898").await.expect("bind 8898");
    axum::serve(l, app).await.expect("serve");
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
        assert_eq!(CODE_ENTRIES.len(), 45);
    }
}
