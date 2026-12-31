// Taiwan active structural control MIT model (original code, synthetic data).
//
// Scope: simulation only. This module never drives real actuators, sensors,
// or building hardware; there is no hardware output endpoint. Control theory
// used here (state-space shear building, LQR, collocated velocity feedback,
// Kanai-Tajimi filtered synthetic ground motion) is standard textbook method
// implemented from scratch; no third-party code, model weights, ground-motion
// records, or NCREE/NTU material are copied or bundled. Taiwan archetypes and
// site presets are synthetic illustrative parameters, NOT Taiwan seismic-code
// values: code compliance is cannot_judge and final design requires a
// licensed structural engineer plus hardware-in-the-loop testing.
use axum::{http::StatusCode, response::{IntoResponse, Json}};
use serde::Deserialize;

pub const MODEL_ID: &str = "tw-active-control-mit";
pub const MODEL_VERSION: &str = "0.1.0";

fn err422(msg: String) -> axum::response::Response {
    (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({
        "status": "cannot_judge", "error": msg,
        "note_zh": "輸入不足或不合法，無法判讀；cannot_judge 不代表安全或合格。",
        "note_en": "Insufficient or invalid input; cannot_judge never means safe or compliant."
    }))).into_response()
}

#[derive(Deserialize, Clone)]
pub struct StoryIn {
    pub mass_t: f64,
    pub stiffness_kn_m: f64,
    #[serde(default = "d_height")] pub height_m: f64,
}
fn d_height() -> f64 { 3.2 }

#[derive(Deserialize)]
pub struct SimInput {
    #[serde(default)] pub preset: Option<String>,
    #[serde(default)] pub stories: Vec<StoryIn>,
    #[serde(default = "d_damping")] pub damping_pct: f64,
    /// amd | active_brace | active_tendon
    #[serde(default = "d_actuator")] pub actuator: String,
    #[serde(default)] pub actuator_floor: Option<usize>,
    #[serde(default = "d_fmax")] pub max_force_kn: f64,
    #[serde(default)] pub amd_mass_t: Option<f64>,
    #[serde(default)] pub amd_stroke_m: Option<f64>,
    /// lqr | velocity_feedback | none
    #[serde(default = "d_law")] pub control_law: String,
    #[serde(default = "d_q")] pub q_weight: f64,
    #[serde(default = "d_r")] pub r_weight: f64,
    #[serde(default)] pub delay_ms: f64,
    #[serde(default)] pub power_loss_at_s: Option<f64>,
    /// taipei_basin | western_plain | eastern_hard | hard | medium | soft
    #[serde(default = "d_site")] pub site: String,
    #[serde(default = "d_pga")] pub pga_g: f64,
    #[serde(default = "d_dur")] pub duration_s: f64,
    #[serde(default = "d_seed")] pub seed: u64,
    /// Optional caller-supplied ground acceleration (m/s^2) with dt_s.
    #[serde(default)] pub ground_accel_ms2: Vec<f64>,
    #[serde(default)] pub ground_dt_s: Option<f64>,
}
fn d_damping() -> f64 { 5.0 }
fn d_actuator() -> String { "amd".into() }
fn d_fmax() -> f64 { 500.0 }
fn d_law() -> String { "lqr".into() }
fn d_q() -> f64 { 1.0 }
fn d_r() -> f64 { 1.0 }
fn d_site() -> String { "western_plain".into() }
fn d_pga() -> f64 { 0.33 }
fn d_dur() -> f64 { 30.0 }
fn d_seed() -> u64 { 20261231 }

fn preset_stories(name: &str) -> Option<Vec<StoryIn>> {
    // Synthetic Taiwan archetypes (illustrative only, not surveyed buildings).
    let (n, mass, kbase, h) = match name {
        "rc_school_4f" => (4usize, 450.0, 180_000.0, 3.6),
        "rc_residential_7f" => (7, 600.0, 250_000.0, 3.2),
        "hospital_10f" => (10, 800.0, 350_000.0, 3.8),
        "steel_office_15f" => (15, 700.0, 180_000.0, 3.9),
        _ => return None,
    };
    Some((0..n).map(|i| StoryIn {
        mass_t: mass,
        stiffness_kn_m: kbase * (1.0 - 0.30 * i as f64 / n as f64),
        height_m: h,
    }).collect())
}

