# Demo / 示範

![Screenshot](screenshot.png)

## What to try / 試什麼

IDA fragility curve / IDA 脆弱度曲線.

## Run locally / 本機執行

```sh
cargo run --release
# then open http://127.0.0.1:8898/
```

On the homepage, use the bilingual **New feature entry** card: edit the synthetic example JSON and press **Run**. GET features provide a direct link. No manual API call is needed.

首頁上方有雙語「新增功能入口」卡：修改合成示範 JSON 後按「執行 / Run」即可，GET 功能提供直接連結，不必手動呼叫 API。

## Honest status / 誠實狀態

- **Hosted demo: none verified.** This guide is for local trial only; no online demo link is claimed.
  託管 demo：未驗證。本文件僅供本機試用，不宣稱有線上 demo。
- Example inputs are **synthetic**. Do not paste confidential or personal data.
  範例輸入為合成資料，勿貼上機密或個資。
- `cannot_judge` means the input/data is insufficient — **it does not mean safe**.
  `cannot_judge` 表示輸入或資料不足，**不代表安全**。
- Output is decision support only and needs professional/human final judgment; it is not an official warning, order, or certification.
  輸出僅供決策支援，須經專業／人工最終判斷；不是官方警戒、命令或認證。
- Most services bind `127.0.0.1` with no login. Add authentication and a permission review before any external deployment.
  多數服務僅綁 `127.0.0.1` 且無登入；對外部署前須加認證與權限審查。
