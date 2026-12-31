# OpenSees 外部引擎引用 / OpenSees External-Engine Reference

Creator: HHHuang · 本專案 MIT / This project is MIT

## 授權與智慧財產權（最重要）/ Licence & IP (read first)

- **OpenSees 不是 MIT 授權。** 本專案（MIT）**未打包、未複製、未散布** OpenSees 的程式碼、執行檔、範例或文件文字；本模組程式碼為原創，僅做學術引用、產生使用者參數的輸入腳本、彙整使用者貼回的結果。
- OpenSees 條款（加州大學校董會 University of California Regents）大致為：教育／研究／非營利機構非商業使用；其他單位僅供內部使用；**將其納入產品作商業散布須另向加州大學取得授權**。實際條款以官方網站最新公告為準：<https://opensees.berkeley.edu/>（原始碼庫 <https://github.com/OpenSees/OpenSees>）。本說明非法律意見；授權狀態不明時標示 `cannot_judge`，請先確認再使用。
- 使用者須自行以合法管道取得 OpenSees／OpenSeesPy 並遵守其條款；產生的腳本僅供該使用者在其授權範圍內執行，不得把 OpenSees 本體併入本 MIT 專案再散布。
- 地震歷時紀錄（ground motion）未內建、未散布，須由使用者自行合法取得並輸入。

- **OpenSees is NOT MIT-licensed.** This MIT project does **not** bundle, copy, or redistribute OpenSees code, binaries, examples, or documentation text. The code here is original: academic citation, input-script generation from caller parameters, and summarising caller-pasted results.
- The UC Regents terms broadly allow educational/research/non-profit noncommercial use and internal use by other entities; **commercial redistribution requires a separate UC licence**. Verify current terms at <https://opensees.berkeley.edu/>. This is not legal advice; unclear licence status is `cannot_judge`.
- Obtain OpenSees/OpenSeesPy lawfully yourself and comply with its terms. No ground-motion records are bundled; supply your own lawfully obtained records.

## 學術引用規範 / Academic citation

使用本功能產出之分析，報告／論文應引用：

> McKenna, F., Fenves, G. L., Scott, M. H., & Jeremic, B. (2000). *Open System for Earthquake Engineering Simulation (OpenSees)*. Pacific Earthquake Engineering Research Center, University of California, Berkeley. https://opensees.berkeley.edu/

並註明：使用之 OpenSees 版本、模型假設（剪力建築集中質量、零長度樓層彈簧）、輸入參數來源、是否經實驗／商用軟體交叉驗證。未註明者真實性為 `cannot_judge`。

Cite the above, and state the OpenSees version used, model assumptions (lumped-mass shear building, zero-length story springs), input provenance, and any experimental/commercial cross-validation. Unstated items are `cannot_judge`.

## 台灣學術使用脈絡 / Taiwan academic context

台灣學術使用以耐震研究為主：國家地震工程研究中心複合實驗（以 OpenSees 建非線性數值子結構、OpenFresco 連接實體子結構）、RC 構架耐震補強與火害後耐震能力、RC 構架含填充磚牆倒塌風險等。業界正式設計使用較少；OpenSees **無國際認證**，驗證來自學術論文、benchmark 與實驗比對。任何結果須經執業技師依台灣最新規範最終判斷並簽證，不得作設計合格或行政處分唯一依據。

Taiwan academic use centres on seismic research (NCREE hybrid testing, RC retrofitting and post-fire seismic capacity, masonry-infill collapse risk). Formal industry design use is uncommon; OpenSees has **no international certification** — validation comes from papers, benchmarks, and experimental comparison. Licensed-engineer sign-off under current Taiwan codes is required.

## 功能 / Endpoints（8898）

| 方法 | 路徑 | 說明 |
|---|---|---|
| GET | `/api/opensees/info` | 授權／引用／台灣學術脈絡／端點說明 |
| POST | `/api/opensees/export` | 由樓層參數產生 OpenSeesPy 腳本（modal／pushover／time_history），**本服務不執行**，結果 `cannot_judge` |
| POST | `/api/opensees/import` | 貼回外部執行結果彙整；≥3 個 IDA 倒塌強度時併做脆弱度擬合；真實性 `cannot_judge` |

輸入單位：`weight_kn`（kN）、`height_m`（累積樓層高程，須遞增）、`stiffness_kn_m`（kN/m）、`yield_shear_kn`（選填，缺＝彈性彈簧）、`damping_pct`、`hardening_ratio`、`target_drift_ratio`（pushover）、`dt_s`＋`accel_g[]`（time_history，使用者自備地震紀錄，上限 20000 點）。樓層 1–60；參數不合法回 422 `cannot_judge`，不猜測補值。

執行方式（使用者本機、合法授權環境）：

```bash
curl -s -X POST http://127.0.0.1:8898/api/opensees/export -H 'content-type: application/json' \
  -d '{"analysis":"modal","stories":[{"weight_kn":1000,"height_m":3,"stiffness_kn_m":10000,"yield_shear_kn":800},{"weight_kn":1000,"height_m":6,"stiffness_kn_m":10000}]}'
# 將回傳 script 存為 opensees_shear_building.py 後，於自備 OpenSeesPy 環境執行：
python3 opensees_shear_building.py
```

## 限制 / Limitations

- 剪力建築簡化模型（集中質量、樓層彈簧、Steel01 雙線性），非完整有限元素模型；未含梁柱接頭、剪力破壞、扭轉、土壤互制、隔震／消能元件。
- time_history 阻尼為質量比例簡化（註明於腳本）；pushover 載重型式為重量×高度比例。
- 未實際執行前模擬結果為 `cannot_judge`，不代表安全或合格；匯入結果真實性與模型正確性亦為 `cannot_judge`。
- Simplified shear-building model only; mass-proportional damping simplification in time history; results before an actual external run — and the authenticity of imported results — are `cannot_judge`, never safe or compliant.
