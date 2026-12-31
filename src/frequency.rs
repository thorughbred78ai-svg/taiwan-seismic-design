//! tw-building-frequency-mit v0.1.0 — original MIT model (HHHuang).
//! Identifies a building's fundamental frequency from roof/floor and ground
//! acceleration time histories (Welch PSD peak picking + roof/ground transfer
//! function + AR-spectrum cross-check, all implemented here from standard
//! textbook methods), temperature-corrects it, and converts a frequency drop
//! vs. a baseline into an equivalent stiffness-loss preliminary assessment.
//! No NCREE/NTU/other-party data, code or weights. Synthetic validation only;
//! real-world accuracy is cannot_judge. Never a red/yellow-tag determination;
//! cannot_judge never means safe; licensed-engineer final judgment required.
use axum::{http::StatusCode, response::Json};
use serde::Deserialize;

#[derive(Deserialize, Default, Clone)]
pub struct Synthetic {
    pub seed: Option<u64>,
    pub duration_s: Option<f64>,
    pub baseline_freq_hz: Option<f64>,
    pub stiffness_loss_pct: Option<f64>,
    pub damping_pct: Option<f64>,
    pub noise_pct: Option<f64>,
    pub drift_rms_ratio: Option<f64>,
    pub clip_rms_ratio: Option<f64>,
    pub temp_coeff_true_pct_per_c: Option<f64>,
}

#[derive(Deserialize, Default, Clone)]
pub struct HistoryPoint { pub freq_hz: f64, pub temperature_c: f64 }

#[derive(Deserialize, Default)]
pub struct AssessInput {
    pub sample_rate_hz: Option<f64>,
    pub roof_accel: Option<Vec<f64>>,
    pub ground_accel: Option<Vec<f64>>,
    pub baseline_roof_accel: Option<Vec<f64>>,
    pub baseline_ground_accel: Option<Vec<f64>>,
    pub baseline_freq_hz: Option<f64>,
    pub temperature_c: Option<f64>,
    pub baseline_temperature_c: Option<f64>,
    pub temp_coeff_pct_per_c: Option<f64>,
    pub baseline_history: Option<Vec<HistoryPoint>>,
    pub archetype: Option<String>, // rc_frame|rc_brick_infill|soft_story|school_rc|steel_frame
    pub stories: Option<f64>,
    pub pga_g: Option<f64>,
    pub search_band_hz: Option<[f64; 2]>,
    pub synthetic: Option<Synthetic>,
}

struct Archetype { id: &'static str, zh: &'static str, f_coeff: f64, damping_pct: f64, temp_pct_per_c: f64, vuln: f64 }
fn archetype(id: &str) -> Option<Archetype> {
    Some(match id {
        "rc_frame" => Archetype { id: "rc_frame", zh: "RC 構架住宅", f_coeff: 12.0, damping_pct: 3.0, temp_pct_per_c: -0.08, vuln: 0.0 },
        "rc_brick_infill" => Archetype { id: "rc_brick_infill", zh: "RC 磚填充牆", f_coeff: 14.0, damping_pct: 4.0, temp_pct_per_c: -0.12, vuln: 0.3 },
        "soft_story" => Archetype { id: "soft_story", zh: "軟弱層 RC", f_coeff: 9.0, damping_pct: 3.5, temp_pct_per_c: -0.06, vuln: 0.5 },
        "school_rc" => Archetype { id: "school_rc", zh: "RC 校舍", f_coeff: 10.0, damping_pct: 3.0, temp_pct_per_c: -0.08, vuln: 0.1 },
        "steel_frame" => Archetype { id: "steel_frame", zh: "鋼構", f_coeff: 8.0, damping_pct: 2.0, temp_pct_per_c: -0.04, vuln: 0.0 },
        _ => return None,
    })
}

fn err(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({
        "status": "cannot_judge", "error": msg,
        "note": "cannot_judge 不代表安全 / cannot_judge never means safe; 須執業技師最終判斷 / licensed engineer final judgment required"
    })))
}

