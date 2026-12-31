# API 說明 / API Reference — taiwan-seismic-design

台灣耐震設計與校舍評估平台 / Taiwan Seismic Design & School Building Evaluation Platform · Creator: HHHuang · MIT

Base URL: `http://127.0.0.1:8898`（僅綁 127.0.0.1、無登入、無需 Authorization header；個別端點的金鑰需求見下表與限制）

依內政部《建築物耐震設計規範及解說》（111年修正、113年部分修正）實作初步計算：327鄉鎮市區震區係數、工址放大、反應譜、VD/V*/VM、豎向分配、近斷層內插、多振態反應譜、SDOF歷時、簡化Pushover、校舍初評/詳評、97條規範摘要查詢。Preliminary seismic calculations and school evaluation; not a substitute for licensed-engineer design.

## 啟動 / Run

```bash
cargo run --release   # http://127.0.0.1:8898
curl http://127.0.0.1:8898/api/health
```

環境變數 / Environment: `IDLE_TIMEOUT_SECS`（預設600，0停用閒置退出；systemd socket activation範例在`systemd/`）。埠固定`127.0.0.1:8898`（程式未讀`PORT`）。

## 端點 / Endpoints

| 方法 Method | 路徑 Path | 說明 Description | 輸入 Input | 輸出 Output |
|---|---|---|---|---|
| GET | `/` | 網頁介面 Web UI | - | HTML |
| GET | `/api/health` | 健康檢查 Health | - | `{"ok":true}` |
| GET | `/api/zones` | 327鄉鎮市區震區係數+近斷層表 Zones & near-fault tables | - | JSON（zones/near_fault） |
| POST | `/api/spectrum` | 設計/最大考量反應譜 Spectrum | 同base-shear輸入（ssd/s1d/ssm/s1m/site/damping_pct/basin） | JSON：譜係數與spectrum點列 |
| POST | `/api/base-shear` | 靜力地震力 VD/V*/VM Base shear | 見下方範例；period或hn至少一，floors選填 | JSON：fa/fv、sds/sd1、sa、vd/v_star/v_m/v_design、governing、ft、distribution、steps/warnings（中英） |
| POST | `/api/near-fault` | 近斷層係數內插 Near-fault interpolation | `fault`（名稱子字串）、`r_km`、`group`:`main`\|`alt` | JSON：ssd/s1d/ssm/s1m內插值+note |
| POST | `/api/modal` | 多振態反應譜 Modal RSA（CQC/SRSS） | 譜參數攤平+`stories[]`{name,weight,height,stiffness,yield_shear?,alpha=0.05}+`combination`:`cqc`\|`srss` | JSON：各振態週期/有效質量、組合位移/層間位移角/層剪力/傾覆力矩、base_shear |
| POST | `/api/sdof` | SDOF歷時分析（Newmark） | `period`必填；`damping_pct`=5、`dt`=0.01、`accel_g[]`或`builtin`:`pulse`\|其他值=衰減正弦、`duration`=10、`amplitude_g`=0.4 | JSON：peak_disp_m等峰值與歷時序列；accel_g上限200000點 |
| POST | `/api/pushover` | 簡化Pushover（雙線性層彈簧） | 譜參數攤平+`stories[]`（含yield_shear） | JSON：降伏順序、容量譜Sa-Sd、等位移需求/延性估計 |
| POST | `/api/school/prelim` | 校舍初評 Is=E×Q | `e`或a_c/a_rcw/a_bw4/a_bw3/floor_area_cm2/z_code；q1..q6預設1 | JSON：Is與判定（<80優先詳評、80-100有疑慮、>=100尚無疑慮） |
| POST | `/api/school/detail` | 校舍詳評 CDR | `capacity_pga_g`、`demand_pga_g`必填；importance、floor_areas_m2、total_area_m2、unit_cost_ntd_m2、stories選填 | JSON：CDR判定、材料試驗數量、補強工法比較、經費概估 |
| GET | `/api/opensees/info` | OpenSees 外部引擎引用說明（非MIT、未打包、學術引用）Licence/citation info | - | JSON |
| POST | `/api/opensees/export` | 產生 OpenSeesPy 腳本供外部執行（本服務不執行）Generate script, not run here | `stories[]`{weight_kn,height_m,stiffness_kn_m,yield_shear_kn?}+`analysis` | JSON：script+授權/引用，結果 cannot_judge |
| POST | `/api/opensees/import` | 彙整貼回之外部結果 Import external results | periods_s/max_interstory_drift_ratio/collapse_intensities_g 等 | JSON 彙整，真實性 cannot_judge |
| GET | `/api/peer-review/info` | 台灣結構外審篩選模型說明 Peer-review screening info | - | JSON |
| POST | `/api/peer-review/assess` | 外審觸發篩選+文件完整度+模型合理性 Screening (not statutory review) | stories/height_m/structural_system/max_span_m/excavation_depth_m/docs{} 等 | JSON：screening/triggers/findings/readiness，cannot_judge 不代表免外審 |
| GET | `/api/code-search?q=` | 耐震規範關鍵字查詢（97條/17類摘要） | `q`中英關鍵字 | JSON：條目摘要（非全文） |

## curl 範例 / Examples

