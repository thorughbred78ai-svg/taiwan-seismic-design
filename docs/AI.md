# Local AI features / 本機 AI 功能（批次 B）

Creator: HHHuang. License: MIT.

## 功能 / Features

摘要 `summary`、分類 `classify`、問答 `qa`（需 `question`，僅依輸入文字作答）、
異常偵測 `anomaly`（未偵測到異常不代表安全）、報告草稿 `report_draft`。

## 路由原則 / Routing (ai-router + ai-guardrails, taiwan-shared-crates)

1. **本機優先**：Ollama qwen（負載正常 `qwen3.5:2b`、忙碌 `qwen3.5:0.8b`），
   模型自報信心（未校準）≥ **0.80** 才採納。
2. **升級雲端**：僅信心 <0.80 或 `complex=true`／`complexity=high`／文字 >4000 字，
   且資料為 public/internal、未偵測到敏感內容、負載等級允許時。
   雲端為 OpenAI 相容端點，需同時設定 `AI_CLOUD_API_KEY`、`AI_CLOUD_MODEL`、
   `AI_CLOUD_BASE_URL`（https，操作者自備，mode 600 設定檔；金鑰經 curl stdin
   config 傳遞，不進 argv/log/回應）。**未設定金鑰 → `cannot_judge`，不假造。**
3. **機密永不升級**：`sensitivity=confidential|personal_data`、敏感度不明（fail-closed
   視為機密）、或 ai-guardrails 偵測到金鑰/個資樣式時，永不送雲端；送本機模型前先遮蔽，
   回應只列 finding 種類、不回顯原文。Prompt injection 強訊號直接阻擋，疑似訊號須人工複核。
4. **高風險人工確認**：`risk=high|critical` 或 `irreversible=true` 一律
   `human_confirmation_required`（帶 `human_confirmed=true` 才採納）；風險不明不推論。
5. **負載自動調整**：讀 `/proc/loadavg`+`/proc/meminfo` 分級 normal/busy/overloaded，
   自動調整模型、並行上限、timeout 與雲端升級開關；overloaded 或負載無法量測時延後推論
   且不升級雲端（防過載與額度消耗），回 `cannot_judge`。
5b. **溫度上限 90°C**：讀 hwmon（依裝置名稱 coretemp Package／thinkpad CPU／acpitz，
   不寫死 hwmon 編號）CPU 溫度；≥85°C 先降載（`qwen3.5:0.8b`、並行 1、雲端關閉），
   ≥90°C 延後本機推論且不升級雲端，避免過熱警報與額度消耗。溫度讀不到標
   `cannot_judge` 並降載，不假裝涼爽。狀態回應含 `cpu_temp_c`／來源／上限。
   CPU temperature ceiling 90 C: downshift from 85 C, defer at/above 90 C.
6. **啟停閘門**：start/stop 僅切換本服務 AI 功能，不啟停共用 Ollama daemon；
   `AI_ENABLED=0` 啟動時預設關閉。`OLLAMA_ADDR` 可覆寫本機 Ollama 位址。

`cannot_judge` 不代表安全/正常/合格；AI 輸出為草稿/建議，需專家最終判斷，
不得作為行政處分或正式警戒之唯一依據。輸入上限 8000 字，勿貼金鑰或個資。

## 介面 / Interface

- HTTP 服務：`GET /api/ai/status`、`POST /api/ai/start`、`POST /api/ai/stop`、
  `POST /api/ai/task`（JSON：`task,text,question?,sensitivity,risk,complex?,human_confirmed?`），
  首頁有 AI 功能卡。僅綁 loopback 時可直接使用；非 loopback 暴露前須置於安全閘道之後。
- 證據/來源：`GET /api/evidence`（未記錄逐筆來源 = cannot_judge）。

範例 / Example:

```sh
curl -s http://127.0.0.1:8898/api/ai/status
curl -s -X POST http://127.0.0.1:8898/api/ai/task -H 'Content-Type: application/json' \
  -d '{"task":"summary","text":"水庫蓄水率 62%，較昨日上升 1.2%。","sensitivity":"public","risk":"low"}'
```
