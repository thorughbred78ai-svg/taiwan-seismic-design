#!/usr/bin/env python3
"""Benchmark for tw-building-frequency-mit v0.1.0 (hh-benchmark-v1).

Independent pure-stdlib synthetic generator (SDOF + Kanai-Tajimi ground,
different parameters/code path from the Rust synthetic generator) driving the
public HTTP API. External benchmarks (LANL 3-storey frame, IASC-ASCE, Z24)
are used only as cited facts / analytic stiffness-loss patterns; no external
dataset is downloaded, copied or bundled, and real-world accuracy remains
cannot_judge. Synthetic != real-world validation.

Usage: timeout 600 python3 model/benchmark_frequency.py [base_url]
Writes model/benchmark-frequency-results.json
"""
import json, math, random, sys, urllib.request, urllib.error

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8898"
FS, DUR = 100.0, 60.0

def api(payload):
    req = urllib.request.Request(BASE + "/api/frequency/assess",
        data=json.dumps(payload).encode(), headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as e:
        return e.code, json.load(e)

def synth(seed, f0, zeta=0.03, noise_pct=5.0, drift=0.0, clip=None):
    """Independent SDOF pair generator (ambient KT ground, wg=3Hz)."""
    rng = random.Random(seed)
    n, dt = int(FS * DUR), 1.0 / FS
    wg, zg = 2 * math.pi * 3.0, 0.4
    w = 2 * math.pi * f0
    xf = vf = x = v = 0.0
    roof, ground = [], []
    for _ in range(n):
        af = -2 * zg * wg * vf - wg * wg * xf + rng.gauss(0, 1) * wg * 2.2
        vf += af * dt; xf += vf * dt
        ag = -(2 * zg * wg * vf + wg * wg * xf) * 0.04
        a_rel = -2 * zeta * w * v - w * w * x - ag
        v += a_rel * dt; x += v * dt
        ground.append(ag); roof.append(ag + a_rel)
    rms = math.sqrt(sum(y * y for y in roof) / n) or 1e-12
    for i in range(n):
        roof[i] += rng.gauss(0, 1) * rms * noise_pct / 100.0 + drift * rms * (i / n - 0.5)
        if clip:
            roof[i] = max(-clip * rms, min(clip * rms, roof[i]))
    return roof, ground

def assess_pair(seed, f_base, f_cur, noise=5.0, dtemp=0.0, coeff=None,
                drift=0.0, clip=None, archetype="rc_frame", stories=5):
    broof, bground = synth(seed + 500000, f_base, noise_pct=noise)
    roof, ground = synth(seed, f_cur, noise_pct=noise, drift=drift, clip=clip)
    payload = {"sample_rate_hz": FS, "roof_accel": roof, "ground_accel": ground,
               "baseline_roof_accel": broof, "baseline_ground_accel": bground,
               "temperature_c": 25.0 + dtemp, "baseline_temperature_c": 25.0,
               "archetype": archetype, "stories": stories}
    if coeff is not None:
        payload["temp_coeff_pct_per_c"] = coeff
    return api(payload)[1]

def jacobi_eigvals(a):
    """Eigenvalues of a small symmetric matrix (cyclic Jacobi)."""
    n = len(a); a = [row[:] for row in a]
    for _ in range(100):
        off = math.sqrt(sum(a[i][j] ** 2 for i in range(n) for j in range(n) if i != j))
        if off < 1e-12: break
        for p in range(n):
            for q in range(p + 1, n):
                if abs(a[p][q]) < 1e-15: continue
                theta = 0.5 * math.atan2(2 * a[p][q], a[q][q] - a[p][p])
                c, s = math.cos(theta), math.sin(theta)
                for k in range(n):
                    akp, akq = a[k][p], a[k][q]
                    a[k][p] = c * akp - s * akq; a[k][q] = s * akp + c * akq
                for k in range(n):
                    apk, aqk = a[p][k], a[q][k]
                    a[p][k] = c * apk - s * aqk; a[q][k] = s * apk + c * aqk
    return sorted(a[i][i] for i in range(n))

def shear_f1_ratio(story_loss_pct):
    """f1 ratio of a uniform shear chain with per-story stiffness losses."""
    def f1(losses):
        n = len(losses); k = [1.0 - l / 100.0 for l in losses]
        a = [[0.0] * n for _ in range(n)]
        for i in range(n):
            a[i][i] = k[i] + (k[i + 1] if i + 1 < n else 0.0)
            if i + 1 < n: a[i][i + 1] = a[i + 1][i] = -k[i + 1]
        return math.sqrt(jacobi_eigvals(a)[0])
    return f1(story_loss_pct) / f1([0.0] * len(story_loss_pct))

def auc(pos, neg):
    wins = sum(1.0 if p > q else 0.5 if p == q else 0.0 for p in pos for q in neg)
    return wins / (len(pos) * len(neg)) if pos and neg else None

def main():
    results = {"model_id": "tw-building-frequency-mit", "model_version": "0.1.0",
               "base_url": BASE, "fs_hz": FS, "duration_s": DUR,
               "note": "synthetic benchmark; external real-data accuracy cannot_judge"}

    # A. Identification error vs known frequency (no baseline -> identified f)
    errs, errs_noise = [], []
    for f_true in (0.8, 1.5, 2.4, 4.0, 6.0):
        for seed in (1, 2, 3):
            for noise, bucket in ((5.0, errs), (30.0, errs_noise)):
                roof, ground = synth(seed * 100 + int(f_true * 10), f_true, noise_pct=noise)
                _, o = api({"sample_rate_hz": FS, "roof_accel": roof, "ground_accel": ground})
                f = o["current"]["freq_hz"]
                bucket.append(abs(f - f_true) / f_true * 100.0)
    results["identification"] = {
        "n": len(errs), "mape_pct_noise5": sum(errs) / len(errs), "max_err_pct_noise5": max(errs),
        "mape_pct_noise30": sum(errs_noise) / len(errs_noise), "max_err_pct_noise30": max(errs_noise)}

    # B. Damage detection: stiffness loss levels, random temperature delta
    rng = random.Random(20261231)
    levels = {}
    probs_pos, probs_neg = [], []
    for loss in (0.0, 5.0, 10.0, 20.0, 35.0):
        alarms, monitors, cannot, drops = 0, 0, 0, []
        for trial in range(12):
            dtemp = rng.uniform(-8, 8)
            f_cur = 2.4 * math.sqrt(1 - loss / 100.0) * (1 - 0.08 / 100.0 * dtemp)
            o = assess_pair(10000 + int(loss) * 100 + trial, 2.4, f_cur, dtemp=dtemp)
            if o.get("status") != "ok":
                cannot += 1; continue
            drops.append(o["freq_drop_pct"])
            if o["grade"] in ("suspected_damage", "severe_suspected"): alarms += 1
            if o["grade"] == "monitor": monitors += 1
            (probs_neg if loss == 0 else probs_pos).append(o["damage_probability"])
        levels[str(loss)] = {"n": 12, "alarm_rate": alarms / 12, "monitor_rate": monitors / 12,
                             "cannot_judge_rate": cannot / 12,
                             "mean_drop_pct": sum(drops) / len(drops) if drops else None,
                             "true_drop_pct": (1 - math.sqrt(1 - loss / 100.0)) * 100.0}
    results["damage_detection"] = {"levels_stiffness_loss_pct": levels,
                                   "auc_damage_probability_loss_gt0_vs_0": auc(probs_pos, probs_neg)}

    # C. Temperature interference: +20C, no damage; corrected vs uncorrected,
    #    and coefficient mismatch (true coeff half / double the archetype value)
    temp = {}
    for label, true_coeff, send_coeff in (
            ("matched_corrected", -0.08, None), ("uncorrected", -0.08, 0.0),
            ("true_half", -0.04, None), ("true_double", -0.16, None)):
        drops = []
        for trial in range(6):
            f_cur = 2.4 * (1 + true_coeff / 100.0 * 20.0)
            o = assess_pair(20000 + trial, 2.4, f_cur, dtemp=20.0, coeff=send_coeff)
            if o.get("status") == "ok": drops.append(o["freq_drop_pct"])
        temp[label] = {"mean_apparent_drop_pct": sum(drops) / len(drops) if drops else None, "n_ok": len(drops)}
    results["temperature_plus20c_no_damage"] = temp

    # D. Sensor faults / harsh noise -> cannot_judge or error growth
    faults = {}
    for label, kw in (("noise100", {"noise": 100.0}), ("drift5rms", {"drift": 5.0}),
                      ("clip0.8rms", {"clip": 0.8}), ("clean", {})):
        cannot, errs_f = 0, []
        for trial in range(6):
            o = assess_pair(30000 + trial, 2.4, 2.4 * math.sqrt(0.8), **kw)
            if o.get("status") != "ok": cannot += 1
            else: errs_f.append(abs(o["freq_drop_pct"] - (1 - math.sqrt(0.8)) * 100.0))
        faults[label] = {"cannot_judge_rate": cannot / 6,
                         "mean_drop_err_pct_when_judged": sum(errs_f) / len(errs_f) if errs_f else None}
    results["sensor_faults_loss20"] = faults

    # E. External-pattern analytic checks (facts/patterns only, no ext. data):
    # LANL 3-storey: one/two columns of a storey at 87.5% stiffness reduction
    #   -> storey loss 21.9% / 43.8% (Figueiredo et al. 2009, LA-14393).
    # IASC-ASCE 4-storey pattern I (braces removed, EW story losses approx
    #   54/21/60/16% as reported in secondary literature; Johnson et al. 2004).
    ext = {}
    for label, losses in (("lanl_like_1col_storey1", [21.9, 0, 0]),
                          ("lanl_like_2col_storey1", [43.8, 0, 0]),
                          ("iasc_asce_like_patternI_ew", [54.17, 20.65, 59.87, 15.62])):
        ratio = shear_f1_ratio(losses)
        analytic_drop = (1 - ratio) * 100.0
        o = assess_pair(40000 + len(losses), 2.4, 2.4 * ratio,
                        archetype="rc_frame", stories=len(losses) + 1)
        ext[label] = {"story_loss_pct": losses, "analytic_f1_drop_pct": analytic_drop,
                      "api_drop_pct": o.get("freq_drop_pct"), "api_grade": o.get("grade"),
                      "note": "analytic shear-chain approximation of cited pattern; not external data"}
    results["external_pattern_analytic"] = ext
    results["external_real_data"] = {
        "lanl_3storey": "cannot_judge (dataset not bundled/licensed for redistribution here)",
        "iasc_asce": "cannot_judge (task-group data terms; pattern used analytically only)",
        "z24_bridge": "cannot_judge (temperature-frequency facts cited; data not bundled)",
        "quakes": "cannot_judge (no verifiable public benchmark dataset found in 2026-12-31 search)"}

    with open("model/benchmark-frequency-results.json", "w") as fh:
        json.dump(results, fh, indent=2, ensure_ascii=False)
    print(json.dumps(results, indent=2, ensure_ascii=False))

if __name__ == "__main__":
    main()