fn site_params(site: &str) -> Option<(f64, f64, &'static str)> {
    // Kanai-Tajimi (omega_g rad/s, zeta_g); synthetic site character only.
    match site {
        "taipei_basin" | "soft" => Some((6.0, 0.45, "soft basin soil (synthetic)")),
        "western_plain" | "medium" => Some((10.0, 0.55, "medium alluvial plain (synthetic)")),
        "eastern_hard" | "hard" => Some((15.0, 0.60, "hard rock (synthetic)")),
        _ => None,
    }
}

// ---- small dense matrix helpers (state dim <= 42) ----
type Mat = Vec<Vec<f64>>;
fn zeros(r: usize, c: usize) -> Mat { vec![vec![0.0; c]; r] }
fn eye(n: usize) -> Mat { let mut m = zeros(n, n); for i in 0..n { m[i][i] = 1.0; } m }
fn mul(a: &Mat, b: &Mat) -> Mat {
    let (r, k, c) = (a.len(), b.len(), b[0].len());
    let mut o = zeros(r, c);
    for i in 0..r { for kk in 0..k { let aik = a[i][kk]; if aik != 0.0 {
        for j in 0..c { o[i][j] += aik * b[kk][j]; } } } }
    o
}
fn transpose(a: &Mat) -> Mat {
    let mut o = zeros(a[0].len(), a.len());
    for i in 0..a.len() { for j in 0..a[0].len() { o[j][i] = a[i][j]; } }
    o
}
fn add(a: &Mat, b: &Mat, s: f64) -> Mat {
    a.iter().zip(b).map(|(ra, rb)| ra.iter().zip(rb).map(|(x, y)| x + s * y).collect()).collect()
}
fn mul_vec(a: &Mat, x: &[f64]) -> Vec<f64> {
    a.iter().map(|row| row.iter().zip(x).map(|(a, b)| a * b).sum()).collect()
}

struct Plant {
    n: usize,          // building stories
    ndof: usize,       // n + (amd ? 1 : 0)
    mass: Vec<f64>,
    heights: Vec<f64>,
    ad: Mat, bd: Vec<f64>, ed: Vec<f64>, // discrete state space, dt fixed
    act_floor: usize,  // 0-based floor the actuator reacts on
    amd: bool,
}
const DT: f64 = 0.01;

