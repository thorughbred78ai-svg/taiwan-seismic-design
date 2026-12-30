# Architecture — Taiwan Seismic Design — Preliminary checks and school evaluation

## Overview
Public MIT service/tool (`taiwan-seismic-design`), bilingual zh-TW/English, local-first.

## Components
- Entry point and business logic in this repo (see README/SKILL/API docs).
- Shared crates (service-core, ogc-features, security-gateway, geotrust, tw-data-utils, ai-router/ai-guardrails/ai-judge-core) via taiwan-shared-crates where adopted; each package keeps only business logic.
- Socket activation / graceful bind (BIND_ADDR > PORT > default) where applicable; mimalloc where applicable.

## Data & safety
- Official/public data only; gaps labelled `cannot_judge`, never presented as safe/zero.
- No secrets in repo; local env files mode 600.

## Verification
- `cargo test`, clippy, RustSec `cargo audit` per revision; local Omarchy testing first.
