# MCP 調用說明 / MCP Invocation — taiwan-seismic-design

台灣耐震設計與校舍評估平台 / Taiwan Seismic Design & School Building Evaluation Platform · Creator: HHHuang · MIT

## 現況（誠實標示）/ Current state

**本 repo 未內建 MCP server**，也未發布 MCP 套件。服務本體是本機 HTTP（Rust axum，`http://127.0.0.1:8898`）；AI Agent 目前應直接以 HTTP/curl 呼叫（見 [../SKILL.md](../SKILL.md) 與 [../docs/API.md](../docs/API.md)）。若你的 MCP host 需要 tool 介面，可用任一通用 HTTP-to-MCP wrapper 把下表端點逐一映射為 tool；映射是呼叫端設定，不是本 repo 提供的程式。

**This repo does not ship an MCP server.** Call the local HTTP API directly, or map the endpoints below to tools with a generic HTTP-to-MCP wrapper on the caller side.

## 建議 tool 映射 / Suggested tool mapping

| Tool 名稱（建議） | 對應 HTTP | 用途 |
|---|---|---|
| `taiwan_seismic_design_get_api_health` | GET `/api/health` | 健康檢查 Health |
| `taiwan_seismic_design_get_api_zones` | GET `/api/zones` | 327鄉鎮市區震區係數+近斷層表 Zones & near-fault tables |
| `taiwan_seismic_design_post_api_spectrum` | POST `/api/spectrum` | 設計/最大考量反應譜 Spectrum |
| `taiwan_seismic_design_post_api_base_shear` | POST `/api/base-shear` | 靜力地震力 VD/V*/VM Base shear |
| `taiwan_seismic_design_post_api_near_fault` | POST `/api/near-fault` | 近斷層係數內插 Near-fault interpolation |
| `taiwan_seismic_design_post_api_modal` | POST `/api/modal` | 多振態反應譜 Modal RSA（CQC/SRSS） |
| `taiwan_seismic_design_post_api_sdof` | POST `/api/sdof` | SDOF歷時分析（Newmark） |
| `taiwan_seismic_design_post_api_pushover` | POST `/api/pushover` | 簡化Pushover（雙線性層彈簧） |
| `taiwan_seismic_design_post_api_school_prelim` | POST `/api/school/prelim` | 校舍初評 Is=E×Q |
| `taiwan_seismic_design_post_api_school_detail` | POST `/api/school/detail` | 校舍詳評 CDR |
| `taiwan_seismic_design_get_api_code_search` | GET `/api/code-search?q=` | 耐震規範關鍵字查詢（97條/17類摘要） |

## Wrapper 設定要點 / Wrapper configuration notes

- Base URL 固定 `http://127.0.0.1:8898`；先以 `GET /api/health` 健康檢查，服務未啟動時回報錯誤，不要回傳假造資料。
- Tool 的 input schema 直接採 [../docs/API.md](../docs/API.md) 表格的「輸入」欄；輸出原樣回傳 JSON/CSV/GeoJSON，錯誤時回傳 HTTP 狀態碼與錯誤訊息。
- 寫入型端點（POST/PUT）若有覆寫或持久化效果，wrapper 應標示為需確認操作，不要自動重試。
- 金鑰類參數（如有）只能由使用者當次提供或經環境變數注入 wrapper，**不得**寫入 wrapper 設定檔後 commit、不得寫入本 repo 任何檔案；文件與範例一律佔位符。
- 服務僅綁 127.0.0.1；wrapper 與服務應在同一台機器，不要為了遠端 MCP 把服務改綁公網位址。

## 直接呼叫範例 / Direct call examples

```bash
curl http://127.0.0.1:8898/api/health
curl 'http://127.0.0.1:8898/api/code-search?q=近斷層'
curl -X POST http://127.0.0.1:8898/api/base-shear -H 'content-type: application/json' -d '{"ssd":0.5,"s1d":0.3,"ssm":0.8,"s1m":0.4,"site":2,"hn":21,"material":"rc","r":4.8,"importance":1.0,"alpha_y":1.5,"weight":6000,"floors":[{"name":"1F","weight":1000,"height":3.5},{"name":"RF","weight":1000,"height":21}]}'
curl -X POST http://127.0.0.1:8898/api/sdof -H 'content-type: application/json' -d '{"period":1.0,"builtin":"pulse","duration":10}'
```

## 限制 / Limitations

- 初步設計/教學參考；結果須經執業技師依最新規範、工址地質與結構分析簽證，不得作行政處分或施工唯一依據。
- 未含臺北盆地里別微分區判定、動力分析基底剪力縮放/意外扭矩、隔震/消能/既有建築/非結構/液化基礎；Pushover非ATC-40/FEMA440性能點程序。
- 規範摘要非全文，著作權屬主管機關；設計依最新公告原文。
