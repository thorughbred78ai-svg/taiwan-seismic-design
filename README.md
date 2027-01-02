# Taiwan Seismic Design — Preliminary checks and school evaluation

[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.25893592.svg)](https://doi.org/10.5281/zenodo.25893592)

Part of the Taiwan disaster-resilience & civic-tech open-data suite (earthquake preparedness). See [Taiwan Disaster Resilience & Civic Tech Open Data](https://thorughbred78ai-svg.github.io/resilience.html). `cannot_judge` never means safe.

![Demo](docs/demo.gif)

## Docker (one command)

```bash
docker run --rm -p 127.0.0.1:8898:8898 ghcr.io/thorughbred78ai-svg/taiwan-seismic-design:latest
# then open http://127.0.0.1:8898/
```

Or build locally: `docker compose up --build`. The container binds
`0.0.0.0:8898` internally; the example publishes on loopback only.
This service has no login by default — do not expose it to the public
internet without a reverse proxy / access control. Docker 一鍵啟動如上；
預設僅綁本機，對外暴露前請加存取控制。


> **Pain point:** Seismic preliminary design needs Taiwan-specific spectra. This covers seismic force, response spectra, school-building evaluation and 17 regulation categories.

[English](#english) | [繁體中文](#zh-tw)

**One-line install:** `git clone https://github.com/thorughbred78ai-svg/taiwan-seismic-design && cd taiwan-seismic-design && cargo run --release → http://127.0.0.1:8898`

![Screenshot](docs/screenshot.png)

## Use cases / When to use

- Run preliminary seismic force and response-spectrum checks with Taiwan parameters.
- Evaluate school buildings and screen structural peer-review triggers.
- Produce printable calculation reports and JSON API results for review.

Not for: Preliminary screening only, not a substitute for licensed structural design or official review; synthetic-model accuracy on real buildings is cannot_judge.

## Architecture

![Taiwan Seismic Design architecture: site and zone tables for 327 districts plus building inputs feed a Rust calculation engine for base shear, response spectra, modal analysis, SDOF and pushover, with school-building evaluation and code search, outputting a bilingual web UI, JSON API and printable calculation report.](docs/architecture.png)

<details>
<summary>Architecture diagram source (Mermaid)</summary>

```mermaid
flowchart LR
  SITE[Site / zone tables: 327 districts] --> ENGINE[Rust calculation engine]
  INPUT[Building inputs] --> ENGINE
  ENGINE --> SCHOOL[School evaluation]
  ENGINE --> OUT[Web UI + JSON API + PDF report]
```

</details>


**Ecosystem:** [Taiwan GIS AI](https://github.com/thorughbred78ai-svg/taiwan-gis-ai) · [Gov Data MCP](https://github.com/thorughbred78ai-svg/taiwan-gov-data-mcp) · [Showcase](https://thorughbred78ai-svg.github.io/)

---

<a id="zh-tw"></a>

# 台灣耐震設計與校舍評估平台（taiwan-seismic-design）

**Taiwan Seismic Design & School Building Evaluation Platform**

創作者：**HHHuang**。MIT OR Apache-2.0 雙授權（程式碼）。

[繁體中文](#繁體中文) | [English](#english)

## 繁體中文

整合耐震設計（地震力/反應譜/多振態/歷時/Pushover）、學校校舍耐震初評/詳評與補強、台灣耐震相關規範關鍵字查詢的 Rust axum 單一服務，含網頁介面與 JSON API。Repo 名稱保留 `taiwan-seismic-design` 以維持既有連結。

## 規範來源與版次

- 內政部《建築物耐震設計規範及解說》：111 年 6 月 14 日台內營字第 1110810765 號令修正（111 年 10 月 1 日生效），113 年 3 月 1 日台內國字第 1130801422 號令部分修正（現行版）。
- 震區係數表 2-1、近斷層表 2-3、工址放大表 2-4、反應譜表 2-5、臺北盆地表 2-6(c)/2-7 依國土管理署公布之第二章圖表（1110620 版）逐筆查證收錄。
- 公式條號：V 式(2-1)~(2-3)、工址放大 2.5 節、週期經驗公式 2.6 節式(2-7)~(2-9)、用途係數 2.8 節、αy/Ra/Fu 2.9 節式(2-10)~(2-12)、中小度/最大考量地震 2.10 節、豎向分配 2.11 節式(2-14)(2-15)、阻尼修正表 3-1（3.2 節）、結構系統韌性容量表 1-3。
- 規範條文著作權屬主管機關；本套件僅實作計算方法與參數查表，設計應依最新公告規範原文。

## 功能

- 工址：表 2-1 **全國 327 鄉鎮市區全收錄**（20 縣市，含鄰近斷層標示 168 區；臺北市/新北市依 2.7 節臺北盆地三微分區，一般震區里別表 2-6(b) 未收錄請自訂係數），縣市→區二級選單＋關鍵字搜尋。
- 近斷層：表 2-3-1~2-3-4 共 13 組斷層係數收錄，`POST /api/near-fault` 依距離 r 線性內插（尾段分組 main/alt 依對應鄉鎮市區列別選用）。
- 進階分析（剪力建築模型，參考國外 MIT 套件作法，公式為學界標準方法）：
  - 多振態反應譜分析 `POST /api/modal`：Jacobi 特徵值、參與係數/有效振態質量、CQC（Der Kiureghian）或 SRSS 疊加、層間位移角、層剪力、傾覆力矩分佈。參考 Pynite（MIT）modal 介面、Linear-Structural-Dynamics（程式碼 MIT）剪力建築 modal RSA、structdyn（MIT）RSA。
  - SDOF 歷時分析 `POST /api/sdof`：Newmark 平均加速度法，輸入地震波（g）或內建衰減正弦/半正弦脈衝，峰值與歷時序列。
  - 簡化 Pushover `POST /api/pushover`：雙線性層彈簧、一階振態載重型式、降伏順序、容量譜（Sa-Sd）與等位移需求/延性估計（非 ATC-40/FEMA 440 性能點程序）。
- 地盤分類 Fa/Fv 線性內插、阻尼修正 BS/B1、設計/最大考量反應譜圖（canvas）。
- 基本振動週期經驗公式與 1.4 倍上限提醒；結構系統 R（表 1-3 常用系統＋自訂）、用途係數 I、αy。
- VD、V*（中小度）、VM（最大考量）三者取大，標示控制者；Ft 與豎向分配表、層剪力。
- 計算過程逐項標註條號；列印/匯出 PDF 計算書。
- API：`GET /api/zones`、`POST /api/spectrum`、`POST /api/base-shear`、`POST /api/near-fault`、`POST /api/modal`、`POST /api/sdof`、`POST /api/pushover`、`GET /api/health`。

## 執行

```bash
cargo build --release
./target/release/taiwan-seismic-design   # http://127.0.0.1:8898
```

systemd socket activation 範例在 `systemd/`（閒置 600 秒自動停，`IDLE_TIMEOUT_SECS=0` 停用閒置退出）。

API 範例：

```bash
curl -X POST http://127.0.0.1:8898/api/base-shear -H 'content-type: application/json' -d '{
  "ssd":0.5,"s1d":0.3,"ssm":0.8,"s1m":0.4,"site":2,"hn":21,"material":"rc",
  "r":4.8,"importance":1.0,"alpha_y":1.5,"weight":6000,
  "floors":[{"name":"1F","weight":1000,"height":3.5},{"name":"RF","weight":1000,"height":21}]}'
```

## 驗證

`cargo test` 含 6 案例：桃園區第一類地盤手算、參考計算例（Fu=2.236、VD=0.157W、V*=0.117W、VM=0.162W）、2 層等質量等勁度多振態手算（T1=1.017s、T2=0.388s、有效質量比 94.7%）、SDOF 零輸入/共振、Pushover 降伏順序、327 區資料完整性。

## 限制與免責

- 本工具為**初步設計/教學參考**，計算結果須經執業技師依最新規範、工址地質調查與結構分析簽證確認，不得作為行政處分或施工唯一依據。
- 未含：臺北盆地里別微分區判定（表 2-6(a)）與臺北/新北一般震區里別表 2-6(b)、規範第三章動力分析之基底剪力縮放/意外扭矩等檢核（多振態功能為力學計算，未含規範縮放）、隔震（第九章）、消能（第十章）、既有建築評估（第八章）、非結構構材（第四章）、雜項工作物（第五章）、土壤液化與基礎設計。Pushover 為簡化估計，非性能點規範程序。
- 靜力分析適用範圍依 2.1 節（高度未達 50m 或未達 15 層之規則性建築物等）；不規則/高層建築應採動力分析。

## 學校耐震評估模組 / 規範查詢 / 雙語（2026-12-25）

- **初評** `POST /api/school/prelim`：Is=E×Q（q1–q6 對稱性/軟弱層/裂縫鏽蝕/變形/平面耐震性/短柱，依國教署106年初評作業規範/NCREE 查值）；Is<80 確有疑慮優先詳評、80–100 有疑慮、≥100 尚無疑慮。
- **詳評** `POST /api/school/detail`：CDR=容量PGA/(475年需求PGA×I)，≥1合格、<1補強或拆建、<0.5高震損風險優先，補強目標CDR≥1；材料試驗數量（鑽心每層A≤600至少3、A>600加(A-600)/400進位；氯離子每層至少1；中性化同鑽心；保護層/鋼筋探測梁柱各至少3處）；補強工法比較（擴柱/翼牆/剪力牆/鋼斜撐/碳纖維/隔減震，六層以下一般校舍不宜隔減震）；經費概估（單價使用者輸入現行值，108年原則≤4,000元/m²）。
- **規範關鍵字查詢** `GET /api/code-search?q=`：97條摘要，涵蓋台灣已公布耐震相關規範17類（中英關鍵字、主管機關/版次/條號），摘要非全文，著作權歸主管機關：
  1. 建築物耐震設計規範及解說（內政部國土管理署，113/3/1部分修正，含監察院114/12/18近斷層糾正警示）
  2. 建築技術規則建築構造編（內政部，112/5/10修正）
  3. 建築物混凝土結構設計規範（內政部，112/8/10修正，第十八章耐震）
  4. 鋼構造建築物鋼結構設計技術規範（內政部，版次待主管機關確認，草案未頒布警示）
  5. 鋼骨鋼筋混凝土構造設計規範與解說 SRC（內政部，100年版）
  6. 隔震/消能/非結構構材/雜項工作物（耐震規範第4/5/9/10章，無獨立規範）
  7. 公路橋梁耐震設計規範（交通部，108/1/14）
  8. 鐵路橋梁耐震設計規範（交通部，110年三版）
  9. 校舍初步評估作業規範（教育部國教署，106/5/10）
  10. 校舍詳細評估作業規範（教育部國教署，修正至108/7/17）
  11. 公有建築物耐震能力評估及補強方案（內政部，106/12/28）
  12. 都市危險及老舊建築物加速重建條例＋結構安全性能評估辦法（內政部，危險度R分級）
  13. 都市更新條例耐震條文（內政部，113/11/13修正）
  14. 建築物公共安全檢查簽證及申報辦法耐震申報（內政部，111/12/28修正）
  15. 水利建造物檢查及安全評估技術規範—蓄水與引水篇（經濟部水利署，MCE/DBE/OBE分級；無獨立壩體耐震設計規範）
  16. 港灣構造物設計基準（交通部運研所研訂，現行有效版次待確認）
  17. 輸配電設備裝置規則（經濟部能源署，106/10/24修正；無獨立電力設施耐震設計規範）
- **UI/UX**：分頁（基本設計/進階分析/學校評估/規範查詢）、範例一鍵載入、欄位 tooltip、結果卡片、響應式。
- **國際化**：繁體中文/English 即時切換（全介面：表單/下拉選項/tooltip/結果步驟/進階與學校結果/規範查詢來源欄位/API 錯誤訊息均雙語；鄉鎮市區與斷層官方中文名稱保留），偏好存 localStorage。切換時自動重算並重繪已顯示結果。
- 學校評估結論與補強設計須經專業技師簽證；本工具為初步參考。

## Telegram 查詢與推播範例

[`telegram/`](telegram/) 提供標準函式庫 Python Bot 範例：`/zone`、`/code`、`/example` 指令查詢、`/status` 狀態查詢與訂閱變更推播（snapshot 去重）。token 只走環境變數、chat id 白名單，詳見 [telegram/README.md](telegram/README.md)。

---

## English

Creator: **HHHuang**. MIT License (code).

A single Rust axum service integrating seismic design (seismic forces / response spectra / modal analysis / time history / pushover), preliminary and detailed seismic evaluation and retrofit of school buildings, and keyword search over Taiwan's seismic codes, with a web interface and a JSON API. The repository name remains `taiwan-seismic-design` to preserve existing links.

### Code Sources and Editions

- Ministry of the Interior, *Seismic Design Specifications and Commentary for Buildings* (建築物耐震設計規範及解說): amended by Order Tai-Nei-Ying No. 1110810765 of 14 June 2022 (effective 1 October 2022), and partially amended by Order Tai-Nei-Guo No. 1130801422 of 1 March 2024 (current edition).
- Seismic zone coefficients (Table 2-1), near-fault coefficients (Table 2-3), site amplification (Table 2-4), response spectra (Table 2-5), and Taipei Basin tables 2-6(c)/2-7 were transcribed and verified entry by entry from the Chapter 2 tables published by the National Land Management Agency (1110620 edition).
- Formula references: V, Eqs. (2-1)–(2-3); site amplification, §2.5; empirical period formulas, §2.6, Eqs. (2-7)–(2-9); importance factor, §2.8; αy/Ra/Fu, §2.9, Eqs. (2-10)–(2-12); moderate and maximum considered earthquakes, §2.10; vertical distribution, §2.11, Eqs. (2-14)(2-15); damping modification, Table 3-1 (§3.2); structural-system ductility capacity, Table 1-3.
- Copyright in the code text belongs to the competent authority; this package implements only the calculation methods and parameter lookups. Design must follow the latest officially promulgated code text.

### Features

- Sites: Table 2-1 **covers all 327 townships/districts nationwide** (20 counties/cities, including near-fault flags for 168 districts; Taipei City / New Taipei City use the three Taipei Basin micro-zones of §2.7, and the general-zone village table 2-6(b) is not included — enter custom coefficients instead), with a county/city → district two-level menu plus keyword search.
- Near-fault: 13 fault coefficient sets from Tables 2-3-1 to 2-3-4; `POST /api/near-fault` interpolates linearly by distance r (the tail segment, main/alt, is selected by the corresponding township/district row).
- Advanced analysis (shear-building model; approaches referenced from overseas MIT packages, formulas are standard academic methods):
  - Multi-mode response-spectrum analysis `POST /api/modal`: Jacobi eigenvalues, participation factors / effective modal mass, CQC (Der Kiureghian) or SRSS combination, inter-story drift ratios, story shears, and overturning-moment distribution. References: Pynite (MIT) modal interface, Linear-Structural-Dynamics (MIT code) shear-building modal RSA, structdyn (MIT) RSA.
  - SDOF time-history analysis `POST /api/sdof`: Newmark average-acceleration method; input ground motion (g) or built-in decaying-sine / half-sine pulse; peaks and time-history series.
  - Simplified pushover `POST /api/pushover`: bilinear story springs, first-mode load pattern, yield sequence, capacity spectrum (Sa–Sd) and equal-displacement demand/ductility estimates (not the ATC-40/FEMA 440 performance-point procedure).
- Site-class Fa/Fv linear interpolation, damping modification BS/B1, design / maximum-considered response-spectrum chart (canvas).
- Empirical fundamental-period formulas with the 1.4× upper-bound reminder; structural-system R (common systems from Table 1-3 plus custom), importance factor I, αy.
- VD, V* (moderate earthquake), and VM (maximum considered earthquake): the largest governs and is identified; Ft and vertical-distribution table, story shears.
- Every calculation step is annotated with its code clause; print / export the calculation report as PDF.
- API: `GET /api/zones`, `POST /api/spectrum`, `POST /api/base-shear`, `POST /api/near-fault`, `POST /api/modal`, `POST /api/sdof`, `POST /api/pushover`, `GET /api/health`.

### Running

```bash
cargo build --release
./target/release/taiwan-seismic-design   # http://127.0.0.1:8898
```

A systemd socket-activation example is in `systemd/` (stops automatically after 600 s idle; `IDLE_TIMEOUT_SECS=0` disables idle exit).

API example:

```bash
curl -X POST http://127.0.0.1:8898/api/base-shear -H 'content-type: application/json' -d '{
  "ssd":0.5,"s1d":0.3,"ssm":0.8,"s1m":0.4,"site":2,"hn":21,"material":"rc",
  "r":4.8,"importance":1.0,"alpha_y":1.5,"weight":6000,
  "floors":[{"name":"1F","weight":1000,"height":3.5},{"name":"RF","weight":1000,"height":21}]}'
```

### Verification

`cargo test` includes 6 cases: hand calculation for a Taoyuan District Class I site; a reference worked example (Fu=2.236, VD=0.157W, V*=0.117W, VM=0.162W); hand calculation of a 2-story equal-mass, equal-stiffness modal analysis (T1=1.017s, T2=0.388s, effective mass ratio 94.7%); SDOF zero-input / resonance; pushover yield sequence; and integrity of the 327-district dataset.

### Limitations and Disclaimer

- This tool is for **preliminary design / teaching reference**. Results must be confirmed and certified by a licensed professional engineer in accordance with the latest codes, site geological investigation, and structural analysis, and must not be the sole basis for administrative action or construction.
- Not included: Taipei Basin village micro-zone determination (Table 2-6(a)) and the Taipei/New Taipei general-zone village table 2-6(b); Chapter 3 dynamic-analysis checks such as base-shear scaling and accidental torsion (the modal feature is a mechanics calculation without code scaling); seismic isolation (Chapter 9); energy dissipation (Chapter 10); evaluation of existing buildings (Chapter 8); nonstructural components (Chapter 4); miscellaneous structures (Chapter 5); soil liquefaction and foundation design. The pushover is a simplified estimate, not a code performance-point procedure.
- The scope of static analysis follows §2.1 (regular buildings under 50 m in height or under 15 stories, etc.); irregular / high-rise buildings should use dynamic analysis.

### School Seismic Evaluation Module / Code Search / Bilingual UI (2026-12-25)

- **Preliminary evaluation** `POST /api/school/prelim`: Is=E×Q (q1–q6: symmetry / weak story / cracking and corrosion / deformation / plan seismic performance / short columns, values per the K-12 Education Administration's 2017 preliminary-evaluation procedure / NCREE); Is<80: definite concern, detailed evaluation first; 80–100: concern; ≥100: no concern for now.
- **Detailed evaluation** `POST /api/school/detail`: CDR = capacity PGA / (475-year demand PGA × I); ≥1 passes, <1 requires retrofit or demolition/reconstruction, <0.5 is high seismic-damage risk and takes priority; retrofit target CDR≥1. Material-testing quantities (core samples: at least 3 per floor for A≤600, plus (A−600)/400 rounded up for A>600; chloride ions: at least 1 per floor; carbonation: same as core samples; cover / rebar scanning: at least 3 locations each for beams and columns). Retrofit-method comparison (column jacketing / wing walls / shear walls / steel bracing / carbon fiber / isolation and energy dissipation; isolation/dissipation is generally not recommended for ordinary school buildings of six stories or fewer). Cost estimate (unit prices entered by the user at current values; the 2019 principle was ≤ NT$4,000/m²).
- **Code keyword search** `GET /api/code-search?q=`: 97 summaries covering 17 categories of published Taiwan seismic-related codes (Chinese/English keywords, competent authority / edition / clause numbers); summaries are not the full text, and copyright belongs to the competent authorities:
  1. Seismic Design Specifications and Commentary for Buildings (National Land Management Agency, MOI; partially amended 2024-03-01; includes the Control Yuan's 2025-12-18 near-fault correction warning)
  2. Building Technical Regulations, Building Structures Chapter (MOI; amended 2023-05-10)
  3. Design Specifications for Concrete Structures of Buildings (MOI; amended 2023-08-10; Chapter 18, seismic)
  4. Technical Specifications for Steel Structure Design of Steel Buildings (MOI; edition to be confirmed by the competent authority; warning that the draft has not been promulgated)
  5. Design Specifications and Commentary for Steel Reinforced Concrete Structures, SRC (MOI; 2011 edition)
  6. Seismic isolation / energy dissipation / nonstructural components / miscellaneous structures (Chapters 4/5/9/10 of the seismic specifications; no standalone code)
  7. Seismic Design Specifications for Highway Bridges (Ministry of Transportation and Communications, MOTC; 2019-01-14)
  8. Seismic Design Specifications for Railway Bridges (MOTC; 2021, third edition)
  9. Preliminary Evaluation Procedure for School Buildings (K-12 Education Administration, Ministry of Education; 2017-05-10)
  10. Detailed Evaluation Procedure for School Buildings (K-12 Education Administration, MOE; amended through 2019-07-17)
  11. Seismic Capacity Evaluation and Retrofit Program for Public Buildings (MOI; 2017-12-28)
  12. Statute for Expediting Reconstruction of Urban Unsafe and Old Buildings + Structural Safety Performance Evaluation Regulations (MOI; risk grade R)
  13. Seismic provisions of the Urban Renewal Act (MOI; amended 2024-11-13)
  14. Seismic reporting under the Regulations for Building Public Safety Inspection Certification and Reporting (MOI; amended 2022-12-28)
  15. Technical Specifications for Inspection and Safety Evaluation of Water Conservancy Structures — Storage and Diversion (Water Resources Agency, Ministry of Economic Affairs; MCE/DBE/OBE grading; no standalone dam seismic design code)
  16. Design Standards for Harbor Structures (Institute of Transportation, MOTC; current effective edition to be confirmed)
  17. Regulations for the Installation of Transmission and Distribution Equipment (Energy Administration, MOEA; amended 2017-10-24; no standalone seismic design code for power facilities)
- **UI/UX**: tabs (basic design / advanced analysis / school evaluation / code search), one-click example loading, field tooltips, result cards, responsive layout.
- **Internationalization**: instant Traditional Chinese / English switching (full interface: forms / dropdown options / tooltips / result steps / advanced and school results / code-search source fields / API error messages are all bilingual; official Chinese names of townships/districts and faults are retained), with the preference stored in localStorage. Switching automatically recalculates and redraws displayed results.
- School evaluation conclusions and retrofit design must be certified by a professional engineer; this tool is a preliminary reference.

## Telegram query & push example

[`telegram/`](telegram/) contains a standard-library Python bot example: `/zone`, `/code`, `/example` queries, `/status`, plus subscription change pushes (snapshot de-duplication). Token via environment only, chat-ID allow-list; see [telegram/README.md](telegram/README.md).

<!-- related-projects -->
## 相關專案 / Related projects

- 台灣水資源開放系列入口 / Taiwan Water Open Series portal: https://github.com/thorughbred78ai-svg/taiwan-water-open-series
- 全部公開專案 / All public projects: https://github.com/thorughbred78ai-svg?tab=repositories
- 創作者 / Creator: HHHuang（MIT License）


## AI Agent / Skill / MCP

AI Agent 使用說明見 [SKILL.md](SKILL.md)（用途、觸發時機、端點表、curl 範例、限制與安全）；完整 API 說明見 [docs/API.md](docs/API.md)；MCP 調用方式（本 repo 未內建 MCP server，以 HTTP 呼叫或通用 wrapper 映射）見 [mcp/README.md](mcp/README.md)。服務本機位址 `http://127.0.0.1:8898`，呼叫前先 `curl http://127.0.0.1:8898/api/health`。

For AI agents: see [SKILL.md](SKILL.md), [docs/API.md](docs/API.md), and [mcp/README.md](mcp/README.md) (no built-in MCP server; call the local HTTP API at `http://127.0.0.1:8898` or map it with a generic wrapper).

## Bind address / 綁定位址

By default the server binds `127.0.0.1` on its default port. Set `PORT` to change the port, or `BIND_ADDR=host:port` to override the full bind address (e.g. `BIND_ADDR=127.0.0.1:9000`). If the address is already in use, the program prints an error and exits non-zero. Binding a non-loopback address exposes the service to your network — do so only intentionally.

預設綁定 `127.0.0.1` 與預設埠。可用 `PORT` 改埠，或以 `BIND_ADDR=host:port` 覆寫完整綁定位址（例如 `BIND_ADDR=127.0.0.1:9000`）。位址已被占用時，程式會印出錯誤並以非零狀態退出。綁定非 loopback 位址會將服務暴露於網路，請僅在有意為之時使用。

---

## Offline behaviour / 離線行為

- 繁體中文：核心計算與內嵌資料皆在本機執行，不抓取上游即時資料，斷網可正常使用；結果僅依使用者輸入與內嵌參數，仍須專業覆核。
- English: Core computation and embedded data run locally with no upstream realtime fetch, so it works offline; results depend only on user input and embedded parameters and still need professional review.

## 日夜主題／六語／本機 AI（批次 B）/ Theme, six languages, local AI

- Primer+Linear 日間／夜間切換（hh-theme-v1，附加 CSS/JS，不改原操作；地圖圖磚/canvas/狀態色維持原色，深色非全頁）。
- 六語 UI（繁中/English/日本語/한국어/Français/Deutsch，`?lang=ja|ko|fr|de`）：部分翻譯，僅主要文案，未譯處維持繁中/英文並於 UI 標示。
- 本機 AI：摘要/分類/問答/異常偵測/報告草稿，Ollama qwen 優先、信心<0.80或複雜才升級雲端（機密永不升級、無雲端金鑰 cannot_judge、高風險人工確認、負載與 90°C 溫度降載/延後、啟停閘門）。詳見 [docs/AI.md](docs/AI.md)。
- 證據：`GET /api/evidence`，未記錄逐筆來源為 cannot_judge，不代表安全。
- 離線行為見上方離線小節；主題/六語/AI 卡為本機附加資源，AI 推論需本機 Ollama，雲端升級需操作者自備金鑰（mode 600，勿入 repo）。
- 截圖缺口：`docs/screenshot.png` 為改版前畫面（未含日夜切換與 AI 卡），待實機重拍，未偽造新圖。

## Demo / 示範

- [Demo guide / 示範文件](docs/DEMO.md) — local trial, screenshot, honest hosted-demo status. 本機試用、截圖與託管 demo 誠實狀態。

## OpenSees 外部引擎引用 / OpenSees external-engine reference

OpenSees 非 MIT OR Apache-2.0 雙授權，本專案未打包/複製/散布其程式碼；僅提供學術引用說明、由樓層參數產生 OpenSeesPy 腳本供使用者以合法取得之環境外部執行、及結果匯入彙整（未執行/真實性皆 `cannot_judge`）。授權、智慧財產權與學術引用規範見 [docs/OPENSEES.md](docs/OPENSEES.md)。

OpenSees is not MIT-licensed and is not bundled, copied, or redistributed here; this project only cites it academically, generates an OpenSeesPy script from caller parameters for external execution in a lawfully obtained environment, and summarises pasted-back results (`cannot_judge` until run / for authenticity). See [docs/OPENSEES.md](docs/OPENSEES.md).

## 台灣震損速評 MIT 模型 / Taiwan seismic damage MIT model

原創 `tw-active-control-mit` v0.1.0（MIT）：台灣建物原型（RC 學校/住宅、醫院、鋼構辦公）主動控制耐震**模擬**——AMD 主動質量阻尼器/主動斜撐/主動鋼腱、LQR 與速度回饋、致動器延遲/力飽和/AMD 行程限制/斷電被動後備、台北盆地/西部平原/東部岩盤合成場址地震動，輸出受控前後層間位移角/屋頂位移/樓層加速度/控制力與減震率。未使用國震中心/台大資料或權重，未打包 OpenSees；僅模擬、不控制真實致動器，非台灣耐震規範設計，規範符合性 `cannot_judge`，須技師最終判斷。API `POST /api/active-control/simulate`、`GET /api/active-control/info`，詳見 [docs/ACTIVE-CONTROL.md](docs/ACTIVE-CONTROL.md)。

原創 `tw-structural-peer-review-mit` v0.1.0（MIT）：超高層/特殊結構**外審觸發篩選**（台北/高雄原則公開門檻：高度50m、大跨度、深開挖、液化/斷層、非規範系統）＋送審文件完整度與模型合理性檢核；非委託審查本身、不核准設計，是否須外審由主管機關認定，`cannot_judge` 不代表免外審或安全。API `POST /api/peer-review/assess`、`GET /api/peer-review/info`，詳見 [docs/PEER-REVIEW.md](docs/PEER-REVIEW.md)。


原創 `tw-seismic-damage-mit` v0.1.0（MIT）：以台灣建物原型（RC 構架/磚牆/軟弱層/短柱/2000 年前老屋）之**原創合成資料**訓練多類別邏輯迴歸，由結構化構件觀測（裂縫/剝落/鋼筋外露/殘餘位移/傾斜等）輸出輕微/注意/危險機率。未使用國震中心/台大資料、照片、程式或權重；合成 holdout 指標非真實世界驗證，非紅黃單判定，缺觀測 `cannot_judge` 不代表安全，須技師最終判斷。訓練腳本 `model/train_tw_damage.py`、權重 `model/tw-damage-model.json`、模型卡 [docs/MODEL-CARD.md](docs/MODEL-CARD.md)，API `POST /api/tw-damage/assess`、`GET /api/tw-damage/model`。

Original MIT model trained only on synthetic Taiwan-archetype data; no NCREE/NTU data, photos, code or weights. Synthetic metrics are not real-world validation; not a red/yellow-tag determination.

## 台灣建築基本頻率辨識 MIT 模型 / Taiwan building-frequency MIT model

原創 `tw-building-frequency-mit` v0.1.0（MIT）：由地震監測（地面）與建築物監測（屋頂/樓層）加速度歷時，以 Welch PSD 峰值拾取＋屋頂/地面傳遞函數（相干性加權）＋AR 譜交叉核對辨識基本頻率，溫度/環境校正（基線歷史回歸優先）後與基線比較，輸出 Δf/f、等效勁度損失 `1-(f_after/f_before)^2`、信賴區間/品質指標與初步分級；缺基線或品質差（削波/漂移/低相干）回 `cannot_judge` 不代表安全。台灣建物原型（RC 構架/磚填充/軟弱層/校舍/鋼構）合成範例產生器（種子可重現）。未使用國震中心/台大/他人資料或權重；benchmark 外部驗證引用 LANL 三層框架/IASC-ASCE/Z24 事實參數（資料不打包），合成辨識 MAPE 約 1.2%、勁度損失 ≥10% 警報率 ≥92%、無受損誤報 0%（合成），外部真實準確率 `cannot_judge`，非紅黃單，須技師最終判斷。API `POST /api/frequency/assess`、`GET /api/frequency/info`，詳見 [docs/FREQUENCY.md](docs/FREQUENCY.md)、[docs/BENCHMARK-FREQUENCY.md](docs/BENCHMARK-FREQUENCY.md)。
