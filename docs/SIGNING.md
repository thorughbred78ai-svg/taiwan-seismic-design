# Release 簽章驗證 / Release Signature Verification

簽章方式 Method: cosign (Sigstore) 本機金鑰對 local key pair（keyless 需互動 OIDC，本批次採本機金鑰；私鑰不入 repo）
公開金鑰 Public key: docs/cosign.pub
狀態 Status: 無 Release binary / No release binary

驗證 Verify:
```bash
cosign verify-blob --key docs/cosign.pub --bundle SHA256SUMS.cosign.bundle SHA256SUMS
sha256sum -c SHA256SUMS
```
