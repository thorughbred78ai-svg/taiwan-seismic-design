# 主動控制外部 Benchmark 驗證 / Active-Control External Benchmark Validation

`tw-active-control-mit` v0.1.0，2026-12-31，Omarchy 本機（非 Frank 畫面確認）。
重現：服務啟動後 `timeout 120 python3 model/benchmark_active_control.py`
（結果 `model/benchmark-active-results.json`，固定種子 20261231）。
僅引用公開 benchmark 之事實參數與正式引用格式，未複製第三方程式、矩陣或地震紀錄。

## Benchmark 來源 / Sources

- **A. Spencer, Dyke & Deoskar (1998)** "Benchmark Problems in Structural
  Control: Part I – Active Mass Driver System", *Earthquake Eng. Struct.
  Dyn.* 27(11), 1127–1139. 三層縮尺模型：模態 5.81/17.68/28.53 Hz、阻尼
  0.33/0.23/0.30 %、樓層質量合計 227 kg 均布、AMD 移動質量 5.2 kg
  （總質量 309 kg 之 1.7 %）、時間縮尺 1:5、質量縮尺 1:206；
  Kanai–Tajimi 濾波 ωg=37.3 rad/s、ζg=0.3（模型尺度）。
- **B. Ohtori, Christenson, Spencer & Dyke (2004)** "Benchmark Control
  Problems for Seismically Excited Nonlinear Buildings", *J. Eng. Mech.*
  130(4), 366–385. 20 層 SAC 鋼構：前五模態 0.261/0.753/1.30/1.83/2.40 Hz、
  總地震質量 1.11×10⁴ t、Rayleigh 阻尼前兩模態 2 %、高 80.77 m。
- **C. 解析解**：SDOF 諧和地表激振穩態相對位移幅值
  A/√((ω²−Ω²)²+(2ζωΩ)²)，漸入激振抑制暫態。

本模型為線性剪力建築，故 A/B 驗證的是剪力近似之模態比（勁度僅以 f1 校準）
與控制方向行為，**不是**完整 28 狀態／非線性評估模型。正式 J 指標需原評估
矩陣與 El Centro/Hachinohe/Northridge/Kobe 紀錄，未打包（授權/取得限制）：
**cannot_judge**，不得宣稱通過官方 benchmark 或認證。

## 結果 / Results

### A. Spencer AMD（原型尺度：頻率/5、質量×206）

| 模態 | Benchmark (Hz) | 剪力模型 (Hz) | 誤差 |
|---|---|---|---|
| 1 | 1.162 | 1.162 | 0 %（校準） |
| 2 | 3.536 | 3.256 | −7.9 % |
| 3 | 5.706 | 4.705 | −17.6 % |

AMD 質量比 1.68 %（benchmark 1.7 %）。高模態低估為均勻剪力近似之已知限制。
KT 合成地震動（ωg=7.46、ζg=0.3、PGA 0.3 g；未受控含 AMD 被動彈簧/阻尼）：

| 控制 | 位移角減 | 屋頂位移減 | 樓層加速度減 | 飽和 |
|---|---|---|---|---|
| LQR 預設 r=1 | 37.8 % | 27.2 % | **−7.0 %（惡化）** | 32.1 % |
| LQR 調參 r=10 | 10.1 % | 10.0 % | 9.8 % | 0 % |
| 速度回饋 | 4.2 % | 6.4 % | 9.1 % | 0 % |

### B. Ohtori 20 層

| 模態 | Benchmark (Hz) | 剪力模型 (Hz) | 誤差 |
|---|---|---|---|
| 1 | 0.261 | 0.261 | 0 %（校準） |
| 2 | 0.753 | 0.782 | +3.8 % |
| 3 | 1.300 | 1.297 | −0.2 % |
| 4 | 1.830 | 1.806 | −1.3 % |
| 5 | 2.400 | 2.303 | −4.0 % |

合成 KT 地震動（PGA 0.33 g，非 benchmark 紀錄）AMD+LQR：
**預設 r=1 飽和 81 %，位移角惡化 37 %、加速度惡化 168 %**——預設增益對
高層過激，屬驗證揭露之限制，使用者必須調參並檢查飽和/惡化警告。
調參 r=100：位移角減 7.8 %、屋頂位移減 6.4 %、加速度減 26.7 %、飽和 0 %。

### C. SDOF 解析解（有效 ζ=5 %）

| Ω/ω | 解析 (m) | 模擬峰值 (m) | 誤差 |
|---|---|---|---|
| 0.5 | 0.03370 | 0.03448 | +2.3 % |
| 1.0（共振） | 0.25330 | 0.25319 | −0.05 % |
| 2.0 | 0.00843 | 0.00858 | +1.9 % |

積分器（dt=0.01 s）與解析穩態一致至約 2 % 內；殘差含漸入暫態。

## 結論與限制 / Conclusions & limits

- 模態：20 層前五模態誤差 ≤4 %；三層 AMD 高模態誤差至 −17.6 %（剪力近似）。
- 控制：調參後三項指標皆改善且不飽和；**預設增益可能飽和並惡化加速度/位移角**，
  結果警告會揭露，不得只看單一減震率。
- 未驗證：正式 J 指標、非線性/塑鉸、感測器噪聲與模型降階、實機延遲與 HIL、
  台灣規範符合性——皆 `cannot_judge`，須技師最終判斷。Benchmark 通過≠認證。
