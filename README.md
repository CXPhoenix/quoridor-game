# Quoridor Game

A browser Quoridor game with a built-in Rust→WASM AI engine, deployed as a static site on Cloudflare Pages.

## 本機執行

需要 Rust 1.91+、`wasm32-unknown-unknown` target 與 `wasm-pack`：

```bash
cd crates/quoridor-wasm && wasm-pack build --release --target web --out-dir ../../web/pkg --no-typescript && cd ../..
python3 -m http.server 8080 -d web
```

開啟 `http://localhost:8080`。遊戲完全在瀏覽器執行（three.js 3D 棋盤＋Rust→WASM 規則與 AI），不需後端。

## 架構

| 路徑 | 內容 |
| --- | --- |
| `crates/quoridor-core` | 規則、純整數 deterministic AI（新手／老手／地獄）、transcript 重放 |
| `crates/quoridor-wasm` | 給瀏覽器的 wasm-bindgen 包裝 |
| `web/` | 靜態網站：three.js 棋盤、棋子樣式、自訂 3D 模型（OPFS，可匯入／匯出／清除） |

遊戲本體與 AI 引擎移植自 Quoridor Challenge 專案；原本的 Pingora 驗證伺服器與 flag 流程不在本專案範圍。

## 協作流程

此專案採用 Claude Code 與 Codex 共用的開發流程。在這個目錄開啟開發助理後：

1. 在該工具執行 `setup-roles`，設定執行者與驗證者的 model 與 effort；未設定前，兩者沿用目前 session 的設定。
2. 視需要設定 CodeGraph 程式碼地圖，見 [docs/agents/codegraph.md](docs/agents/codegraph.md)。
3. 用 `grill-with-docs` 定義 Project Charter，確認產品服務誰、解決什麼問題，以及必須做到什麼，再建立 walking skeleton。

## 開始協作

| 操作 | Claude Code | Codex |
| --- | --- | --- |
| 設定執行者與驗證者 | `/setup-roles` | `$setup-roles` |
| 定義 Charter | `/grill-with-docs` | `$grill-with-docs` |
| 查看 skills | `/skills` | `/skills` |
| 審查變更 | `/code-review` | `$code-review` |

名稱與一句話描述已填入，產品需求仍需確認。日常操作、skills 更新、範本升降級與工具交接見[協作指南](docs/guide.md)；完整規則見 [AGENTS.md](AGENTS.md) 與[文件導覽](docs/README.md)。

Codex 專案設定需要本機信任。帳號、憑證與信任設定由各自環境管理；更新設定後，從新 session 確認 skills 清單。

## 驗證協作設定

需要 Python 3.11+：

```bash
python3 scripts/verify-project.py
```

此命令檢查 skills、來源資料與工具設定。產品的 build／test 命令見 [AGENTS.md](AGENTS.md#build-and-test-commands)。

每次 `git commit` 都使用專案的 `tw-emoji-commit`；PR 與 release 文案分別使用對應的 `tw-emoji-*` skill。

## 範本授權

沿用的 harness-agile 範本內容採 [MIT License](LICENSE)，第三方內容依[原有條款](THIRD_PARTY_NOTICES.md)保留聲明。新增產品內容的授權由產品維護者決定。

Windows 的 Archify 自動開啟功能已停用；請手動開啟產物或預覽網址。詳見[停用範圍與驗證方式](docs/security/windows-opener.md)。
