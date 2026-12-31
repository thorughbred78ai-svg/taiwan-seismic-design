# 台灣建築基本頻率辨識與受損評估 MIT 模型 / Model card

`tw-building-frequency-mit` v0.1.0（MIT，Creator: HHHuang），2026-12-31。
原創實作標準訊號方法，未使用國震中心/台大/他人資料、程式、權重或照片；
外部 benchmark 僅引用事實/參數（見 [BENCHMARK-FREQUENCY.md](BENCHMARK-FREQUENCY.md)），
未授權資料不打包、不複製。**合成驗證 ≠ 真實世界驗證；外部真實準確率
`cannot_judge`，不宣稱官方認證。**

## 用途 / Purpose

由地震監測（地面）與建築物監測（屋頂/樓層）加速度歷時辨識建築物基本頻率，
溫度/環境校正後與震前基線比較，以頻率變化 Δf/f 與等效勁度損失
`1-(f_after/f_before)^2` 作為耐震初步評估的科學化依據之一。
非紅黃單、非規範符合性判定；`cannot_judge` 不代表安全；須執業技師最終判斷。

## 方法 / Methods（自行實作）

1. 感測器 QC：平坦訊號、削波比例、線性漂移/RMS、尖峰比；去均值+去趨勢。
2. Welch PSD（Hann、50% 重疊、段長 ≤2048）峰值拾取 + 對數譜拋物線內插；
   有地面歷時改用屋頂/地面傳遞函數 |Sxy|/Sxx 並以相干性加權。
3. AR(24) Yule-Walker（Levinson-Durbin）譜峰交叉核對。
4. 品質指標：SNR（峰/頻帶中位數）、峰值銳度、峰值相干性、AR 一致性、
   逐段峰值散布 → 95% 信賴區間；品質 <0.35 或缺基線 → `cannot_judge`
   （缺基線仍回報已辨識頻率）。
5. 溫度校正：基線歷史（≥5 點、溫差 ≥5°C）線性回歸斜率優先，其次使用者
   係數，其次建物原型預設係數（合成假設，須以該建物長期監測校準）。
6. 初步分級：規則 + 邏輯迴歸機率（原創手設係數，未以真實受損標籤訓練，
   已揭露）：`no_significant_change` / `monitor` / `suspected_damage` /
   `severe_suspected` / `cannot_judge`。

## 台灣建物原型 / Archetypes（合成參數）

| archetype | 說明 | 預期 f 係數 | 阻尼 | 溫度係數 %/°C |
|---|---|---|---|---|
| rc_frame | RC 構架住宅 | 12/樓層數 | 3% | -0.08 |
| rc_brick_infill | RC 磚填充牆 | 14/樓層數 | 4% | -0.12 |
| soft_story | 軟弱層 RC | 9/樓層數 | 3.5% | -0.06 |
| school_rc | RC 校舍 | 10/樓層數 | 3% | -0.08 |
| steel_frame | 鋼構 | 8/樓層數 | 2% | -0.04 |

預期頻率僅供搜尋頻帶（×0.35–2.2）與參考，不作判定；可自訂 `search_band_hz`。

## API

- `GET /api/frequency/info`：模型說明、方法、原型、限制。
- `POST /api/frequency/assess`：輸入 `sample_rate_hz`（20–500）、
  `roof_accel[]`（512–200000 點）、選填 `ground_accel[]`（同長）、
  `baseline_freq_hz` 或 `baseline_roof_accel[]`、`temperature_c` /
  `baseline_temperature_c`、`baseline_history[]`、`archetype`、`stories`、
  `pga_g`；或 `synthetic{seed,duration_s,stiffness_loss_pct,noise_pct,...}`
  可重現合成範例（回報合成真值）。請勿輸入機密/個資。
- 輸出：辨識頻率/週期、AR 頻率、SNR/銳度/相干性/CI95/品質、感測器 QC、
  校正後頻率、Δf%、等效勁度損失%、受損機率、信心、分級與建議。

```bash
curl http://127.0.0.1:8898/api/frequency/info
curl -X POST http://127.0.0.1:8898/api/frequency/assess \
  -H 'content-type: application/json' \
  -d '{"archetype":"rc_frame","stories":5,"temperature_c":25,
       "baseline_temperature_c":25,
       "synthetic":{"seed":42,"duration_s":60,"stiffness_loss_pct":25,"noise_pct":5}}'
```

## 限制 / Limits

- 單一基本頻率對局部受損不敏感（局部勁度損失只造成小幅全域頻率下降）；
  頻率不變不證明無受損。振幅相依（強震非線性軟化後回復）、土壤-結構互制、
  質量變化（裝修/水塔/人流）、溫度梯度與濕度皆可移動頻率。
- 原型溫度係數為合成假設；實務須以該建物基線歷史回歸校準，否則校正可能
  過度/不足（benchmark 已量化係數失配情境）。
- 強震歷時（非環境振動）辨識的是等效割線頻率，與環境振動基線不可直接
  比較；建議震後以環境振動或餘震小振幅段與基線同條件比較。
- 合成 benchmark 結果見 [BENCHMARK-FREQUENCY.md](BENCHMARK-FREQUENCY.md)；
  真實台灣建物驗證待合法授權之監測資料，屆時更新本模型卡。