fn build_plant(stories: &[StoryIn], damping_pct: f64, actuator: &str,
               act_floor: usize, amd_mass: f64) -> Plant {
    let n = stories.len();
    let amd = actuator == "amd";
    let ndof = n + amd as usize;
    let mut mass: Vec<f64> = stories.iter().map(|s| s.mass_t).collect();
    if amd { mass.push(amd_mass); }
    // Stiffness / damping matrices (kN/m, kN*s/m; mass in t => consistent).
    let mut k = zeros(ndof, ndof);
    for i in 0..n {
        let ki = stories[i].stiffness_kn_m;
        k[i][i] += ki;
        if i > 0 { k[i][i - 1] -= ki; k[i - 1][i] -= ki; k[i - 1][i - 1] += ki; }
    }
    if amd {
        // Passive AMD spring tuned near first-mode estimate, zeta_amd ~ 8%.
        let total_m: f64 = mass[..n].iter().sum();
        let w1 = (stories[0].stiffness_kn_m / total_m).sqrt() * 1.6;
        let ka = amd_mass * w1 * w1;
        let roof = n - 1;
        k[roof][roof] += ka; k[n][n] += ka; k[roof][n] -= ka; k[n][roof] -= ka;
    }
    // Rayleigh damping anchored near estimated first mode.
    let zeta = damping_pct / 100.0;
    let wa = 2.0 * std::f64::consts::PI / (0.1 * n as f64).max(0.2);
    let (alpha, beta) = (zeta * wa, zeta / wa);
    let mut c = zeros(ndof, ndof);
    for i in 0..ndof { for j in 0..ndof {
        c[i][j] = beta * k[i][j] + if i == j { alpha * mass[i] } else { 0.0 };
    } }
    if amd { // extra AMD dashpot
        let cd = 2.0 * 0.08 * (k[n][n] * amd_mass).sqrt();
        let roof = n - 1;
        c[roof][roof] += cd; c[n][n] += cd; c[roof][n] -= cd; c[n][roof] -= cd;
    }
    // Continuous A, B (actuator force kN), E (ground accel m/s^2).
    let dim = 2 * ndof;
    let mut a = zeros(dim, dim);
    let mut b = vec![0.0; dim];
    let mut e = vec![0.0; dim];
    for i in 0..ndof {
        a[i][ndof + i] = 1.0;
        for j in 0..ndof {
            a[ndof + i][j] = -k[i][j] / mass[i];
            a[ndof + i][ndof + j] = -c[i][j] / mass[i];
        }
        e[ndof + i] = if i < n { -1.0 } else { 0.0 }; // AMD not ground-driven
    }
    if amd {
        b[ndof + n] = 1.0 / amd_mass;              // +F on AMD mass
        b[ndof + n - 1] = -1.0 / mass[n - 1];      // -F reaction on roof
    } else {
        b[ndof + act_floor] = 1.0 / mass[act_floor];
    }
    // Discretise: Ad = I + A dt + (A dt)^2/2 ; Bd,Ed ~ dt*(I + A dt/2) v.
    let adt: Mat = a.iter().map(|r| r.iter().map(|x| x * DT).collect()).collect();
    let ad = add(&add(&eye(dim), &adt, 1.0), &mul(&adt, &adt), 0.5);
    let half = add(&eye(dim), &adt, 0.5);
    let bd: Vec<f64> = mul_vec(&half, &b).iter().map(|x| x * DT).collect();
    let ed: Vec<f64> = mul_vec(&half, &e).iter().map(|x| x * DT).collect();
    Plant { n, ndof, mass, heights: stories.iter().map(|s| s.height_m).collect(),
            ad, bd, ed, act_floor, amd }
}

fn lqr_gain(p: &Plant, q_w: f64, r_w: f64, fmax: f64) -> Vec<f64> {
    let dim = 2 * p.ndof;
    let mut q = zeros(dim, dim);
    for i in 0..p.n { q[i][i] = q_w * 2500.0; }              // drift ~ 1/(0.02 m)^2
    for i in 0..p.n { q[p.ndof + i][p.ndof + i] = q_w * 4.0; } // velocity
    let r = r_w / (0.30 * fmax).powi(2);
    let at = transpose(&p.ad);
    let mut pm = q.clone();
    for _ in 0..400 {
        let pa = mul(&pm, &p.ad);
        let atpa = mul(&at, &pa);
        let pb: Vec<f64> = (0..dim).map(|i| (0..dim).map(|j| pm[i][j] * p.bd[j]).sum()).collect();
        let denom = r + p.bd.iter().zip(&pb).map(|(x, y)| x * y).sum::<f64>();
        let atpb: Vec<f64> = (0..dim).map(|i| (0..dim).map(|j| at[i][j] * pb[j]).sum()).collect();
        let mut next = add(&q, &atpa, 1.0);
        for i in 0..dim { for j in 0..dim { next[i][j] -= atpb[i] * atpb[j] / denom; } }
        let delta: f64 = next.iter().zip(&pm)
            .flat_map(|(a, b)| a.iter().zip(b).map(|(x, y)| (x - y).abs()))
            .fold(0.0, f64::max);
        pm = next;
        if delta < 1e-6 { break; }
    }
    let pb: Vec<f64> = (0..dim).map(|i| (0..dim).map(|j| pm[i][j] * p.bd[j]).sum()).collect();
    let denom = r + p.bd.iter().zip(&pb).map(|(x, y)| x * y).sum::<f64>();
    // gain row: (R + B'PB)^-1 B' P Ad
    (0..dim).map(|j| (0..dim).map(|i| pb[i] * p.ad[i][j]).sum::<f64>() / denom).collect()
}

