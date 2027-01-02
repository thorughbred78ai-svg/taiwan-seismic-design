# Changelog

All notable changes to taiwan-seismic-design are documented here.
Format: Keep a Changelog; versioning: SemVer.

## [Unreleased]

- tw-building-frequency-mit v0.1.0: original MIT building fundamental-frequency identification (Welch PSD + roof/ground transfer function/coherence + AR cross-check, temperature-regression correction, delta-f and equivalent stiffness loss, quality-gated preliminary grade, cannot_judge without baseline or on clipping/drift/low quality) for Taiwan archetypes with reproducible synthetic generator; benchmark vs cited LANL/IASC-ASCE/Z24 facts (no external data bundled), synthetic MAPE ~1.2%, alarm >=92% at >=10% stiffness loss, 0% false alarm undamaged, external real-data accuracy cannot_judge. See docs/FREQUENCY.md, docs/BENCHMARK-FREQUENCY.md, model/benchmark_frequency.py.

- tw-structural-peer-review-mit v0.1.0: original MIT Taiwan structural peer-review (external review) screening for supertall/special structures using published Taipei/Kaohsiung thresholds (height 50 m, long span, deep excavation, liquefaction/fault, non-code system), document completeness and model-plausibility checks; screening only, not the statutory review or an approval, cannot_judge never means exempt. External benchmark: Taipei 101 / Ohtori 20-story / low-rise / threshold cases. See docs/PEER-REVIEW.md, docs/BENCHMARK-PEER-REVIEW.md.

- External benchmark validation for tw-active-control-mit: Spencer et al. (1998) AMD modal/AMD-ratio, Ohtori et al. (2004) 20-story modal (errors <=4%), SDOF harmonic analytic (<=2.3%); default LQR saturation/worsening disclosed, tuned gains improve all metrics; exact J-indices cannot_judge. See docs/BENCHMARK-ACTIVE-CONTROL.md, model/benchmark_active_control.py.

- tw-active-control-mit v0.1.0: original MIT active seismic control simulation for Taiwan archetypes (AMD/active brace/active tendon, LQR + velocity feedback, delay/saturation/power-loss passive fallback, synthetic Kanai-Tajimi site ground motion); simulation only, no hardware output, code compliance cannot_judge. See docs/ACTIVE-CONTROL.md.

- tw-seismic-damage-mit v0.1.0: original MIT rapid damage grading model trained only on synthetic Taiwan-archetype data (no NCREE/NTU data/photos/code/weights); structured observations -> minor/caution/danger probabilities, cannot_judge on missing observations, synthetic metrics not real-world validation. See docs/MODEL-CARD.md.

- OpenSees external-engine reference (not MIT, not bundled): licence/citation info, OpenSeesPy script export (modal/pushover/time-history shear building), result import with IDA fragility; cannot_judge until externally run. See docs/OPENSEES.md.

- Homepage entry card for recently added API features (synthetic editable example, bilingual, cannot_judge labelled).
- IDA lognormal fragility endpoint from caller-supplied collapse intensities (cannot_judge when insufficient).
- hh-spec-v2 unified-spec migration (docs/CI/checker; no behaviour change).

## Unreleased

## [0.1.3](https://github.com/thorughbred78ai-svg/taiwan-seismic-design/compare/v0.1.2...v0.1.3) - 2027-01-02

### Other

- sync Cargo.lock version
- add Zenodo DOI badge and citation
- hh-vpn-v1: VPN/private-network access rules in hh-spec-v5 (WireGuard mesh/Tailscale, tailnet ACL least privilege, no public exposure, VPN != authorization). 2026-12-31.
- hh-spec-v5 (hh-pii-v1): personal-data protection checklist, `scripts/check_pii.py` DLP scanner, checker `pii:*` + verify pii-scan gate; zero-trust API / rate-limit / cumulative-anomaly guidance. 2026-12-31 fleet revamp.

- Six-language UI fix (hh-i18n-v2): unified zh-TW/en/ja/ko/fr/de switcher translating visible UI text; untranslated proper nouns/upstream data may remain original or English, cannot_judge never means safe.

- docs: demo/screenshot/docs entry strengthening (DEMO guide, refreshed screenshot).
- hh-spec-v3: verification gate script, AI default qwen3.5:0.8b think:false, low-cost analysis/visual rules.
