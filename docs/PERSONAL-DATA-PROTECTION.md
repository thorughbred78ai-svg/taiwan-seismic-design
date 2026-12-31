# Personal data protection / 個資防護 (hh-pii-v1, hh-spec-v5)

Creator: HHHuang. License: MIT. Marker: `hh-pii-v1`.

Lesson (2026-12 MyData incident, public reporting): an authentication
bypass plus low-volume, long-duration API scraping exfiltrated household
data; source scans and penetration tests by single tools missed the flaw.
No single tool proves safety: defence in depth + anomaly detection +
`cannot_judge` honesty. This document is a revamp checklist, not a legal
opinion; personal-data handling still needs expert/legal final judgement
under Taiwan's Personal Data Protection Act and Cyber Security Management
Act.

## 1. Collect nothing by default / 預設不蒐集
- No accounts, telemetry, analytics or personal data unless the service
  purpose requires it; document any collection in `docs/PRIVACY.md`
  (data inventory: fields, purpose, source, retention, deletion).
- Data minimisation: field-level only; never bulk-export whole records
  when a status/aggregate answer suffices. Purpose limitation: data
  collected for one purpose is not reused for another without basis.
- Retention: shortest workable period, then delete; unknown retention =
  `cannot_judge`, never "kept forever by default".

## 2. Zero-trust API / API 零信任
- Every request authenticated AND authorised (deny by default);
  object-level authorisation checked per record (no BOLA/IDOR: changing
  an ID in the URL must not reach another person's data).
- Never trust client-supplied identity fields; identity comes from the
  verified token/session only. Short-lived tokens, rotation and
  revocation; service-to-service calls use mTLS or signed requests.
- Write/admin endpoints require keys from env files (mode 600), constant-
  time comparison, and fail closed (503 `cannot_judge`) when unconfigured
  — never fall back to open access. Bind `127.0.0.1` by default; external
  deployment requires TLS + authentication + operator authorisation.

## 3. Rate limit + low-and-slow anomaly / 限流與異常偵測
- Per-identity, per-IP and per-endpoint quotas; bulk/export endpoints get
  hard caps (page size, daily volume) regardless of identity.
- Cumulative-volume anomaly detection: low-rate scraping over days is
  the MyData pattern — alert on cumulative distinct-record access, not
  only per-minute bursts. Alerting must not log raw personal data.
- Kill switch: an endpoint or key can be disabled/rotated immediately
  without redeploying the whole service.

## 4. DLP at every egress / 出口防護
- Scan before anything leaves: logs, AI prompts (local or cloud),
  exports, error messages, screenshots, commits. Use the shared
  `ai-guardrails` redact/scan functions and `scripts/check_pii.py` in
  the verification gate; findings print file/line/type only, never the
  matched value.
- Mask personal data in UI and logs (show the minimum needed); never log
  raw IDs, phone numbers, tokens or request bodies containing them.
- Lookup without storing: where a check is needed, store/compare one-way
  hashes (breach.tw pattern), not plaintext identifiers.
- Encryption in transit (TLS) and at rest where data persists; keys in
  env files mode 600 / KeePass, never in repo, chat or logs.
- Confidential/personal/unknown-sensitivity material never escalates to
  cloud AI (hh-spec AI rule, unchanged).

## 5. Audit / 稽核
- Access audit trail with hash chain where records are accessed; audit
  entries carry actor/action/time/result, not the personal data itself.
- Verification gate (hh-spec-v3) extended: spec-check -> secret scan ->
  PII scan (`check_pii.py`) -> RustSec -> tests -> deploy check.
  Multi-tool scanning is mandatory in spirit: RustSec + secret/PII scan
  + SAST/penetration/AI code review complement each other; one clean
  scan never proves "no vulnerability" (`cannot_judge` otherwise).

## 6. Incident response / 事件應變
- On suspected leakage: disable the endpoint/key first, preserve audit
  logs, assess scope from cumulative-access records, rotate secrets,
  then notify per applicable law and operator decision. Do not publish
  affected identifiers. A demo/example must only use synthetic data,
  labelled as such.

## 7. Per-project revamp checklist / 每套改版檢查表
At each project's next revamp (migration window: checker WARN, no
flag-day rewrite), confirm or record an exception in
`docs/SPEC-EXCEPTIONS.md`:
- [ ] `docs/PRIVACY.md` data inventory current (or "collects nothing")
- [ ] Every endpoint: authn + object-level authz reviewed, deny default
- [ ] Rate limits + cumulative-volume alert + kill switch present
- [ ] Logs/UI/errors mask personal data; no raw PII in logs or commits
- [ ] AI/cloud/export egress passes redaction; confidential never out
- [ ] `scripts/check_pii.py` present and run in the verification gate
- [ ] Keys mode 600, rotation path documented, bind 127.0.0.1 default

