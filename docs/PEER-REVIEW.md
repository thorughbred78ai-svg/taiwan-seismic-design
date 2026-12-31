# 台灣結構外審篩選 MIT 模型 / Taiwan Structural Peer-Review Screening MIT Model

`tw-structural-peer-review-mit` v0.1.0 — original MIT model. Creator: HHHuang.

## 功能 / What it does

超高層與特殊結構建築之**外審觸發篩選與送審前檢核**（非外審本身）：

- 觸發篩選：高度 ≥50 m；RC 跨度 ≥15 m（預力/預鑄 ≥20 m 篩選）；地下開挖深度 ≥9 m；高度土壤液化潛勢；活動斷層/地質敏感區；基本結構系統非規範所列系統。門檻取自台北市《特殊結構建築物委託審查原則》與高雄市《建造執照申請有關特殊結構委託審查原則》之公開事實參數，未複製法規全文；各縣市原則不同，**是否須外審由地方主管機關依最新原則認定**。
- 特殊行為關注（非法定觸發）：轉換結構、隔震/消能系統。
- 文件完整度：結構計算書、地質鑽探、圖說、分析模型、風力報告、基礎設計、施工順序、獨立校核；未知＝`cannot_judge`，不視為齊備。
- 模型合理性篩選：基本週期 vs 經驗值 0.1N、層間位移角 0.02、振態質量參與 90%、扭轉比 1.2（皆為篩選門檻，非規範判定）；軟弱層/扭轉不規則/退縮 findings。
- 送審檢核清單：載重路徑、耐震模型驗證、風力/舒適度、基礎大地、材料接頭、施工順序、非結構、審查獨立性（原設計人不得參與審查）。

API：`GET /api/peer-review/info`、`POST /api/peer-review/assess`（首頁合成範例入口卡）。

## 授權與限制 / Licence & limits

- 原創程式與清單，MIT；未複製法規全文、審查機關文件或任何模型權重。
- 本工具**不執行委託審查、不核准設計**；審查由合格審查機關/團體（五人以上、含大地技師等，依地方原則）與執照技師執行。
- `no_trigger_found` 不代表免外審；`cannot_judge` 不代表安全或合格。缺輸入回 422。
- 外部 benchmark 見 [BENCHMARK-PEER-REVIEW.md](BENCHMARK-PEER-REVIEW.md)。