// ---------- deterministic RNG (xorshift64* + Box-Muller), synthetic only ----------
struct Rng(u64, Option<f64>);
impl Rng {
    fn next_u64(&mut self) -> u64 { let mut x = self.0; x ^= x >> 12; x ^= x << 25; x ^= x >> 27; self.0 = x; x.wrapping_mul(0x2545F4914F6CDD1D) }
    fn uniform(&mut self) -> f64 { (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64 }
    fn gauss(&mut self) -> f64 {
        if let Some(v) = self.1.take() { return v; }
        let (u1, u2) = (self.uniform().max(1e-12), self.uniform());
        let r = (-2.0 * u1.ln()).sqrt();
        self.1 = Some(r * (2.0 * std::f64::consts::PI * u2).sin());
        r * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

/// Synthetic SDOF roof/ground pair: Kanai-Tajimi-filtered noise ground motion,
/// SDOF relative response integrated semi-implicitly. Labelled synthetic.
fn synth_pair(seed: u64, fs: f64, dur: f64, f0: f64, zeta: f64, noise_pct: f64,
              drift_ratio: f64, clip_ratio: Option<f64>) -> (Vec<f64>, Vec<f64>) {
    let n = (fs * dur) as usize;
    let dt = 1.0 / fs;
    let mut rng = Rng(seed.max(1), None);
    let (wg, zg) = (2.0 * std::f64::consts::PI * 2.5, 0.35);
    let w = 2.0 * std::f64::consts::PI * f0;
    let (mut xf, mut vf, mut x, mut v) = (0.0, 0.0, 0.0, 0.0);
    let mut ground = Vec::with_capacity(n);
    let mut roof = Vec::with_capacity(n);
    for _ in 0..n {
        let white = rng.gauss();
        let af = -2.0 * zg * wg * vf - wg * wg * xf + white * wg * 2.0;
        vf += af * dt; xf += vf * dt;
        let ag = -(2.0 * zg * wg * vf + wg * wg * xf) * 0.05;
        let a_rel = -2.0 * zeta * w * v - w * w * x - ag;
        v += a_rel * dt; x += v * dt;
        ground.push(ag);
        roof.push(ag + a_rel);
    }
    let rms = (roof.iter().map(|y| y * y).sum::<f64>() / n as f64).sqrt().max(1e-12);
    for i in 0..n {
        roof[i] += rng.gauss() * rms * noise_pct / 100.0
            + drift_ratio * rms * (i as f64 / n as f64 - 0.5);
        if let Some(c) = clip_ratio { roof[i] = roof[i].clamp(-c * rms, c * rms); }
    }
    (roof, ground)
}

// ---------- FFT (iterative radix-2, original) ----------
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j ^= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        for i in (0..n).step_by(len) {
            let (mut cwr, mut cwi) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (ur, ui) = (re[i + k], im[i + k]);
                let (vr, vi) = (re[i + k + len / 2] * cwr - im[i + k + len / 2] * cwi,
                                re[i + k + len / 2] * cwi + im[i + k + len / 2] * cwr);
                re[i + k] = ur + vr; im[i + k] = ui + vi;
                re[i + k + len / 2] = ur - vr; im[i + k + len / 2] = ui - vi;
                let t = cwr * wr - cwi * wi; cwi = cwr * wi + cwi * wr; cwr = t;
            }
        }
        len <<= 1;
    }
}

struct Qc { rms: f64, clip_frac: f64, drift_ratio: f64, spike_ratio: f64, flat: bool }
fn qc(x: &[f64]) -> Qc {
    let n = x.len() as f64;
    let mean = x.iter().sum::<f64>() / n;
    let var = x.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    let std = var.sqrt();
    let max_abs = x.iter().map(|v| v.abs()).fold(0.0, f64::max);
    let clip_frac = if max_abs > 0.0 { x.iter().filter(|v| v.abs() >= 0.999 * max_abs).count() as f64 / n } else { 0.0 };
    // linear trend total change / std
    let (sx, sxx, sxy) = x.iter().enumerate().fold((0.0, 0.0, 0.0), |(a, b, c), (i, v)| {
        let t = i as f64 / n - 0.5; (a + t, b + t * t, c + t * (v - mean)) });
    let slope = if sxx > 0.0 { (sxy - sx * 0.0) / sxx } else { 0.0 };
    Qc { rms: std, clip_frac, drift_ratio: if std > 0.0 { slope.abs() / std } else { 0.0 },
         spike_ratio: if std > 0.0 { max_abs / std } else { 0.0 }, flat: std < 1e-12 }
}

fn detrend(x: &[f64]) -> Vec<f64> {
    let n = x.len() as f64;
    let mean = x.iter().sum::<f64>() / n;
    let (sxx, sxy) = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| {
        let t = i as f64 / n - 0.5; (a + t * t, b + t * (v - mean)) });
    let slope = if sxx > 0.0 { sxy / sxx } else { 0.0 };
    x.iter().enumerate().map(|(i, v)| v - mean - slope * (i as f64 / n - 0.5)).collect()
}

struct Ident {
    f_hz: f64, f_ar_hz: f64, snr: f64, sharpness: f64, coherence: Option<f64>,
    ci95_pct: f64, quality: f64, method: &'static str, qc: Qc, seg_peaks: usize,
}