fn ground_motion(inp: &SimInput) -> Result<Vec<f64>, String> {
    if !inp.ground_accel_ms2.is_empty() {
        let gdt = inp.ground_dt_s.unwrap_or(0.0);
        if !(gdt > 0.0 && gdt <= 0.1) || inp.ground_accel_ms2.len() < 10
            || inp.ground_accel_ms2.len() > 200_000
            || inp.ground_accel_ms2.iter().any(|x| !x.is_finite()) {
            return Err("cannot_judge: ground_accel_ms2 needs ground_dt_s in (0,0.1] and 10..=200000 finite values".into());
        }
        // Resample (linear) onto DT.
        let total = (inp.ground_accel_ms2.len() as f64 - 1.0) * gdt;
        let steps = ((total / DT) as usize).min(12_000);
        return Ok((0..=steps).map(|s| {
            let t = s as f64 * DT / gdt;
            let i = (t.floor() as usize).min(inp.ground_accel_ms2.len() - 2);
            let f = t - i as f64;
            inp.ground_accel_ms2[i] * (1.0 - f) + inp.ground_accel_ms2[i + 1] * f
        }).collect());
    }
    let (wg, zg, _) = site_params(&inp.site)
        .ok_or_else(|| format!("cannot_judge: unknown site '{}'", inp.site))?;
    if !(inp.pga_g > 0.0 && inp.pga_g <= 2.0) {
        return Err("cannot_judge: pga_g must be within (0, 2]".into());
    }
    if !(inp.duration_s >= 5.0 && inp.duration_s <= 120.0) {
        return Err("cannot_judge: duration_s must be within [5, 120]".into());
    }
    // Deterministic xorshift white noise -> Kanai-Tajimi filter -> envelope.
    let steps = (inp.duration_s / DT) as usize;
    let mut s = inp.seed.max(1);
    let mut rnd = move || { s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 };
    let (mut xf, mut vf) = (0.0f64, 0.0f64);
    let mut ag = Vec::with_capacity(steps);
    for i in 0..steps {
        let t = i as f64 * DT;
        let env = (t / 3.0).min(1.0) * (-((t - inp.duration_s * 0.45).max(0.0)) / 8.0).exp();
        let w = rnd() * env;
        let af = -2.0 * zg * wg * vf - wg * wg * xf + w;
        vf += af * DT; xf += vf * DT;
        ag.push(-(2.0 * zg * wg * vf + wg * wg * xf));
    }
    let peak = ag.iter().fold(0.0f64, |m, x| m.max(x.abs())).max(1e-9);
    let scale = inp.pga_g * 9.80665 / peak;
    Ok(ag.iter().map(|x| x * scale).collect())
}

#[derive(Default)]
struct Metrics {
    peak_drift_ratio: f64, peak_roof_disp_m: f64, peak_floor_accel_ms2: f64,
    peak_base_shear_kn: f64, peak_force_kn: f64, saturation_pct: f64,
    control_energy_kj: f64, peak_stroke_m: f64,
}

fn run(p: &Plant, ag: &[f64], gain: Option<&[f64]>, vel_gain: f64,
       fmax: f64, delay_steps: usize, power_loss_step: Option<usize>,
       stroke_limit: Option<f64>) -> Metrics {
    let dim = 2 * p.ndof;
    let mut x = vec![0.0; dim];
    let mut queue = vec![0.0; delay_steps + 1];
    let mut m = Metrics::default();
    let mut sat = 0usize;
    let mut prev_v = vec![0.0; p.n];
    for (step, &g) in ag.iter().enumerate() {
        let powered = power_loss_step.map_or(true, |s| step < s);
        let mut cmd = 0.0;
        if powered {
            if let Some(gain) = gain {
                cmd = -gain.iter().zip(&x).map(|(a, b)| a * b).sum::<f64>();
            } else if vel_gain != 0.0 {
                // Collocated velocity feedback (skyhook-like, original gains).
                let vrel = if p.amd { x[p.ndof + p.n] - x[p.ndof + p.n - 1] }
                           else { x[p.ndof + p.act_floor] };
                cmd = -vel_gain * vrel;
            }
        }
        queue.push(cmd);
        let raw = queue.remove(0);
        let mut force = raw.clamp(-fmax, fmax);
        if raw.abs() > fmax { sat += 1; }
        if p.amd {
            if let Some(lim) = stroke_limit {
                let stroke = x[p.n] - x[p.n - 1];
                if stroke.abs() > lim && force.signum() == stroke.signum() { force = 0.0; }
            }
        }
        let mut nx = mul_vec(&p.ad, &x);
        for i in 0..dim { nx[i] += p.bd[i] * force + p.ed[i] * g; }
        x = nx;
        // Metrics.
        let mut below = 0.0;
        let mut shear = 0.0;
        for i in 0..p.n {
            let drift = (x[i] - below).abs() / p.heights[i];
            m.peak_drift_ratio = m.peak_drift_ratio.max(drift);
            below = x[i];
            let acc = (x[p.ndof + i] - prev_v[i]) / DT + g;
            m.peak_floor_accel_ms2 = m.peak_floor_accel_ms2.max(acc.abs());
            shear += p.mass[i] * acc;
            prev_v[i] = x[p.ndof + i];
        }
        m.peak_roof_disp_m = m.peak_roof_disp_m.max(x[p.n - 1].abs());
        let shear = shear.abs();
        m.peak_base_shear_kn = m.peak_base_shear_kn.max(shear);
        m.peak_force_kn = m.peak_force_kn.max(force.abs());
        let vrel = if p.amd { x[p.ndof + p.n] - x[p.ndof + p.n - 1] }
                   else { x[p.ndof + p.act_floor] };
        m.control_energy_kj += (force * vrel).abs() * DT;
        if p.amd { m.peak_stroke_m = m.peak_stroke_m.max((x[p.n] - x[p.n - 1]).abs()); }
    }
    m.saturation_pct = 100.0 * sat as f64 / ag.len().max(1) as f64;
    m
}

