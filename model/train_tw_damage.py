#!/usr/bin/env python3
"""Train tw-seismic-damage-mit v0.1 — original MIT model, synthetic data only.

No real damage photos, no NCREE/NTU data, code, weights or labels are used.
Synthetic Taiwan building archetypes (RC frame, brick infill, soft story,
pre-2000 code era, short column) generate structured component observations;
a latent-damage rule + noise assigns grades minor/caution/danger. A multinomial
logistic regression (pure stdlib, deterministic) is fitted and exported as JSON.
Synthetic holdout metrics do NOT validate real-world accuracy.
"""
import json, math, random, pathlib

FEATURES = [
    "crack_width_mm_norm", "spalling_pct_norm", "rebar_exposed",
    "residual_drift_pct_norm", "tilt_deg_norm", "component_column",
    "component_wall", "brick_wall", "age_years_norm", "built_before_2000",
    "stories_norm", "soft_story", "pga_g_norm", "short_column",
]
CLASSES = ["minor", "caution", "danger"]

def gen(rng):
    comp = rng.choices(["beam", "column", "rc_wall", "brick_wall"], [0.3, 0.3, 0.2, 0.2])[0]
    age = rng.uniform(2, 65)
    before2000 = 1.0 if (2026 - age) < 2000 else 0.0
    stories = rng.randint(1, 14)
    soft = 1.0 if rng.random() < 0.18 else 0.0
    short = 1.0 if rng.random() < 0.12 else 0.0
    pga = min(0.65, max(0.02, rng.gauss(0.20, 0.13)))
    # latent demand/capacity -> observable damage
    vuln = 0.55 * before2000 + 0.7 * soft + 0.55 * short + 0.012 * age + 0.03 * stories
    demand = 3.2 * pga + vuln + rng.gauss(0, 0.35)
    crack = max(0.0, (demand - 0.55) * rng.uniform(1.2, 3.2) + rng.gauss(0, 0.25))
    spall = max(0.0, min(80.0, (demand - 1.05) * rng.uniform(12, 30) + rng.gauss(0, 4)))
    rebar = 1.0 if spall > rng.uniform(18, 38) else 0.0
    drift = max(0.0, (demand - 1.0) * rng.uniform(0.25, 0.8) + rng.gauss(0, 0.06))
    tilt = max(0.0, (demand - 1.25) * rng.uniform(0.2, 0.7) + rng.gauss(0, 0.05))
    x = [min(crack, 10) / 5, min(spall, 80) / 50, rebar, min(drift, 3) / 2,
         min(tilt, 3) / 2, 1.0 if comp == "column" else 0.0,
         1.0 if comp in ("rc_wall", "brick_wall") else 0.0,
         1.0 if comp == "brick_wall" else 0.0, age / 60, before2000,
         stories / 12, soft, pga / 0.6, short]
    latent = (0.85 * x[0] + 0.9 * x[1] + 0.85 * rebar + 1.15 * x[3] + 1.0 * x[4]
              + 0.45 * x[5] + 0.1 * x[6] - 0.25 * x[7] + 0.3 * before2000
              + 0.45 * soft + 0.35 * short + 0.35 * x[12] + rng.gauss(0, 0.42))
    y = 0 if latent < 1.05 else (1 if latent < 2.05 else 2)
    return x, y

def softmax(z):
    m = max(z); e = [math.exp(v - m) for v in z]; s = sum(e)
    return [v / s for v in e]

def main():
    rng = random.Random(20261231)
    data = [gen(rng) for _ in range(8000)]
    train, hold = data[:6400], data[6400:]
    nf, nc = len(FEATURES), 3
    W = [[0.0] * nf for _ in range(nc)]; b = [0.0] * nc
    lr, l2, epochs = 0.35, 1e-4, 60
    for ep in range(epochs):
        rng.shuffle(train)
        for x, y in train:
            p = softmax([b[c] + sum(W[c][j] * x[j] for j in range(nf)) for c in range(nc)])
            for c in range(nc):
                g = p[c] - (1.0 if c == y else 0.0)
                b[c] -= lr * g
                for j in range(nf):
                    W[c][j] -= lr * (g * x[j] + l2 * W[c][j])
    def metrics(ds):
        conf = [[0] * 3 for _ in range(3)]; correct = 0
        for x, y in ds:
            p = softmax([b[c] + sum(W[c][j] * x[j] for j in range(nf)) for c in range(nc)])
            pred = max(range(3), key=lambda c: p[c])
            conf[y][pred] += 1; correct += pred == y
        return correct / len(ds), conf
    tr_acc, _ = metrics(train); ho_acc, conf = metrics(hold)
    dist = [sum(1 for _, y in data if y == c) for c in range(3)]
    model = {
        "model_id": "tw-seismic-damage-mit", "version": "0.1.0",
        "license": "MIT", "creator": "HHHuang",
        "task": "structured component-observation rapid damage grading (minor/caution/danger)",
        "provenance": "Original synthetic data only (seed 20261231, 8000 samples). No real photos, no NCREE/NTU data, code, weights or labels.",
        "taiwan_archetypes": ["RC frame", "brick infill wall", "soft story", "short column", "built before 2000 code era"],
        "features": FEATURES, "classes": CLASSES,
        "weights": [[round(v, 6) for v in row] for row in W],
        "bias": [round(v, 6) for v in b],
        "training": {"algorithm": "multinomial logistic regression, pure stdlib gradient descent",
                     "samples": 8000, "train": 6400, "holdout": 1600, "epochs": epochs,
                     "class_distribution": dict(zip(CLASSES, dist))},
        "synthetic_metrics": {"train_accuracy": round(tr_acc, 4), "holdout_accuracy": round(ho_acc, 4),
                              "holdout_confusion_true_rows_pred_cols": conf,
                              "warning": "Synthetic holdout only; NOT real-world validation."},
        "limits": ["cannot_judge when key observations missing; never means safe",
                   "not a red/yellow-tag determination; licensed engineer final judgment required",
                   "no photo inference in v0.1; structured observations only"],
    }
    out = pathlib.Path(__file__).with_name("tw-damage-model.json")
    out.write_text(json.dumps(model, ensure_ascii=False, indent=1) + "\n")
    print(json.dumps(model["synthetic_metrics"], ensure_ascii=False))
    print("class_distribution", dist, "wrote", out)

if __name__ == "__main__":
    main()