/// Welch PSD (+ transfer/coherence when ground given) peak picking in band,
/// parabolic interpolation, AR(Yule-Walker) spectrum cross-check.
fn identify(roof_raw: &[f64], ground_raw: Option<&[f64]>, fs: f64, band: [f64; 2]) -> Result<Ident, String> {
    let q = qc(roof_raw);
    if q.flat { return Err("屋頂訊號平坦/無變異，感測器異常，無法判讀 / flat roof signal, sensor fault".into()); }
    let roof = detrend(roof_raw);
    let ground = ground_raw.map(detrend);
    let n = roof.len();
    let mut seg = 256usize;
    while seg * 2 <= n.min(2048) { seg *= 2; }
    let hop = seg / 2;
    let nb = seg / 2 + 1;
    let (mut psd_r, mut psd_g, mut cross_re, mut cross_im) =
        (vec![0.0; nb], vec![0.0; nb], vec![0.0; nb], vec![0.0; nb]);
    let mut seg_scores: Vec<Vec<f64>> = Vec::new();
    let mut starts = Vec::new();
    let mut s = 0;
    while s + seg <= n { starts.push(s); s += hop; }
    if starts.is_empty() { return Err("歷時太短，無法判讀 / record too short".into()); }
    let win: Vec<f64> = (0..seg).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (seg - 1) as f64).cos()).collect();
    for &st in &starts {
        let (mut rr, mut ri) = (vec![0.0; seg], vec![0.0; seg]);
        for i in 0..seg { rr[i] = roof[st + i] * win[i]; }
        fft(&mut rr, &mut ri);
        let mut score = vec![0.0; nb];
        if let Some(g) = &ground {
            let (mut gr, mut gi) = (vec![0.0; seg], vec![0.0; seg]);
            for i in 0..seg { gr[i] = g[st + i] * win[i]; }
            fft(&mut gr, &mut gi);
            for k in 0..nb {
                psd_r[k] += rr[k] * rr[k] + ri[k] * ri[k];
                psd_g[k] += gr[k] * gr[k] + gi[k] * gi[k];
                cross_re[k] += rr[k] * gr[k] + ri[k] * gi[k];
                cross_im[k] += ri[k] * gr[k] - rr[k] * gi[k];
                let denom = (gr[k] * gr[k] + gi[k] * gi[k]).max(1e-30);
                score[k] = ((rr[k] * gr[k] + ri[k] * gi[k]).powi(2)
                    + (ri[k] * gr[k] - rr[k] * gi[k]).powi(2)).sqrt() / denom;
            }
        } else {
            for k in 0..nb { psd_r[k] += rr[k] * rr[k] + ri[k] * ri[k]; score[k] = psd_r[k]; }
        }
        seg_scores.push(score);
    }
    let df = fs / seg as f64;
    let (k_lo, k_hi) = (((band[0] / df).ceil() as usize).max(1),
                        ((band[1] / df).floor() as usize).min(nb - 2));
    if k_hi <= k_lo + 2 { return Err("搜尋頻帶太窄/取樣率不足，無法判讀 / search band too narrow".into()); }
    // averaged score spectrum
    let mut spec = vec![0.0; nb];
    let mut coherence_at = vec![0.0; nb];
    for k in 0..nb {
        if ground.is_some() {
            let cross2 = cross_re[k].powi(2) + cross_im[k].powi(2);
            coherence_at[k] = if psd_r[k] > 0.0 && psd_g[k] > 0.0 { (cross2 / (psd_r[k] * psd_g[k])).min(1.0) } else { 0.0 };
            spec[k] = cross2.sqrt() / psd_g[k].max(1e-30) * coherence_at[k].sqrt();
        } else { spec[k] = psd_r[k]; }
    }
    // 3-point smoothing for peak search
    let smooth: Vec<f64> = (0..nb).map(|k| {
        let a = spec[k.saturating_sub(1)]; let c = spec[(k + 1).min(nb - 1)];
        (a + 2.0 * spec[k] + c) / 4.0 }).collect();
    let k_peak = (k_lo..=k_hi).max_by(|&a, &b| smooth[a].partial_cmp(&smooth[b]).unwrap()).unwrap();
    // parabolic interpolation on log spectrum
    let (y0, y1, y2) = (smooth[k_peak - 1].max(1e-30).ln(), smooth[k_peak].max(1e-30).ln(), smooth[k_peak + 1].max(1e-30).ln());
    let denom = y0 - 2.0 * y1 + y2;
    let shift = if denom.abs() > 1e-12 { (0.5 * (y0 - y2) / denom).clamp(-1.0, 1.0) } else { 0.0 };
    let f_hz = (k_peak as f64 + shift) * df;
    // quality metrics
    let mut band_vals: Vec<f64> = smooth[k_lo..=k_hi].to_vec();
    band_vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = band_vals[band_vals.len() / 2].max(1e-30);
    let snr = smooth[k_peak] / median;
    let shoulder = |f: f64| { let k = ((f / df).round() as usize).clamp(k_lo, k_hi); smooth[k] };
    let sharpness = smooth[k_peak] / ((shoulder(f_hz * 0.8) + shoulder(f_hz * 1.25)) / 2.0).max(1e-30);
    let coherence = ground.as_ref().map(|_| coherence_at[k_peak]);
    // per-segment peak scatter -> CI
    let mut peaks = Vec::new();
    for score in &seg_scores {
        let lo = ((f_hz * 0.8 / df).ceil() as usize).max(k_lo);
        let hi = ((f_hz * 1.25 / df).floor() as usize).min(k_hi);
        if hi > lo {
            let kp = (lo..=hi).max_by(|&a, &b| score[a].partial_cmp(&score[b]).unwrap()).unwrap();
            peaks.push(kp as f64 * df);
        }
    }
    let (ci95_pct, seg_peaks) = if peaks.len() >= 3 {
        let m = peaks.iter().sum::<f64>() / peaks.len() as f64;
        let sd = (peaks.iter().map(|p| (p - m).powi(2)).sum::<f64>() / peaks.len() as f64).sqrt();
        ((1.96 * sd / (peaks.len() as f64).sqrt() / f_hz * 100.0).max(df / f_hz * 50.0), peaks.len())
    } else { (df / f_hz * 100.0, peaks.len()) };
    // AR cross-check (Yule-Walker, Levinson-Durbin, order 24)
    let f_ar = ar_peak(&roof, fs, band).unwrap_or(f_hz);
    let ar_agree = 1.0 - ((f_ar - f_hz).abs() / f_hz * 5.0).min(1.0);
    let mut quality = 0.30 * (snr.ln() / 4.0).clamp(0.0, 1.0)
        + 0.20 * (sharpness.ln() / 2.5).clamp(0.0, 1.0)
        + 0.25 * coherence.unwrap_or(0.6)
        + 0.25 * ar_agree;
    if q.clip_frac > 0.02 { quality *= 0.4; }
    if q.drift_ratio > 2.0 { quality *= 0.4; }
    if q.spike_ratio > 14.0 { quality *= 0.7; }
    Ok(Ident { f_hz, f_ar_hz: f_ar, snr, sharpness, coherence, ci95_pct,
               quality: quality.clamp(0.0, 1.0),
               method: if ground.is_some() { "welch_transfer+ar" } else { "welch_psd+ar" },
               qc: q, seg_peaks })
}

