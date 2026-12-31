# taiwan-seismic-design — hh-spec-v2 compliance

Unified spec v2 (international-first; hh-spec is only a mapping, not a new rulebook).
Canonical: taiwan-shared-crates `docs/UNIFIED-SPEC.md`. Checker: `scripts/check_unified_spec.py`.
Migration window: v1 markers accepted; new v2 items warn before they fail, so repos
migrate at their next revision instead of all on one day. Exceptions, if any, must be
written in `docs/SPEC-EXCEPTIONS.md`; silence = a miss.

| Area | International rule | This repo |
|---|---|---|
| Supply chain | OpenSSF Scorecard | `.github/workflows/scorecard.yml` |
| Provenance | SLSA (on release) | release workflow / manual signed release |
| SBOM / licence | SPDX | `.github/workflows/sbom.yml` (spdx-json), MIT |
| Geo | OGC | `conformance_claimed: false` until an official validator passes; not certified |
| Accessibility | WCAG 2.2 AA | target documented; not a conformance claim |
| Versioning | SemVer + Keep a Changelog | `CHANGELOG.md` |
| AI governance | Taiwan Executive Yuan generative-AI guidelines (2023-08-31) | human final judgment; confidential data never sent to cloud AI |

## Evidence and limits
Evidence labels: observed / satellite / model / registry / statistics / mixed / cannot_judge.
`cannot_judge` never means safe, good, or zero. Coverage gaps are labelled, not faked.

## AI and load guard
Local-first (Ollama qwen); confidence < 0.80 or complex tasks may escalate to cloud only
when a key is configured, otherwise `cannot_judge`. Confidential/personal data never
escalates. High risk requires human confirmation. Start/stop gates only this service,
never the shared Ollama daemon. CPU >=85C: downshift model/parallelism, cloud off.
CPU >=90C: defer local inference, no cloud escalation. Unreadable load/temp = cannot_judge.

## Offline
Offline behaviour and any CDN use must be documented in README; core pages should work
offline where feasible. Deploy flow: build (low parallelism, pause >=85C) -> restart ->
`scripts/deploy_check.py` (binary freshness + health/version + temp <90C) -> real screenshot
(never fabricated).

## hh-spec-v3 adoption (2026-12-31)
- Verification gate: `scripts/verify_project.py` (spec/secret/RustSec, optional cargo test + deploy_check; sequential, CPU guard 85/90C).
- AI default: local `qwen3.5:0.8b`, `think:false`, concurrency 1; cloud only confidence <0.80/complex, confidential never escalates.
- Analysis/visual: evidence-labelled collector outputs; MapLibre/PMTiles in place, inline SVG/canvas, no CDN/heavy deps; deck.gl/Cesium only if proven need.

## hh-spec-v5 personal data protection (hh-pii-v1)
- Adopted 2026-12-31 fleet revamp: `docs/PERSONAL-DATA-PROTECTION.md`, `scripts/check_pii.py`, checker `pii:*` items, verify gate pii-scan step.
- Zero-trust API, rate limit + cumulative anomaly detection, DLP egress scan/redact, data inventory in `docs/PRIVACY.md`; unknown = `cannot_judge`. See PERSONAL-DATA-PROTECTION.md for the full checklist and honest limits.
- VPN/private-network access (hh-vpn-v1): WireGuard mesh/Tailscale, tailnet ACL least privilege, no public exposure, VPN != authorization; see docs/PERSONAL-DATA-PROTECTION.md.
