# 隱私說明 / Privacy

## 繁體中文
- 本工具**不蒐集、不上傳**使用者資料，無追蹤、無分析 SDK。
- API key / token 只存本機環境變數或本機設定檔（建議權限 600），不寫入 repo、不回傳前端。
- 本機服務預設綁定 `127.0.0.1`；使用者輸入資料只存本機（若有）。
- 外部連線（依原始碼實際 endpoint 盤點）：
- `api.telegram.org`
- 匯入檔案時請勿含個人資料；範例資料為合成/公開資料。重要決策請依主管機關與專業判斷。

## English
- This tool **does not collect or upload** user data; no tracking or analytics SDK.
- API keys/tokens stay in local environment variables or local config (mode 600 recommended), never in the repo or returned to the frontend.
- Local service binds `127.0.0.1` by default; user input is stored locally only (if at all).
- External connections (inventoried from actual endpoints in source):
- `api.telegram.org`
- Do not import files containing personal data; sample data is synthetic/public. Rely on competent authorities and professional judgement for important decisions.

## Personal data protection (hh-pii-v1, hh-spec-v5)
- Collect nothing by default; keep the data inventory in this file current (fields/purpose/source/retention/deletion; unknown retention = `cannot_judge`, never assumed safe). Follow `docs/PERSONAL-DATA-PROTECTION.md`: zero-trust API (authn + object-level authz per request, deny by default, fail closed 503 `cannot_judge` when keys unconfigured, bind 127.0.0.1 default), rate limit + cumulative anomaly detection against low-and-slow scraping, bulk-export caps and kill switch, DLP scan/redact before logs/AI prompts/exports/errors/commits (`scripts/check_pii.py`, values never printed), mask personal data in UI/logs, keys in env files mode 600, confidential/personal/unknown never to cloud AI. One clean scan never proves safe.
- 預設不蒐集個資；資料清冊（欄位／目的／來源／保留／刪除）須保持最新，未知保留期 = `cannot_judge`。依 `docs/PERSONAL-DATA-PROTECTION.md` 執行 API 零信任、限流與累積量異常偵測、出口 DLP 掃描遮蔽；機密／個資／未知永不送雲端 AI；單一掃描乾淨不代表安全。
