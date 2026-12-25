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

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/api/health", get(|| async { Json(serde_json::json!({"ok": true})) }))
        .route("/api/zones", get(|| async { ([("content-type", "application/json")], ZONES) }))
        .route("/api/spectrum", post(api_spectrum))
        .route("/api/base-shear", post(api_calc))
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
}
