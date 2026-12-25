---
name: taiwan-seismic-design
description: "Taiwan seismic design calculations (base shear, response spectrum, near-fault interpolation, modal/SDOF/pushover), school building preliminary/detailed evaluation, and seismic code keyword search per Taiwan building seismic code. 使用者要算台灣建築耐震設計地震力/反應譜/近斷層係數、多振態/SDOF/Pushover、校舍耐震初評(Is)/詳評(CDR)，或查耐震規範條目時。Use when computing Taiwan seismic base shear/spectrum, near-fault factors, modal/SDOF/pushover response, school Is/CDR evaluation, or searching seismic code entries."
---

# 台灣耐震設計與校舍評估平台（taiwan-seismic-design）

**Taiwan Seismic Design & School Building Evaluation Platform** · Creator: HHHuang · License: MIT · Repo: https://github.com/thorughbred78ai-svg/taiwan-seismic-design

## 用途與觸發時機 / Purpose & when to use

依內政部《建築物耐震設計規範及解說》（111年修正、113年部分修正）實作初步計算：327鄉鎮市區震區係數、工址放大、反應譜、VD/V*/VM、豎向分配、近斷層內插、多振態反應譜、SDOF歷時、簡化Pushover、校舍初評/詳評、97條規範摘要查詢。Preliminary seismic calculations and school evaluation; not a substitute for licensed-engineer design.

觸發：使用者要算台灣建築耐震設計地震力/反應譜/近斷層係數、多振態/SDOF/Pushover、校舍耐震初評(Is)/詳評(CDR)，或查耐震規範條目時。Use when computing Taiwan seismic base shear/spectrum, near-fault factors, modal/SDOF/pushover response, school Is/CDR evaluation, or searching seismic code entries.

## 安裝與啟動 / Install & run

```bash
git clone https://github.com/thorughbred78ai-svg/taiwan-seismic-design.git
cd taiwan-seismic-design
cargo run --release   # http://127.0.0.1:8898
# 或下載 GitHub Releases 的 Linux x86_64 binary 直接執行（若該 repo 有 release）
curl http://127.0.0.1:8898/api/health   # 先確認服務已啟動
```

環境變數 / Environment: `IDLE_TIMEOUT_SECS`（預設600，0停用閒置退出；systemd socket activation範例在`systemd/`）。埠固定`127.0.0.1:8898`（程式未讀`PORT`）。

服務僅綁 `127.0.0.1:8898`、無登入。Agent 呼叫前先打健康檢查；連不上時先啟動服務（或確認 socket activation），不要假造結果。The service binds localhost only; health-check before calling and never fabricate results if it is down.

## API 端點 / API endpoints

完整說明見 [docs/API.md](docs/API.md)；MCP 包裝方式見 [mcp/README.md](mcp/README.md)（本 repo 未內建 MCP server，以 HTTP 呼叫為準）。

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
| GET | `/api/code-search?q=` | 耐震規範關鍵字查詢（97條/17類摘要） | `q`中英關鍵字 | JSON：條目摘要（非全文） |

## curl 範例 / Examples

```bash
curl http://127.0.0.1:8898/api/health
curl 'http://127.0.0.1:8898/api/code-search?q=近斷層'
curl -X POST http://127.0.0.1:8898/api/base-shear -H 'content-type: application/json' -d '{"ssd":0.5,"s1d":0.3,"ssm":0.8,"s1m":0.4,"site":2,"hn":21,"material":"rc","r":4.8,"importance":1.0,"alpha_y":1.5,"weight":6000,"floors":[{"name":"1F","weight":1000,"height":3.5},{"name":"RF","weight":1000,"height":21}]}'
curl -X POST http://127.0.0.1:8898/api/sdof -H 'content-type: application/json' -d '{"period":1.0,"builtin":"pulse","duration":10}'
```

## 輸入輸出 / Input & output notes

輸入皆JSON；`site`地盤1/2/3（預設2）、`material`:`steel`|`rc`|其他、`basin`:`臺北一區`|`臺北二區`|`臺北三區`（給basin時免ssd等）、weight單位自洽（tf或kN）。stories 1..60層、weight/stiffness>0。錯誤回JSON error訊息（中英）。

## 限制 / Limitations

- 初步設計/教學參考；結果須經執業技師依最新規範、工址地質與結構分析簽證，不得作行政處分或施工唯一依據。
- 未含臺北盆地里別微分區判定、動力分析基底剪力縮放/意外扭矩、隔震/消能/既有建築/非結構/液化基礎；Pushover非ATC-40/FEMA440性能點程序。
- 規範摘要非全文，著作權屬主管機關；設計依最新公告原文。

## 安全 / Safety

僅綁127.0.0.1、無登入、免金鑰、無外部請求；勿直接暴露公網。Agent呈現結果時須附初步參考與技師簽證提醒，不得宣稱符合規範之最終判定。

- 不要把任何金鑰/token 寫入本檔、README、程式碼或 commit；需要金鑰時用環境變數或單次請求帶入，範例一律佔位符。Never commit keys/tokens; use environment variables or per-request fields with placeholders in docs.
- 本工具為輔助參考，AI 產出須經使用者專業判斷，不得作為行政處分/正式判定之唯一依據。AI output requires professional human judgment and must not be the sole basis for official decisions.

## 雙語摘要 / Bilingual summary

- 繁體中文：台灣耐震設計與校舍評估平台，本機 Rust axum 服務（`http://127.0.0.1:8898`），端點與限制如上表；先健康檢查、再呼叫、結果附限制說明。
- English: Taiwan Seismic Design & School Building Evaluation Platform, a local Rust axum service at `http://127.0.0.1:8898`. Health-check first, call the endpoints above, and report results together with the stated limitations.