## References (concept only; check licence before copying code)
- Still34/breach.tw (MIT): Taiwan breach lookup via one-way hashing.
- lumen-argus (MIT): DLP proxy scanning outbound AI requests.
- glastor-core/pii-veil (MIT): Rust PII/secret anonymiser.
- mizcausevic-dev/llm-redaction-gateway (MIT): egress redaction gateway.
- Excluded: DLP services that require sending the data to an external
  API for scanning — egressing personal data to check for leakage
  defeats the purpose for this suite.

## 繁體中文摘要
- 預設不蒐集個資；必要時於 PRIVACY.md 建資料清冊（欄位/目的/保留/刪除）。
- API 零信任：每請求驗證身分與物件層級授權、防 BOLA/IDOR、拒絕預設、
  短效 token 與輪替、服務間 mTLS/簽章、未設定金鑰 fail-closed。
- 限流加累積量異常偵測（防低速長期爬取，MyData 模式）、匯出上限、熔斷開關。
- 出口 DLP：log/AI/匯出/commit 前掃描遮蔽（ai-guardrails + check_pii.py），
  查詢用單向雜湊不存明文；機密/個資永不送雲端 AI。
- 多工具掃描互補（單一工具乾淨不代表安全，否則 cannot_judge）；
  事件先停用端點/金鑰、保全稽核、依法通報，不公開受影響識別資料。
- 每套於下次改版套用上方檢查表；遷移期 checker 僅 WARN，不強制全套重寫。

## VPN / private-network access (hh-vpn-v1)
- Network layer, not per-app code: do not embed a VPN in each project.
  Remote/private access uses a WireGuard-based mesh — the existing
  Tailscale deployment (client is BSD-3, not MIT) — or a self-hosted
  alternative (e.g. Headscale/NetBird) only after licence/maintenance
  review. Popular MIT VPN managers/wrappers are concept references only;
  check licence before copying any code.
- Services bind `127.0.0.1` by default. Never publicly expose admin or
  personal-data endpoints (no public port-forward, no `0.0.0.0` for
  private services); remote access goes through the tailnet with
  least-privilege ACLs scoped per device/user/port.
- VPN membership is not authorization: per-request authn + object-level
  authz, deny by default and rate limits still apply inside the VPN.
- Device approval required; MFA/SSO where available; keys expire,
  rotate and are revoked for lost devices; auth keys never enter repos
  or chat (env/file mode 600 only).
- Exit-node and subnet-router advertising are off by default and need
  explicit approval; check DNS-leak / kill-switch behaviour on clients.
- Audit connection metadata only (no raw personal data). If ACLs or
  device inventory cannot be verified, status is `cannot_judge`, never
  assumed safe. Phone/Termux uses the system VPN client only — no extra
  resident VPN process.
- 遠端存取走 WireGuard 類 mesh VPN（現有 Tailscale；或自架替代方案須先查
  授權），不把 VPN 嵌入各專案；服務預設綁 127.0.0.1、私人端點不公開，
  ACL 最小權限到裝置/使用者/port；VPN 內仍須每請求驗證與物件層級授權；
  裝置核准、金鑰過期輪替撤銷、exit node 預設關閉；ACL 未驗證 =
  `cannot_judge`，不假設安全。