fn ar_peak(x: &[f64], fs: f64, band: [f64; 2]) -> Option<f64> {
    let order = 24usize;
    let n = x.len();
    if n < order * 8 { return None; }
    let mut r = vec![0.0; order + 1];
    for lag in 0..=order {
        r[lag] = x[..n - lag].iter().zip(&x[lag..]).map(|(a, b)| a * b).sum::<f64>() / n as f64;
    }
    if r[0] <= 0.0 { return None; }
    // Levinson-Durbin
    let mut a = vec![0.0; order + 1];
    let mut e = r[0];
    for i in 1..=order {
        let mut acc = r[i];
        for j in 1..i { acc += a[j] * r[i - j]; }
        let k = -acc / e;
        let prev = a.clone();
        a[i] = k;
        for j in 1..i { a[j] = prev[j] + k * prev[i - j]; }
        e *= 1.0 - k * k;
        if e <= 0.0 { return None; }
    }
    let steps = 1200;
    let (mut best_f, mut best_v) = (band[0], f64::MIN);
    for s in 0..=steps {
        let f = band[0] + (band[1] - band[0]) * s as f64 / steps as f64;
        let w = 2.0 * std::f64::consts::PI * f / fs;
        let (mut re, mut im) = (1.0, 0.0);
        for j in 1..=order { re += a[j] * (w * j as f64).cos(); im -= a[j] * (w * j as f64).sin(); }
        let v = e / (re * re + im * im).max(1e-30);
        if v > best_v { best_v = v; best_f = f; }
    }
    Some(best_f)
}

