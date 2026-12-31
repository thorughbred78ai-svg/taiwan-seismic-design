# 台灣震損速評 MIT 模型 / Taiwan seismic damage MIT model — Model Card

`tw-seismic-damage-mit` v0.1.0，MIT 授權，創作者 HHHuang。原創模型，未抄襲任何既有系統。

## 原創性與智慧財產權 / Originality & IP

- 訓練資料：**全原創合成資料**（`model/train_tw_damage.py`，seed 20261231，8,000 筆），
  以台灣建物原型假設產生：RC 構架、磚填充牆、軟弱層、短柱、2000 年前規範年代老屋。
- **未使用**國家地震工程研究中心／台大之資料、照片、程式、模型權重、標籤或介面；
  亦未使用任何真實震損照片。概念上同屬「震損速評」，實作與資料皆獨立原創。
- 權重檔 `model/tw-damage-model.json` 與訓練腳本同以 MIT 釋出，可重現訓練。

## 模型 / Model

- 輸入（結構化觀測，非照片）：構件（梁/柱/RC牆/磚牆）、裂縫寬度、剝落比例、鋼筋外露、
  殘餘層間位移、傾斜、屋齡/建造年、樓層、軟弱層、短柱、PGA。共 14 特徵。
- 演算法：多類別邏輯迴歸（純 Python stdlib 梯度下降，60 epochs），輸出
  minor（輕微）/ caution（注意）/ danger（危險）機率、信心、主要影響因子。
- API：`POST /api/tw-damage/assess`、`GET /api/tw-damage/model`（權重與指標）。

## 指標（合成）/ Synthetic metrics

- 合成 holdout（1,600 筆）準確率 0.7806；類別分布 minor 2,408 / caution 2,218 / danger 3,374。
- **此為合成資料指標，不是真實世界驗證**，不得宣稱與任何官方/學術模型同等效能。

## 限制 / Limits

- 缺關鍵觀測（裂縫寬度，或剝落/位移/傾斜皆缺）回 `cannot_judge`，**不代表安全**。
- 非紅黃單判定、非危樓鑑定；結果須執業技師現地最終判斷，不得作行政處分唯一依據。
- v0.1 無照片推論；照片模型須先取得合法授權之真實標註資料並完成驗證後另行開發。
- 合成假設（原型比例、潛在損傷規則、噪聲）為工程判斷之簡化，實際建物差異極大。

## 後續真實資料路徑 / Path to real data

取得合法授權（自有蒐集同意、公開授權資料集並查核條款）之標註震損資料後，
以相同特徵介面重訓、做跨事件驗證與校準，並更新本卡之驗證章節，才可談實務效能。

## Benchmark 驗證（2026-12-31）

外部公開 benchmark（IDEA/xBD 影像、DEEDS/ACI133 建物層級表、Nepal 屬性）
與本模型結構化構件觀測介面不相容，外部真實準確率維持 `cannot_judge`，
不以不相容資料假造對照。本機合成 benchmark（跨種子 20,000 筆準確率
0.7857、macro F1 0.7609、caution recall 0.5312、danger→minor 0.0044、
ECE 0.0570；高噪聲偏移退化至 0.6990）詳見 `docs/BENCHMARK-TW-DAMAGE.md`，
腳本 `model/benchmark_tw_damage.py`、結果 `model/benchmark-results.json`。
合成 benchmark 不是真實世界驗證。
