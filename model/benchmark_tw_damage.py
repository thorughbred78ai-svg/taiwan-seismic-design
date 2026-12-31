#!/usr/bin/env python3
"""Benchmark tw-seismic-damage-mit v0.1 (frozen weights, synthetic only).

External public benchmarks (IDEA/xBD images, DEEDS/ACI133 building-level
tables, Nepal DrivenData attributes) do not share this model's structured
component-observation feature interface, so they cannot directly validate
it; see docs/BENCHMARK-TW-DAMAGE.md. This suite therefore measures:
cross-seed generalisation, distribution-shift stress, calibration,
monotonicity probes, baselines and inference latency -- all on synthetic
data. None of this is real-world validation.
"""
import json, math, pathlib, random, time

HERE = pathlib.Path(__file__).resolve().parent
MODEL = json.loads((HERE / "tw-damage-model.json").read_text())
W, B, CLASSES = MODEL["weights"], MODEL["bias"], MODEL["classes"]

def gen(rng, pga_mean=0.20, age_hi=65, soft_p=0.18, short_p=0.12,
        latent_noise=0.42, obs_noise=1.0):
    comp = rng.choices(["beam", "column", "rc_wall", "brick_wall"],
                       [0.3, 0.3, 0.2, 0.2])[0]
    age = rng.uniform(2, age_hi)
    before2000 = 1.0 if (2026 - age) < 2000 else 0.0
    stories = rng.randint(1, 14)
    soft = 1.0 if rng.random() < soft_p else 0.0
    short = 1.0 if rng.random() < short_p else 0.0
    pga = min(0.65, max(0.02, rng.gauss(pga_mean, 0.13)))
    vuln = 0.55 * before2000 + 0.7 * soft + 0.55 * short + 0.012 * age + 0.03 * stories
    demand = 3.2 * pga + vuln + rng.gauss(0, 0.35 * obs_noise)
    crack = max(0.0, (demand - 0.55) * rng.uniform(1.2, 3.2) + rng.gauss(0, 0.25 * obs_noise))
    spall = max(0.0, min(80.0, (demand - 1.05) * rng.uniform(12, 30) + rng.gauss(0, 4 * obs_noise)))
    rebar = 1.0 if spall > rng.uniform(18, 38) else 0.0
    drift = max(0.0, (demand - 1.0) * rng.uniform(0.25, 0.8) + rng.gauss(0, 0.06 * obs_noise))
    tilt = max(0.0, (demand - 1.25) * rng.uniform(0.2, 0.7) + rng.gauss(0, 0.05 * obs_noise))
    x = [min(crack, 10) / 5, min(spall, 80) / 50, rebar, min(drift, 3) / 2,
         min(tilt, 3) / 2, 1.0 if comp == "column" else 0.0,
         1.0 if comp in ("rc_wall", "brick_wall") else 0.0,
         1.0 if comp == "brick_wall" else 0.0, age / 60, before2000,
         stories / 12, soft, pga / 0.6, short]
    latent = (0.85 * x[0] + 0.9 * x[1] + 0.85 * rebar + 1.15 * x[3] + 1.0 * x[4]
              + 0.45 * x[5] + 0.1 * x[6] - 0.25 * x[7] + 0.3 * before2000
              + 0.45 * soft + 0.35 * short + 0.35 * x[12]
              + rng.gauss(0, latent_noise))
    y = 0 if latent < 1.05 else (1 if latent < 2.05 else 2)
    return x, y

def predict(x):
    z = [B[c] + sum(W[c][j] * x[j] for j in range(len(x))) for c in range(3)]
    m = max(z); e = [math.exp(v - m) for v in z]; s = sum(e)
    return [v / s for v in e]

def metrics(data):
    conf = [[0] * 3 for _ in range(3)]
    logloss = brier = 0.0
    bins = [[0, 0] for _ in range(10)]  # count, correct by confidence bin
    for x, y in data:
        p = predict(x); pred = max(range(3), key=lambda c: p[c])
        conf[y][pred] += 1
        logloss -= math.log(max(p[y], 1e-12))
        brier += sum((p[c] - (1.0 if c == y else 0.0)) ** 2 for c in range(3))
        k = min(9, int(p[pred] * 10)); bins[k][0] += 1; bins[k][1] += pred == y
    n = len(data)
    acc = sum(conf[c][c] for c in range(3)) / n
    recalls, f1s = [], []
    for c in range(3):
        tp = conf[c][c]; fn = sum(conf[c]) - tp
        fp = sum(conf[r][c] for r in range(3)) - tp
        rec = tp / (tp + fn) if tp + fn else 0.0
        prec = tp / (tp + fp) if tp + fp else 0.0
        recalls.append(rec)
        f1s.append(2 * prec * rec / (prec + rec) if prec + rec else 0.0)
    ece = sum(cnt / n * abs(ok / cnt - (k + 0.5) / 10)
              for k, (cnt, ok) in enumerate(bins) if cnt)
    # safety-critical: danger misread as minor
    danger_as_minor = conf[2][0] / sum(conf[2]) if sum(conf[2]) else 0.0
    return {
        "n": n, "accuracy": round(acc, 4),
        "balanced_accuracy": round(sum(recalls) / 3, 4),
        "macro_f1": round(sum(f1s) / 3, 4),
        "per_class_recall": {CLASSES[c]: round(recalls[c], 4) for c in range(3)},
        "log_loss": round(logloss / n, 4), "brier": round(brier / n, 4),
        "ece_10bin": round(ece, 4),
        "danger_as_minor_rate": round(danger_as_minor, 4),
        "confusion_true_rows_pred_cols": conf,
    }