```bash
curl http://127.0.0.1:8898/api/health
curl 'http://127.0.0.1:8898/api/code-search?q=近斷層'
curl -X POST http://127.0.0.1:8898/api/base-shear -H 'content-type: application/json' -d '{"ssd":0.5,"s1d":0.3,"ssm":0.8,"s1m":0.4,"site":2,"hn":21,"material":"rc","r":4.8,"importance":1.0,"alpha_y":1.5,"weight":6000,"floors":[{"name":"1F","weight":1000,"height":3.5},{"name":"RF","weight":1000,"height":21}]}'
curl -X POST http://127.0.0.1:8898/api/sdof -H 'content-type: application/json' -d '{"period":1.0,"builtin":"pulse","duration":10}'
```

## 輸入輸出 / Input & output

輸入皆JSON；`site`地盤1/2/3（預設2）、`material`:`steel`|`rc`|其他、`basin`:`臺北一區`|`臺北二區`|`臺北三區`（給basin時免ssd等）、weight單位自洽（tf或kN）。stories 1..60層、weight/stiffness>0。錯誤回JSON error訊息（中英）。

## 錯誤處理 / Errors

參數不合法時回 4xx 與 JSON 錯誤訊息（部分端點為中英雙語）；上游資料抓取失敗時，具快取的端點回舊快取並標示 `stale`，無快取時回 502 類錯誤。Agent 應把錯誤原文與狀態碼回報使用者，不要以猜測值替代。On error, report the status code and message verbatim; do not substitute guessed values.

## 限制與安全 / Limitations & safety

- 初步設計/教學參考；結果須經執業技師依最新規範、工址地質與結構分析簽證，不得作行政處分或施工唯一依據。
- 未含臺北盆地里別微分區判定、動力分析基底剪力縮放/意外扭矩、隔震/消能/既有建築/非結構/液化基礎；Pushover非ATC-40/FEMA440性能點程序。
- 規範摘要非全文，著作權屬主管機關；設計依最新公告原文。

- 僅綁127.0.0.1、無登入、免金鑰、無外部請求；勿直接暴露公網。Agent呈現結果時須附初步參考與技師簽證提醒，不得宣稱符合規範之最終判定。
- 金鑰/token 不得寫入 repo 或文件；範例一律佔位符。Never write keys/tokens into the repo or docs.

## 日夜主題／六語／本機 AI（批次 B）/ Theme, six languages, local AI

- Primer+Linear 日間／夜間切換（hh-theme-v1，附加 CSS/JS，不改原操作；地圖圖磚/canvas/狀態色維持原色，深色非全頁）。
- 六語 UI（繁中/English/日本語/한국어/Français/Deutsch，`?lang=ja|ko|fr|de`）：部分翻譯，僅主要文案，未譯處維持繁中/英文並於 UI 標示。
- 本機 AI：摘要/分類/問答/異常偵測/報告草稿，Ollama qwen 優先、信心<0.80或複雜才升級雲端（機密永不升級、無雲端金鑰 cannot_judge、高風險人工確認、負載與 90°C 溫度降載/延後、啟停閘門）。詳見 [docs/AI.md](docs/AI.md)。
- 證據：`GET /api/evidence`，未記錄逐筆來源為 cannot_judge，不代表安全。
- 離線行為見上方離線小節；主題/六語/AI 卡為本機附加資源，AI 推論需本機 Ollama，雲端升級需操作者自備金鑰（mode 600，勿入 repo）。
- 截圖缺口：`docs/screenshot.png` 為改版前畫面（未含日夜切換與 AI 卡），待實機重拍，未偽造新圖。

- OpenSees 非 MIT 授權且未打包於本專案；僅外部引擎引用（腳本產生/結果匯入），詳見 [OPENSEES.md](OPENSEES.md)。 OpenSees is not MIT-licensed and not bundled; external-engine reference only, see OPENSEES.md.

- 台灣主動控制耐震 MIT 模型：`POST /api/active-control/simulate`（preset 或 stories[]、actuator amd|active_brace|active_tendon、control_law lqr|velocity_feedback|none、max_force_kn、delay_ms、power_loss_at_s、site、pga_g 或自備 ground_accel_ms2；缺輸入 422 cannot_judge）、`GET /api/active-control/info`。原創模擬、僅模擬不控制真實致動器，規範符合性 cannot_judge，詳見 [ACTIVE-CONTROL.md](ACTIVE-CONTROL.md)。
- 台灣震損速評 MIT 模型：`POST /api/tw-damage/assess`（component/crack_width_mm/spalling_pct/rebar_exposed/residual_drift_pct/tilt_deg/built_year/stories/soft_story/short_column/pga_g；缺關鍵觀測 422 cannot_judge）、`GET /api/tw-damage/model`（MIT 權重與合成指標）。原創合成資料訓練，未使用國震中心/台大資料或照片；非紅黃單判定，須技師最終判斷，詳見 [MODEL-CARD.md](MODEL-CARD.md)。

- 台灣建築基本頻率辨識 MIT 模型：`POST /api/frequency/assess`（sample_rate_hz/roof_accel[]/ground_accel[]/baseline_freq_hz 或 baseline_roof_accel[]/temperature_c/baseline_temperature_c/baseline_history[]/archetype/stories/pga_g，或 synthetic{seed,stiffness_loss_pct,...} 合成範例；缺基線/品質差回 cannot_judge 仍附辨識頻率）、`GET /api/frequency/info`。Welch PSD/傳遞函數/AR 辨識＋溫度校正＋等效勁度損失與初步分級；原創合成驗證，外部真實準確率 cannot_judge，非紅黃單，須技師最終判斷，詳見 [FREQUENCY.md](FREQUENCY.md)、[BENCHMARK-FREQUENCY.md](BENCHMARK-FREQUENCY.md)。