fn metrics_json(m: &Metrics, amd: bool) -> serde_json::Value {
    serde_json::json!({
        "peak_interstory_drift_ratio": m.peak_drift_ratio,
        "peak_roof_displacement_m": m.peak_roof_disp_m,
        "peak_floor_acceleration_ms2": m.peak_floor_accel_ms2,
        "peak_base_shear_proxy_kn": m.peak_base_shear_kn,
        "peak_control_force_kn": m.peak_force_kn,
        "actuator_saturation_pct": m.saturation_pct,
        "control_energy_kj": m.control_energy_kj,
        "peak_amd_stroke_m": if amd { serde_json::json!(m.peak_stroke_m) } else { serde_json::json!("cannot_judge") }
    })
}

pub fn info() -> serde_json::Value {
    serde_json::json!({
        "model_id": MODEL_ID, "version": MODEL_VERSION, "license": "MIT",
        "title_zh": "台灣建物主動控制耐震 MIT 模型（原創模擬）",
        "title_en": "Taiwan building active seismic control MIT model (original simulation)",
        "simulation_only": true, "hardware_output": false,
        "actuators": ["amd (roof active mass damper)", "active_brace", "active_tendon"],
        "control_laws": ["lqr", "velocity_feedback", "none"],
        "presets_synthetic_archetypes": ["rc_school_4f", "rc_residential_7f", "hospital_10f", "steel_office_15f"],
        "site_presets_synthetic": ["taipei_basin", "western_plain", "eastern_hard"],
        "fail_safe": "power_loss_at_s / delay_ms / force saturation / AMD stroke limit modelled; on power loss force=0 and AMD passive spring-damper remains",
        "provenance_zh": "原創程式與合成原型參數；未使用國震中心/台大資料、照片、程式或權重，未打包 OpenSees（非 MIT）。LQR/速度回饋/Kanai-Tajimi 為標準控制理論教科書方法，自行實作。",
        "provenance_en": "Original code and synthetic archetype parameters; no NCREE/NTU data, photos, code or weights; OpenSees (non-MIT) is not bundled. LQR / velocity feedback / Kanai-Tajimi are standard textbook control methods implemented from scratch.",
        "limits_zh": "剪力建築線性模型；合成地震動非實測紀錄、非台灣耐震規範設計地震；規範符合性 cannot_judge。不得直接控制真實致動器；實機須硬體在環測試、感測/通訊延遲與失效模式驗證，並經執照技師簽證。cannot_judge 不代表安全。",
        "limits_en": "Linear shear-building model; synthetic ground motion is not a recorded motion nor a Taiwan-code design earthquake; code compliance is cannot_judge. Never drive real actuators from this; hardware-in-the-loop testing, sensor/comms delay and failure-mode validation, and licensed-engineer sign-off are required. cannot_judge never means safe.",
        "endpoints": ["GET /api/active-control/info", "POST /api/active-control/simulate"]
    })
}