def baseline_accuracy(data, rule):
    return round(sum(rule(x) == y for x, y in data) / len(data), 4)

def main():
    out = {"model_id": MODEL["model_id"], "version": MODEL["version"],
           "warning": "Synthetic benchmark only; NOT real-world validation. "
                      "External real-world accuracy = cannot_judge."}
    # A. cross-seed generalisation (frozen weights, unseen synthetic seeds)
    per_seed, pooled = {}, []
    for seed in (1, 2, 3, 4, 5):
        rng = random.Random(seed)
        data = [gen(rng) for _ in range(4000)]
        pooled += data
        per_seed[str(seed)] = metrics(data)
    out["cross_seed"] = {"per_seed": per_seed, "pooled": metrics(pooled)}
    # B. distribution-shift stress
    scenarios = {
        "base_seed999": {},
        "high_pga_mean0.35": {"pga_mean": 0.35},
        "older_stock_age_hi85": {"age_hi": 85},
        "more_soft_short": {"soft_p": 0.40, "short_p": 0.30},
        "higher_noise": {"latent_noise": 0.80, "obs_noise": 1.8},
        "lower_noise": {"latent_noise": 0.20, "obs_noise": 0.5},
    }
    out["distribution_shift"] = {}
    for name, kw in scenarios.items():
        rng = random.Random(999)
        out["distribution_shift"][name] = metrics([gen(rng, **kw) for _ in range(4000)])
    # C. baselines on pooled cross-seed data
    out["baselines_pooled"] = {
        "majority_danger": baseline_accuracy(pooled, lambda x: 2),
        "crack_only_rule": baseline_accuracy(
            pooled, lambda x: 0 if x[0] < 0.1 else (1 if x[0] < 0.5 else 2)),
        "oracle_latent_rule_upper_bound": baseline_accuracy(pooled, lambda x:
            0 if (s := 0.85*x[0]+0.9*x[1]+0.85*x[2]+1.15*x[3]+1.0*x[4]
                  +0.45*x[5]+0.1*x[6]-0.25*x[7]+0.3*x[9]+0.45*x[11]
                  +0.35*x[13]+0.35*x[12]) < 1.05 else (1 if s < 2.05 else 2)),
        "model": out["cross_seed"]["pooled"]["accuracy"],
    }
    # D. monotonicity probes (column, age 40, 5 stories, PGA 0.25g)
    base = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0,
            40/60, 1.0, 5/12, 0.0, 0.25/0.6, 0.0]
    probes = {}
    for idx, name, grid in ((0, "crack_width_mm", [0, 0.5, 1, 2, 3, 5]),
                            (1, "spalling_pct", [0, 5, 10, 20, 40, 60]),
                            (3, "residual_drift_pct", [0, 0.2, 0.5, 1.0, 1.5, 2.0])):
        scale = (5, 50, 2)[(0, 1, 3).index(idx)]
        danger = []
        for v in grid:
            x = base[:]; x[idx] = v / scale
            danger.append(round(predict(x)[2], 4))
        probes[name] = {"grid": grid, "danger_prob": danger,
                        "monotonic_nondecreasing":
                            all(danger[i] <= danger[i+1] + 1e-9
                                for i in range(len(danger)-1))}
    out["monotonicity"] = probes
    # E. latency
    xs = [x for x, _ in pooled[:10000]]
    t0 = time.perf_counter()
    for x in xs:
        predict(x)
    dt = time.perf_counter() - t0
    out["latency"] = {"predictions": len(xs), "total_s": round(dt, 4),
                      "per_prediction_us": round(dt / len(xs) * 1e6, 2)}
    dest = HERE / "benchmark-results.json"
    dest.write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n")
    print(json.dumps({k: out[k] for k in
          ("cross_seed", "baselines_pooled", "latency")},
          ensure_ascii=False)[:2000])
    print("shift:", {k: v["accuracy"]
                     for k, v in out["distribution_shift"].items()})
    print("monotonic:", {k: v["monotonic_nondecreasing"]
                          for k, v in probes.items()})
    print("wrote", dest)

if __name__ == "__main__":
    main()
