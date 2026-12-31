# 台灣主動控制耐震 MIT 模型 / Taiwan Active Seismic Control MIT Model

`tw-active-control-mit` v0.1.0 — original MIT simulation model. Creator: HHHuang.

## 功能 / What it does

- 剪力建築狀態空間模型（1–20 層，質量 t、層勁度 kN/m、層高 m），Rayleigh 阻尼。
- 台灣合成建物原型：`rc_school_4f`、`rc_residential_7f`、`hospital_10f`、`steel_office_15f`（示意參數，非實測建物），或自備 `stories[]`。
- 致動器：屋頂 AMD 主動質量阻尼器（被動彈簧/阻尼＋主動力、行程限制）、主動斜撐、主動鋼腱（指定樓層）。
- 控制律：LQR（離散 Riccati 疊代，`q_weight`/`r_weight`）或同位速度回饋；力飽和截斷、致動器延遲（`delay_ms`）、斷電失效安全（`power_loss_at_s` 後主動力歸零，AMD 被動後備保留）。
- 地震動：合成 Kanai–Tajimi 場址濾波（`taipei_basin` 軟弱盆地／`western_plain` 中等沖積／`eastern_hard` 岩盤，固定種子可重現，縮放至 `pga_g`），或自備 `ground_accel_ms2`＋`ground_dt_s`。
- 輸出：受控前後最大層間位移角、屋頂位移、樓層加速度、基底剪力代理值、控制力峰值、飽和比例、控制能量、AMD 行程與減震率；控制反而惡化時明確警告。

API：`GET /api/active-control/info`、`POST /api/active-control/simulate`（首頁有合成範例入口卡）。

## 授權與出處 / Licence & provenance

- 本模型程式與合成原型參數為原創，MIT 授權。
- 未使用國家地震工程研究中心／台大之資料、照片、程式或模型權重；未打包 OpenSees（其授權非 MIT，見 [OPENSEES.md](OPENSEES.md) 外部引用模式）。
- LQR、速度回饋、Kanai–Tajimi 濾波為標準控制理論教科書方法，自行實作；引用學術文獻時請註明版本、模型假設與參數來源。

## 限制 / Limits（cannot_judge）

- 線性剪力建築簡化模型；合成地震動非實測紀錄、非台灣耐震規範設計地震，**規範符合性 cannot_judge**，不代表安全或合格。
- **僅模擬，無硬體輸出**：不得以本服務直接控制真實致動器。實機應用須硬體在環（HIL）測試、感測器/通訊延遲與失效模式驗證、備援電源與被動後備設計，並經執照結構技師簽證。
- 缺輸入或參數不合法回 422 `cannot_judge`；延遲過大或增益不當可能使控制惡化，結果會警告而非掩蓋。

## 外部 Benchmark 驗證 / External benchmark

Spencer et al. (1998) AMD、Ohtori et al. (2004) 20 層與 SDOF 解析解比對見 [BENCHMARK-ACTIVE-CONTROL.md](BENCHMARK-ACTIVE-CONTROL.md)；正式 J 指標 cannot_judge，預設 LQR 增益可能飽和並惡化反應，須調參。