pub async fn api_info() -> impl IntoResponse { Json(info()) }

pub async fn api_simulate(Json(inp): Json<SimInput>) -> impl IntoResponse {
    match simulate(&inp) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err422(e),
    }
}

fn simulate(inp: &SimInput) -> Result<serde_json::Value, String> {
    let stories = if !inp.stories.is_empty() { inp.stories.clone() }
        else if let Some(p) = &inp.preset {
            preset_stories(p).ok_or_else(|| format!(
                "cannot_judge: unknown preset '{p}' (rc_school_4f|rc_residential_7f|hospital_10f|steel_office_15f)"))?
        } else {
            return Err("cannot_judge: provide preset or stories[]; nothing to simulate".into());
        };
    if stories.is_empty() || stories.len() > 20 {
        return Err("cannot_judge: stories must contain 1..=20 entries".into());
    }
    for (i, s) in stories.iter().enumerate() {
        if !(s.mass_t > 0.0 && s.mass_t.is_finite() && s.stiffness_kn_m > 0.0
            && s.stiffness_kn_m.is_finite() && s.height_m > 0.0 && s.height_m <= 10.0) {
            return Err(format!("cannot_judge: story {} mass_t/stiffness_kn_m/height_m must be positive finite (height<=10)", i + 1));
        }
    }
    if !(inp.damping_pct >= 0.0 && inp.damping_pct <= 30.0) {
        return Err("cannot_judge: damping_pct must be within 0..=30".into());
    }
    if !matches!(inp.actuator.as_str(), "amd" | "active_brace" | "active_tendon") {
        return Err(format!("cannot_judge: unknown actuator '{}'", inp.actuator));
    }
    if !matches!(inp.control_law.as_str(), "lqr" | "velocity_feedback" | "none") {
        return Err(format!("cannot_judge: unknown control_law '{}'", inp.control_law));
    }
    if !(inp.max_force_kn > 0.0 && inp.max_force_kn <= 100_000.0) {
        return Err("cannot_judge: max_force_kn must be within (0, 100000]".into());
    }
    if !(inp.q_weight > 0.0 && inp.q_weight <= 1e6 && inp.r_weight > 0.0 && inp.r_weight <= 1e6) {
        return Err("cannot_judge: q_weight/r_weight must be within (0, 1e6]".into());
    }
    if !(inp.delay_ms >= 0.0 && inp.delay_ms <= 2000.0) {
        return Err("cannot_judge: delay_ms must be within 0..=2000".into());
    }
    let total_mass: f64 = stories.iter().map(|s| s.mass_t).sum();
    let amd_mass = inp.amd_mass_t.unwrap_or(total_mass * 0.02);
    if inp.actuator == "amd" && !(amd_mass > 0.0 && amd_mass <= total_mass * 0.2) {
        return Err("cannot_judge: amd_mass_t must be within (0, 20% of total mass]".into());
    }
    if let Some(lim) = inp.amd_stroke_m {
        if !(lim > 0.0 && lim <= 5.0) {
            return Err("cannot_judge: amd_stroke_m must be within (0, 5]".into());
        }
    }
    let act_floor = inp.actuator_floor.unwrap_or(stories.len())
        .clamp(1, stories.len()) - 1;
    let ag = ground_motion(inp)?;
    let plant = build_plant(&stories, inp.damping_pct, &inp.actuator, act_floor, amd_mass);
    let delay_steps = (inp.delay_ms / 1000.0 / DT).round() as usize;
    let power_step = inp.power_loss_at_s.map(|s| (s / DT).round() as usize);
    let uncontrolled = run(&plant, &ag, None, 0.0, inp.max_force_kn, 0, None, inp.amd_stroke_m);
    let (gain, vel_gain) = match inp.control_law.as_str() {
        "lqr" => (Some(lqr_gain(&plant, inp.q_weight, inp.r_weight, inp.max_force_kn)), 0.0),
        "velocity_feedback" => (None, inp.q_weight * inp.max_force_kn / 0.5),
        _ => (None, 0.0),
    };
    let controlled = run(&plant, &ag, gain.as_deref(), vel_gain,
                         inp.max_force_kn, delay_steps, power_step, inp.amd_stroke_m);
    let red = |a: f64, b: f64| if a > 0.0 { 100.0 * (a - b) / a } else { 0.0 };
    let mut warnings = vec![
        "simulation_only_no_hardware_output".to_string(),
        "synthetic_ground_motion_not_code_design_earthquake".to_string(),
        "code_compliance_cannot_judge".to_string(),
    ];
    if inp.power_loss_at_s.is_some() { warnings.push("power_loss_fail_safe_passive_fallback_modelled".into()); }
    if inp.delay_ms > 0.0 { warnings.push("actuator_delay_modelled_stability_not_guaranteed".into()); }
    if controlled.saturation_pct > 20.0 { warnings.push("actuator_saturation_high_consider_larger_max_force".into()); }
    if controlled.peak_drift_ratio > uncontrolled.peak_drift_ratio {
        warnings.push("control_worsened_drift_check_delay_gains_saturation".into());
    }
    Ok(serde_json::json!({
        "status": "simulated", "model_id": MODEL_ID, "version": MODEL_VERSION, "license": "MIT",
        "preset": inp.preset, "stories": stories.len(),
        "actuator": inp.actuator, "actuator_floor": act_floor + 1,
        "amd_mass_t": if plant.amd { serde_json::json!(amd_mass) } else { serde_json::json!("cannot_judge") },
        "control_law": inp.control_law, "delay_ms": inp.delay_ms,
        "site": inp.site, "pga_g": inp.pga_g,
        "ground_motion": if inp.ground_accel_ms2.is_empty() { "synthetic_kanai_tajimi_seeded" } else { "caller_supplied" },
        "uncontrolled_passive_only": metrics_json(&uncontrolled, plant.amd),
        "controlled": metrics_json(&controlled, plant.amd),
        "reduction_pct": {
            "peak_drift_ratio": red(uncontrolled.peak_drift_ratio, controlled.peak_drift_ratio),
            "peak_roof_displacement": red(uncontrolled.peak_roof_disp_m, controlled.peak_roof_disp_m),
            "peak_floor_acceleration": red(uncontrolled.peak_floor_accel_ms2, controlled.peak_floor_accel_ms2)
        },
        "warnings": warnings,
        "note_zh": "原創 MIT 模擬模型；合成原型與地震動，非規範設計、非實機控制，規範符合性 cannot_judge，須技師最終判斷。",
        "note_en": "Original MIT simulation model; synthetic archetype and ground motion, not code design or real hardware control; code compliance is cannot_judge and licensed-engineer judgement is required."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> SimInput {
        serde_json::from_value(serde_json::json!({"preset": "rc_residential_7f"})).unwrap()
    }
    #[test]
    fn lqr_amd_reduces_drift() {
        let v = simulate(&base()).unwrap();
        let red = v["reduction_pct"]["peak_drift_ratio"].as_f64().unwrap();
        assert!(red > 5.0, "drift reduction {red}%");
        assert!(v["controlled"]["peak_control_force_kn"].as_f64().unwrap() <= 500.0);
    }
    #[test]
    fn saturation_and_power_loss_respected() {
        let mut i = base();
        i.max_force_kn = 50.0; i.power_loss_at_s = Some(5.0); i.delay_ms = 50.0;
        let v = simulate(&i).unwrap();
        assert!(v["controlled"]["peak_control_force_kn"].as_f64().unwrap() <= 50.0);
        assert!(v["warnings"].as_array().unwrap().iter()
            .any(|w| w.as_str() == Some("power_loss_fail_safe_passive_fallback_modelled")));
    }
    #[test]
    fn invalid_is_cannot_judge() {
        let i: SimInput = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(simulate(&i).unwrap_err().starts_with("cannot_judge"));
        let mut i = base(); i.actuator = "magic".into();
        assert!(simulate(&i).unwrap_err().starts_with("cannot_judge"));
    }
    #[test]
    fn info_declares_mit_simulation_only() {
        let v = info();
        assert_eq!(v["license"], "MIT");
        assert_eq!(v["hardware_output"], false);
    }
}
