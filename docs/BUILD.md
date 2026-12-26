# 可重現建置 / Reproducible Build

## 繁體中文
- Rust：`rustc 1.100.1 (20ddd0171 2026-11-25)`（stable）
- 建置：`cargo build --release`
- 執行：`./target/release/taiwan-seismic-design`（實際 binary 名稱以 Cargo.toml 為準）
- 來源驗證：Release 附來源 commit 與 `SHA256SUMS`，下載後執行 `sha256sum -c SHA256SUMS`。
- 依賴鎖定：以 repo 內 `Cargo.lock` 為準（若有）。
- 建置不需任何 API key；金鑰只在執行期由本機環境變數提供，勿寫入原始碼或提交至 repo。

## English
- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)` (stable)
- Build: `cargo build --release`
- Run: `./target/release/taiwan-seismic-design` (binary name per Cargo.toml)
- Verify source: releases include source commit and `SHA256SUMS`; run `sha256sum -c SHA256SUMS` after download.
- Dependencies pinned by `Cargo.lock` in repo (if present).
- No API key is needed to build; keys are provided at runtime via local environment variables only. Never commit them.
