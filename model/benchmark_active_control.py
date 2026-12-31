#!/usr/bin/env python3
"""External benchmark validation for tw-active-control-mit (stdlib only).

Benchmarks (facts cited, no third-party code/data copied):
 A. Spencer, Dyke & Deoskar (1998) ASCE AMD benchmark, 3-story scale model:
    modes 5.81/17.68/28.53 Hz, damping 0.33/0.23/0.30 %, floor masses
    227 kg total evenly distributed, AMD moving mass 5.2 kg (1.7 % of
    309 kg total), time scale 1:5, mass scale 1:206. Kanai-Tajimi filter
    in the benchmark example: wg=37.3 rad/s, zg=0.3 (model scale).
 B. Ohtori et al. (2004) nonlinear benchmark, 20-story SAC building:
    first five frequencies 0.261/0.753/1.30/1.83/2.40 Hz, total seismic
    mass 1.11e4 t, Rayleigh damping anchored at 2 % in first two modes.
 C. Analytical SDOF harmonic base-excitation steady-state amplitude.

Our model is a linear shear building, so A/B validate the shear
approximation's modal ratios (stiffness calibrated to f1 only) and
control-direction behaviour, NOT the full 28-state / nonlinear
evaluation models. Exact benchmark J-indices need the original
evaluation matrices and El Centro/Hachinohe/Northridge/Kobe records,
which are not bundled (licence/availability): cannot_judge.
"""
import json, math, random, sys, urllib.request

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8898"

