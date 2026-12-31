# 外審篩選模型外部 Benchmark / External Benchmark — tw-structural-peer-review-mit

依 hh-benchmark-v1：以外部公開案例事實參數驗證篩選邏輯，未複製任何模型、圖說或法規全文。

## 案例與結果（2026-12-31，隔離埠實測 6/6 PASS）

| 案例 | 公開參數 | 預期 | 結果 |
|---|---|---|---|
| Taipei 101 | 508 m、101 層、調諧質量阻尼器（公開事實） | likely_required | PASS（height_ge_50m＋isolation_damping） |
| Ohtori et al. (2004) 20 層 SAC benchmark | 20 層、約 80 m 級距、T1≈3.83 s | likely_required | PASS（height_ge_50m） |
| 低層 RC 校舍（合成負對照） | 4 層、14 m、跨度 8 m、開挖 3 m | no_trigger_found | PASS |
| RC 大跨度 | 3 層、跨度 16 m（台北原則 RC ≥15 m） | likely_required | PASS（long_span） |
| 深開挖 | 10 層、開挖 9 m（台北原則 ≥9 m） | likely_required | PASS（deep_excavation） |
| 僅轉換結構 | 12 層、42 m、轉換結構 | review_attention | PASS（非法定觸發，僅關注） |

重現：`python3 model/benchmark_peer_review.py http://127.0.0.1:8898`（timeout 內建，結果 JSON 見 `model/benchmark-peer-results.json`）。

## 限制 / Limits

- 驗證的是**篩選邏輯**對公開門檻與高樓案例的一致性，不是審查品質、設計安全性或主管機關認定。
- 各縣市特殊結構委託審查原則門檻不同（台北/高雄為例）；實際適用以建照所在地最新原則與主管機關認定為準，`cannot_judge`。
- Taipei 101 實際外審紀錄、審查意見與設計文件未公開取得，未宣稱與其審查結果對照；Ohtori 案例高度為級距近似。
- Benchmark 通過 ≠ 認證/核准/技師簽證。
