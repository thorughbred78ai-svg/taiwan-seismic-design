#!/usr/bin/env python3
"""External benchmark for tw-structural-peer-review-mit.

Cases use only widely published factual parameters (no copied models/data):
- Taipei 101: 508 m, 101 stories, tuned mass damper (public facts).
- Ohtori et al. (2004) 20-story SAC benchmark building (~80 m class).
- Low-rise RC school archetype (synthetic, negative control).
- Long-span RC (16 m) and deep excavation (9 m) threshold cases from the
  published Taipei special-structure review principles.
Usage: benchmark_peer_review.py [base_url]  (default http://127.0.0.1:8898)
"""
import json, sys, urllib.request

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8898"
FULL_DOCS = {k: True for k in ["structural_report","geotech_report","drawings","analysis_model",
             "wind_report","foundation_design","construction_sequence","independent_check"]}
CASES = [
    ("taipei_101", {"stories":101,"height_m":508,"structural_system":"steel","isolation_or_damping":True,
                    "period_s":6.7,"docs":FULL_DOCS}, "likely_required"),
    ("ohtori_20story", {"stories":20,"height_m":80,"structural_system":"steel","period_s":3.83,"docs":FULL_DOCS}, "likely_required"),
    ("low_rise_school", {"stories":4,"height_m":14,"structural_system":"rc","max_span_m":8,
                         "excavation_depth_m":3,"period_s":0.4,"docs":FULL_DOCS}, "no_trigger_found"),
    ("long_span_rc_16m", {"stories":3,"height_m":12,"structural_system":"rc","max_span_m":16,"docs":FULL_DOCS}, "likely_required"),
    ("deep_excavation_9m", {"stories":10,"height_m":35,"structural_system":"rc","excavation_depth_m":9,"docs":FULL_DOCS}, "likely_required"),
    ("transfer_only", {"stories":12,"height_m":42,"structural_system":"rc","transfer_structure":True,"docs":FULL_DOCS}, "review_attention"),
]
results = []
for name, payload, expected in CASES:
    req = urllib.request.Request(BASE + "/api/peer-review/assess",
        data=json.dumps(payload).encode(), headers={"content-type": "application/json"})
    with urllib.request.urlopen(req, timeout=10) as r:
        v = json.loads(r.read())
    ok = v["screening"] == expected
    results.append({"case": name, "expected": expected, "got": v["screening"], "pass": ok,
                    "triggers": [t["code"] for t in v["triggers"]]})
    print(name, expected, v["screening"], "PASS" if ok else "FAIL")
print(json.dumps({"passed": sum(r["pass"] for r in results), "total": len(results), "results": results}, ensure_ascii=False))
sys.exit(0 if all(r["pass"] for r in results) else 1)