def api(payload):
    req = urllib.request.Request(BASE + "/api/active-control/simulate",
        data=json.dumps(payload).encode(),
        headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.load(r)

def shear_freqs(n, m_t, k_kn_m):
    # uniform fixed-free shear chain eigenvalues 2-2cos((2j-1)pi/(2n+1))
    return [math.sqrt(k_kn_m / m_t * (2 - 2 * math.cos((2 * j - 1) * math.pi / (2 * n + 1)))) / (2 * math.pi)
            for j in range(1, n + 1)]

def calibrate_k(n, m_t, f1):
    lam1 = 2 - 2 * math.cos(math.pi / (2 * n + 1))
    return m_t * (2 * math.pi * f1) ** 2 / lam1

def kt_motion(duration=30.0, dt=0.01, wg=7.46, zg=0.3, pga_g=0.3, seed=20261231):
    rnd = random.Random(seed); xf = vf = 0.0; ag = []
    for i in range(int(duration / dt)):
        t = i * dt
        env = min(t / 3.0, 1.0) * math.exp(-max(t - duration * 0.45, 0.0) / 8.0)
        w = rnd.gauss(0, 1) * env
        af = -2 * zg * wg * vf - wg * wg * xf + w
        vf += af * dt; xf += vf * dt
        ag.append(-(2 * zg * wg * vf + wg * wg * xf))
    peak = max(abs(x) for x in ag)
    return [x * pga_g * 9.80665 / peak for x in ag]

out = {"benchmark": "tw-active-control-mit external validation",
       "exact_benchmark_J_indices": "cannot_judge (evaluation matrices/records not bundled)"}

# --- A. Spencer AMD benchmark (prototype scale: f/5, mass x206) ---
f_bench = [5.81 / 5, 17.68 / 5, 28.53 / 5]
m_floor = 227 / 3 * 206 / 1000.0          # t per floor, prototype
amd_t = 5.2 * 206 / 1000.0
k = calibrate_k(3, m_floor, f_bench[0])
f_pred = shear_freqs(3, m_floor, k)
out["A_spencer_amd_modal"] = {
    "benchmark_freqs_hz_prototype": f_bench,
    "shear_model_freqs_hz": [round(x, 4) for x in f_pred],
    "freq_error_pct": [round(100 * (p - b) / b, 2) for p, b in zip(f_pred, f_bench)],
    "amd_mass_ratio_pct_of_total": round(100 * amd_t / (3 * m_floor + 77 * 206 / 1000 + amd_t), 2),
    "benchmark_amd_ratio_pct": 1.7}
ag = kt_motion()  # wg=37.3/5 prototype, zg=0.3 benchmark KT filter
stories = [{"mass_t": m_floor, "stiffness_kn_m": k, "height_m": 3.2}] * 3
for law, r_w in (("lqr", 1.0), ("lqr_tuned_r10", 10.0), ("velocity_feedback", 1.0)):
    r = api({"stories": stories, "damping_pct": 0.33, "actuator": "amd",
             "amd_mass_t": amd_t, "max_force_kn": 20.0,
             "control_law": "lqr" if law.startswith("lqr") else law,
             "r_weight": r_w,
             "ground_accel_ms2": ag, "ground_dt_s": 0.01})
    out[f"A_spencer_amd_{law}"] = {
        "reduction_pct": {kk: round(vv, 2) for kk, vv in r["reduction_pct"].items()},
        "peak_force_kn": round(r["controlled"]["peak_control_force_kn"], 3),
        "saturation_pct": round(r["controlled"]["actuator_saturation_pct"], 2),
        "peak_stroke_m": round(r["controlled"]["peak_amd_stroke_m"], 4),
        "uncontrolled_note": "passive AMD spring-damper included"}

# --- B. Ohtori 20-story modal ratios ---
f20 = [0.261, 0.753, 1.30, 1.83, 2.40]
m20 = 1.11e4 / 20
k20 = calibrate_k(20, m20, f20[0])
fp20 = shear_freqs(20, m20, k20)[:5]
out["B_ohtori_20story_modal"] = {
    "benchmark_freqs_hz": f20,
    "shear_model_freqs_hz": [round(x, 4) for x in fp20],
    "freq_error_pct": [round(100 * (p - b) / b, 2) for p, b in zip(fp20, f20)],
    "total_mass_t": 1.11e4}
ag20 = kt_motion(wg=10.0, zg=0.55, pga_g=0.33)
for tag, r_w in (("default_r1", 1.0), ("tuned_r100", 100.0)):
    r = api({"stories": [{"mass_t": m20, "stiffness_kn_m": k20, "height_m": 80.77 / 20}] * 20,
             "damping_pct": 2.0, "actuator": "amd", "amd_mass_t": 0.02 * 1.11e4,
             "max_force_kn": 5000.0, "control_law": "lqr", "r_weight": r_w,
             "ground_accel_ms2": ag20, "ground_dt_s": 0.01})
    out[f"B_ohtori_20story_lqr_{tag}"] = {
        "reduction_pct": {kk: round(vv, 2) for kk, vv in r["reduction_pct"].items()},
        "peak_force_kn": round(r["controlled"]["peak_control_force_kn"], 1),
        "saturation_pct": round(r["controlled"]["actuator_saturation_pct"], 2),
        "note": "synthetic KT motion, not benchmark records; direction check only"}

# --- C. Analytical SDOF harmonic steady state ---
# Code Rayleigh: alpha=zeta*wa, beta=zeta/wa, wa=2pi/0.2 for n=1.
# Effective modal zeta = zeta_in*(wa/w + w/wa)/2; choose zeta_in for 5%.
w = 2 * math.pi; wa = 2 * math.pi / 0.2
zeta_in = 0.05 * 2 / (wa / w + w / wa)
cases = []
for ratio in (0.5, 1.0, 2.0):
    om = ratio * w; A = 1.0
    agc = [A * math.sin(om * i * 0.01) * min(i * 0.01 / 15.0, 1.0) ** 2 for i in range(6000)]  # ramp suppresses transient
    r = api({"stories": [{"mass_t": 100.0, "stiffness_kn_m": 100.0 * w * w, "height_m": 3.2}],
             "damping_pct": zeta_in * 100, "actuator": "active_brace",
             "control_law": "none", "max_force_kn": 1.0,
             "ground_accel_ms2": agc, "ground_dt_s": 0.01})
    analytic = A / math.sqrt((w * w - om * om) ** 2 + (2 * 0.05 * w * om) ** 2)
    sim = r["uncontrolled_passive_only"]["peak_roof_displacement_m"]
    cases.append({"omega_ratio": ratio, "analytic_m": round(analytic, 6),
                  "simulated_peak_m": round(sim, 6),
                  "error_pct": round(100 * (sim - analytic) / analytic, 3)})
out["C_sdof_harmonic_analytic"] = {"effective_zeta": 0.05, "cases": cases}

print(json.dumps(out, indent=2, ensure_ascii=False))