pub async fn api_info() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "model_id": "tw-building-frequency-mit", "model_version": "0.1.0",
        "license": "MIT", "creator": "HHHuang",
        "purpose_zh": "由建築物屋頂/樓層與地面加速度歷時辨識基本頻率，溫度校正後與基線比較，換算等效勁度損失，作為耐震初步評估科學化依據之一",
        "purpose_en": "Identify fundamental frequency from roof/floor + ground acceleration histories, temperature-correct, compare with baseline, convert to equivalent stiffness loss for preliminary seismic assessment",
        "methods": ["Welch PSD peak picking (Hann, 50% overlap, parabolic interpolation)",
                    "roof/ground transfer function |Sxy|/Sxx with coherence weighting",
                    "AR(24) Yule-Walker spectrum cross-check",
                    "temperature regression correction (baseline history or archetype coefficient)",
                    "delta_f/f and equivalent stiffness loss 1-(f_after/f_before)^2",
                    "rule+logistic preliminary grade with quality gate (SNR/sharpness/coherence/AR agreement/clipping/drift)"],
        "archetypes": ["rc_frame","rc_brick_infill","soft_story","school_rc","steel_frame"],
        "input": {"sample_rate_hz": "20..500", "roof_accel": "array, 512..200000 pts",
                  "ground_accel": "optional same length", "baseline_freq_hz": "or baseline_roof_accel",
                  "temperature_c": "optional", "baseline_temperature_c": "optional",
                  "baseline_history": "[{freq_hz,temperature_c}] >=5 for regression",
                  "archetype": "optional", "stories": "optional", "pga_g": "optional",
                  "synthetic": "{seed,duration_s,baseline_freq_hz,stiffness_loss_pct,noise_pct,...} reproducible synthetic example"},
        "grades": ["no_significant_change","monitor","suspected_damage","severe_suspected","cannot_judge"],
        "benchmark": "docs/BENCHMARK-FREQUENCY.md; external real-data accuracy cannot_judge (no licensed external dataset bundled)",
        "limits": "初步評估依據之一，非紅黃單、非規範符合性判定；cannot_judge 不代表安全；須執業技師最終判斷 / preliminary evidence only, not a red/yellow-tag or code-compliance determination; cannot_judge never means safe; licensed engineer final judgment required. 請勿輸入機密/個資 / do not enter confidential or personal data.",
        "provenance": "原創 MIT 實作（標準訊號方法自行實作），未使用國震中心/台大/他人資料、程式或權重 / original MIT implementation of standard methods; no NCREE/NTU/third-party data, code or weights"
    }))
}

