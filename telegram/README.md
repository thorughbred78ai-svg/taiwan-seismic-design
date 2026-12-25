# Telegram 查詢與推播範例 / Telegram query & push example

以 Python 標準函式庫（免安裝套件）串接本機 `taiwan-seismic-design` REST API，提供 Telegram 指令查詢與訂閱變更推播。初步設計／教學參考；須經執業技師依最新規範簽證確認。

A standard-library-only Python example that connects this platform's local REST API to Telegram for command queries and subscription change pushes. Preliminary design/teaching reference; a licensed engineer must certify against the latest code.

## 安全 / Security

- Bot token 只從環境變數 `TELEGRAM_BOT_TOKEN` 讀取，**不要寫入 repo、不要貼到公開聊天室**。
- 只有 `TELEGRAM_ALLOWED_CHAT_IDS` 白名單內的 chat 可查詢與訂閱；未授權者僅能用 `/id` 取得自己的 chat id。
- 訂閱狀態存於本機 `telegram_subscriptions.json`（已列入 `telegram/.gitignore`），不含 token。

The token is read only from `TELEGRAM_BOT_TOKEN`; never commit it. Only allow-listed chat IDs can query or subscribe; others can only use `/id`. Subscription state stays in a local git-ignored JSON file.

## 啟動 / Run

先啟動平台（`http://127.0.0.1:8898`），向 BotFather 建立自己的 bot，然後：

```bash
export TELEGRAM_BOT_TOKEN='（你的 bot token）'
export TELEGRAM_ALLOWED_CHAT_IDS='（你的 chat id，多個以逗號分隔）'
python3 telegram/bot.py
```

不知道 chat id 時，先只設 token 啟動，對 bot 傳 `/id`，再把回覆值加入白名單並重新啟動。

可選環境變數：`SEISMIC_API_BASE`（預設 `http://127.0.0.1:8898`）、`TELEGRAM_PUSH_INTERVAL_SECS`（推播檢查間隔，預設 1800 秒）、`TELEGRAM_STATE_PATH`。

## 指令 / Commands

| 指令 | 說明 |
|---|---|
| `/zone <縣市或區關鍵字>` | 震區係數查詢（327 鄉鎮市區） |
| `/code [關鍵字]` | 耐震規範摘要查詢（97 條） |
| `/example` | 基底剪力範例試算（README 範例參數） |
| `/status` | 本機服務狀態 |
| `/subscribe [關鍵字]` | 訂閱資料／狀態變更推播（以目前狀態為基準、不補推舊資料、無變更不推播） |
| `/unsubscribe`、`/subscriptions` | 取消／查看訂閱 |
| `/id` | 顯示 chat id |

## 推播去重 / Push de-duplication

訂閱時記錄目前資料／狀態的 snapshot id；之後每 `TELEGRAM_PUSH_INTERVAL_SECS` 秒檢查一次，snapshot 改變才推播並更新基準，相同 snapshot 不重推。本機服務無法連線時推播一次警告，恢復後再通知一次。

On subscribe, the current snapshot id is stored as the baseline. Each check pushes only when the snapshot changes; an unreachable local service pushes one warning, and recovery pushes once more.

## 測試 / Test

```bash
python3 telegram/bot.py --self-test          # 離線邏輯測試
python3 -m unittest discover -s telegram -v  # 單元測試（含 mock 推播去重）
python3 telegram/bot.py --dry-run            # 查詢本機 API 並印出，不連 Telegram
```

## 限制 / Limitations

- 範例採 long polling、單機 JSON 狀態，適合個人／小規模使用；多人正式服務請改 webhook、資料庫與權限控管。
- 初步設計／教學參考；須經執業技師依最新規範簽證確認。
- 推播只反映本機平台資料／狀態變更；平台未啟動或上游延遲時不會有新資料推播（僅中斷／恢復通知）。

- Long polling with single-host JSON state; use a webhook, database and access control for multi-user production use.
- Pushes reflect local platform data/status changes only.