pub async fn api_assess(Json(inp): Json<AssessInput>) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let arch_id = inp.archetype.as_deref().unwrap_or("rc_frame");
    let arch = archetype(arch_id).ok_or_else(|| err("archetype 須為 rc_frame|rc_brick_infill|soft_story|school_rc|steel_frame"))?;
    let stories = inp.stories.unwrap_or(5.0);
    if !(1.0..=60.0).contains(&stories) { return Err(err("stories 須為 1..60 / stories out of range")); }
    let fs = inp.sample_rate_hz.unwrap_or(100.0);
    if !(20.0..=500.0).contains(&fs) { return Err(err("sample_rate_hz 須為 20..500 / sample rate out of range")); }
    let expected_f = arch.f_coeff / stories;
    let band = inp.search_band_hz.unwrap_or_else(|| {
        if inp.stories.is_some() || inp.synthetic.is_some() {
            [(expected_f * 0.35).max(0.15), (expected_f * 2.2).min(fs * 0.45)]
        } else { [0.3, 12.0f64.min(fs * 0.45)] }
    });
    if band[0] <= 0.0 || band[1] <= band[0] || band[1] >= fs / 2.0 {
        return Err(err("search_band_hz 不合法（須 0<lo<hi<fs/2）/ invalid search band"));
    }
    let mut warnings: Vec<String> = Vec::new();
    let mut ground_truth: Option<serde_json::Value> = None;
    // Resolve current + baseline signals (synthetic generator or caller arrays).
    let (roof, ground, baseline_freq_in, baseline_signal) = if let Some(syn) = &inp.synthetic {
        let seed = syn.seed.unwrap_or(20261231);
        let dur = syn.duration_s.unwrap_or(60.0).clamp(10.0, 300.0);
        let f_base = syn.baseline_freq_hz.unwrap_or(expected_f);
        let loss = syn.stiffness_loss_pct.unwrap_or(0.0).clamp(0.0, 90.0);
        let zeta = syn.damping_pct.unwrap_or(arch.damping_pct) / 100.0;
        let noise = syn.noise_pct.unwrap_or(5.0).clamp(0.0, 200.0);
        let dtemp = inp.temperature_c.unwrap_or(25.0) - inp.baseline_temperature_c.unwrap_or(25.0);
        let coeff_true = syn.temp_coeff_true_pct_per_c.unwrap_or(arch.temp_pct_per_c);
        let f_true = f_base * (1.0 - loss / 100.0).sqrt() * (1.0 + coeff_true / 100.0 * dtemp);
        let (roof, ground) = synth_pair(seed, fs, dur, f_true, zeta, noise,
                                        syn.drift_rms_ratio.unwrap_or(0.0), syn.clip_rms_ratio);
        let (broof, bground) = synth_pair(seed.wrapping_add(777), fs, dur, f_base, zeta, noise, 0.0, None);
        ground_truth = Some(serde_json::json!({"synthetic": true, "seed": seed,
            "true_baseline_freq_hz": f_base, "true_current_freq_hz": f_true,
            "true_stiffness_loss_pct": loss, "temp_coeff_true_pct_per_c": coeff_true,
            "note": "合成範例真值，僅供方法驗證 / synthetic ground truth for method checking only"}));
        (roof, Some(ground), None, Some((broof, Some(bground))))
    } else {
        let roof = inp.roof_accel.clone().ok_or_else(|| err("缺 roof_accel（或 synthetic 範例），無法判讀 / roof_accel or synthetic required"))?;
        (roof, inp.ground_accel.clone(), inp.baseline_freq_hz,
         inp.baseline_roof_accel.clone().map(|b| (b, inp.baseline_ground_accel.clone())))
    };
    let check = |x: &[f64], name: &str| -> Result<(), (StatusCode, Json<serde_json::Value>)> {
        if x.len() < 512 || x.len() > 200_000 { return Err(err(&format!("{name} 點數須為 512..200000 / length out of range"))); }
        if x.iter().any(|v| !v.is_finite()) { return Err(err(&format!("{name} 含非有限值 / non-finite values"))); }
        Ok(())
    };
    check(&roof, "roof_accel")?;
    if let Some(g) = &ground {
        check(g, "ground_accel")?;
        if g.len() != roof.len() { return Err(err("ground_accel 與 roof_accel 長度須一致 / length mismatch")); }
    }
    let cur = identify(&roof, ground.as_deref(), fs, band).map_err(|e| err(&e))?;
    // Baseline frequency: given, or identified from baseline signal.
    let mut baseline_ident: Option<Ident> = None;
    let baseline_f = if let Some(f) = baseline_freq_in {
        if !(0.05..=50.0).contains(&f) { return Err(err("baseline_freq_hz 超出合理範圍 / out of range")); }
        Some(f)
    } else if let Some((broof, bground)) = &baseline_signal {
        check(broof, "baseline_roof_accel")?;
        let bi = identify(broof, bground.as_deref(), fs, band).map_err(|e| err(&e))?;
        let f = bi.f_hz; baseline_ident = Some(bi); Some(f)
    } else { None };
    // Temperature coefficient: regression on baseline history > caller > archetype.
    let (mut coeff_pct, mut coeff_source) = (arch.temp_pct_per_c, "archetype_default_synthetic_assumption");
    if let Some(c) = inp.temp_coeff_pct_per_c { coeff_pct = c; coeff_source = "caller_supplied"; }
    let mut regression_r2: Option<f64> = None;
    if let Some(hist) = &inp.baseline_history {
        let pts: Vec<&HistoryPoint> = hist.iter().filter(|p| p.freq_hz > 0.0 && p.temperature_c.is_finite()).collect();
        if pts.len() >= 5 {
            let (mt, mf) = (pts.iter().map(|p| p.temperature_c).sum::<f64>() / pts.len() as f64,
                            pts.iter().map(|p| p.freq_hz).sum::<f64>() / pts.len() as f64);
            let sxx: f64 = pts.iter().map(|p| (p.temperature_c - mt).powi(2)).sum();
            let trange = pts.iter().map(|p| p.temperature_c).fold(f64::MIN, f64::max)
                       - pts.iter().map(|p| p.temperature_c).fold(f64::MAX, f64::min);
            if sxx > 0.0 && trange >= 5.0 {
                let slope: f64 = pts.iter().map(|p| (p.temperature_c - mt) * (p.freq_hz - mf)).sum::<f64>() / sxx;
                let ss_tot: f64 = pts.iter().map(|p| (p.freq_hz - mf).powi(2)).sum();
                let ss_res: f64 = pts.iter().map(|p| (p.freq_hz - mf - slope * (p.temperature_c - mt)).powi(2)).sum();
                regression_r2 = Some(if ss_tot > 0.0 { 1.0 - ss_res / ss_tot } else { 0.0 });
                coeff_pct = slope / mf * 100.0;
                coeff_source = "baseline_history_regression";
            } else { warnings.push("baseline_history 溫度範圍不足 5°C，未做回歸校正 / history temperature range <5C, regression skipped".into()); }
        }
    }
    let (temp, base_temp) = (inp.temperature_c, inp.baseline_temperature_c);
    let dtemp = match (temp, base_temp) { (Some(t), Some(b)) => t - b, _ => 0.0 };
    if temp.is_none() || base_temp.is_none() {
        warnings.push("缺溫度資料，未做環境校正，不確定性加大 / temperature missing, no environmental correction, wider uncertainty".into());
    }
    let f_corr = cur.f_hz / (1.0 + coeff_pct / 100.0 * dtemp).max(0.5);
    let env_unc_pct: f64 = if temp.is_some() && base_temp.is_some() { 0.5 } else { 1.5 };
    let ident_json = |i: &Ident| serde_json::json!({
        "freq_hz": i.f_hz, "period_s": 1.0 / i.f_hz, "ar_freq_hz": i.f_ar_hz,
        "method": i.method, "snr_peak_over_median": i.snr, "peak_sharpness": i.sharpness,
        "coherence_at_peak": i.coherence, "ci95_pct": i.ci95_pct, "quality": i.quality,
        "segments": i.seg_peaks,
        "sensor_qc": {"rms": i.qc.rms, "clip_fraction": i.qc.clip_frac,
                      "drift_rms_ratio": i.qc.drift_ratio, "spike_ratio": i.qc.spike_ratio}});
    let mut out = serde_json::json!({
        "model_id": "tw-building-frequency-mit", "model_version": "0.1.0", "license": "MIT",
        "archetype": arch.id, "archetype_zh": arch.zh, "stories": stories,
        "expected_freq_hz_archetype": expected_f, "search_band_hz": band,
        "current": ident_json(&cur),
        "baseline_freq_hz": baseline_f,
        "baseline_identification": baseline_ident.as_ref().map(&ident_json),
        "temperature_c": temp, "baseline_temperature_c": base_temp,
        "temp_coeff_pct_per_c": coeff_pct, "temp_coeff_source": coeff_source,
        "temp_regression_r2": regression_r2,
        "freq_corrected_hz": f_corr, "ground_truth_synthetic": ground_truth,
        "warnings": warnings,
        "limits": "初步評估依據之一，非紅黃單、非規範符合性判定；cannot_judge 不代表安全；須執業技師最終判斷 / preliminary evidence only; cannot_judge never means safe; licensed engineer final judgment required"
    });
    // Quality / baseline gates.
    let base_quality = baseline_ident.as_ref().map(|b| b.quality).unwrap_or(1.0);
    if baseline_f.is_none() {
        out["status"] = "cannot_judge".into();
        out["grade"] = "cannot_judge".into();
        out["reason"] = "已辨識基本頻率，但缺基線頻率/基線歷時，無法判讀受損變化（不代表安全）/ frequency identified but no baseline; damage change cannot_judge (never means safe)".into();
        return Ok(Json(out));
    }
    if cur.quality < 0.35 || base_quality < 0.35 {
        out["status"] = "cannot_judge".into();
        out["grade"] = "cannot_judge".into();
        out["reason"] = "資料品質不足（SNR/相干性/AR 一致性/削波/漂移），無法判讀（不代表安全）/ insufficient data quality; cannot_judge (never means safe)".into();
        return Ok(Json(out));
    }
    let bf = baseline_f.unwrap();
    let ratio = f_corr / bf;
    let delta_pct = (ratio - 1.0) * 100.0;
    let drop_pct = -delta_pct;
    let stiffness_loss_pct = (1.0 - ratio * ratio) * 100.0;
    let ci_pct = (cur.ci95_pct.powi(2)
        + baseline_ident.as_ref().map(|b| b.ci95_pct.powi(2)).unwrap_or(0.25)
        + env_unc_pct.powi(2)).sqrt();
    // Rule+logistic preliminary grade (original hand-set coefficients,
    // disclosed; not trained on real damage labels).
    let pga = inp.pga_g.unwrap_or(0.0).clamp(0.0, 1.5);
    let logit = -2.4 + 0.55 * drop_pct + 3.5 * (stiffness_loss_pct / 100.0)
        + arch.vuln + if pga > 0.25 { 0.4 } else { 0.0 } - 1.2 * (1.0 - cur.quality);
    let prob = 1.0 / (1.0 + (-logit).exp());
    let (grade, grade_zh, action) = if drop_pct < 2.0 && prob < 0.35 {
        ("no_significant_change", "無顯著變化", "頻率變化在環境/量測不確定性內；持續監測，仍須技師確認 / within environmental/measurement uncertainty; keep monitoring, engineer confirmation still required")
    } else if drop_pct < 4.0 {
        ("monitor", "注意監測", "輕微頻率下降，建議加密監測並檢查感測器與溫度校正 / slight drop; denser monitoring and sensor/temperature check advised")
    } else if drop_pct < 8.0 {
        ("suspected_damage", "疑似受損", "建議技師儘速現地評估（裂縫/層間位移/構件檢查）/ prompt on-site engineer assessment advised")
    } else {
        ("severe_suspected", "疑似嚴重受損", "建議立即限制使用並通報主管機關/技師鑑定；非紅黃單判定 / restrict use and notify authorities/engineer; not a red/yellow-tag determination")
    };
    out["status"] = "ok".into();
    out["grade"] = grade.into();
    out["grade_zh"] = grade_zh.into();
    out["delta_f_pct"] = delta_pct.into();
    out["freq_drop_pct"] = drop_pct.into();
    out["equivalent_stiffness_loss_pct"] = stiffness_loss_pct.into();
    out["delta_f_ci95_pct"] = ci_pct.into();
    out["damage_probability"] = prob.into();
    out["confidence"] = (cur.quality * (1.0 - (ci_pct / 10.0).min(0.5))).clamp(0.0, 1.0).into();
    out["recommendation"] = action.into();
    out["validation"] = "合成 benchmark 見 docs/BENCHMARK-FREQUENCY.md；外部真實資料準確率 cannot_judge / synthetic benchmark only; real-world accuracy cannot_judge".into();
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn assess(v: serde_json::Value) -> Result<serde_json::Value, StatusCode> {
        let inp: AssessInput = serde_json::from_value(v).unwrap();
        futures_block(api_assess(Json(inp))).map(|Json(j)| j).map_err(|(s, _)| s)
    }
    fn futures_block<F: std::future::Future>(f: F) -> F::Output {
        use std::task::{Context, Poll, Wake};
        struct Nop; impl Wake for Nop { fn wake(self: std::sync::Arc<Self>) {} }
        let w = std::sync::Arc::new(Nop).into();
        let mut cx = Context::from_waker(&w);
        let mut f = Box::pin(f);
        loop { if let Poll::Ready(v) = f.as_mut().poll(&mut cx) { return v; } }
    }
    #[test]
    fn synthetic_damage_detected() {
        let o = assess(serde_json::json!({"archetype":"rc_frame","stories":5,
            "temperature_c":25,"baseline_temperature_c":25,
            "synthetic":{"seed":42,"duration_s":60,"stiffness_loss_pct":25,"noise_pct":5}})).unwrap();
        assert_eq!(o["status"], "ok", "{o}");
        let drop = o["freq_drop_pct"].as_f64().unwrap();
        assert!((drop - 13.4).abs() < 4.0, "drop={drop}");
        assert!(["suspected_damage", "severe_suspected"].contains(&o["grade"].as_str().unwrap()));
    }
    #[test]
    fn synthetic_undamaged_no_alarm() {
        let o = assess(serde_json::json!({"archetype":"rc_frame","stories":5,
            "temperature_c":25,"baseline_temperature_c":25,
            "synthetic":{"seed":7,"duration_s":60,"stiffness_loss_pct":0,"noise_pct":5}})).unwrap();
        assert_eq!(o["status"], "ok", "{o}");
        assert!(o["freq_drop_pct"].as_f64().unwrap().abs() < 4.0, "{o}");
    }
    #[test]
    fn temperature_correction_removes_false_drop() {
        // +20C with archetype coeff -0.08%/C => raw f -1.6%, corrected ~0
        let o = assess(serde_json::json!({"archetype":"rc_frame","stories":5,
            "temperature_c":45,"baseline_temperature_c":25,
            "synthetic":{"seed":11,"duration_s":60,"stiffness_loss_pct":0,"noise_pct":5}})).unwrap();
        assert_eq!(o["status"], "ok", "{o}");
        assert!(o["freq_drop_pct"].as_f64().unwrap().abs() < 3.0, "{o}");
    }
    #[test]
    fn missing_baseline_cannot_judge_but_identifies() {
        let (roof, ground) = synth_pair(99, 100.0, 30.0, 2.0, 0.03, 5.0, 0.0, None);
        let o = assess(serde_json::json!({"sample_rate_hz":100,"roof_accel":roof,"ground_accel":ground})).unwrap();
        assert_eq!(o["status"], "cannot_judge");
        let f = o["current"]["freq_hz"].as_f64().unwrap();
        assert!((f - 2.0).abs() / 2.0 < 0.05, "f={f}");
    }
    #[test]
    fn flat_signal_cannot_judge() {
        let o = assess(serde_json::json!({"sample_rate_hz":100,
            "roof_accel": vec![0.0; 6000], "baseline_freq_hz": 2.0}));
        assert_eq!(o.unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}
