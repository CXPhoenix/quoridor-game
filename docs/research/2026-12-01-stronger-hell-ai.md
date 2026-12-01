# 讓地獄難度 AI 變強：研究與本機實驗

日期：2026-12-01。標記：**[觀察]** 是直接讀到的原始碼或頁面，或本機實測結果；**[來源]** 是作者自己的說法，未經獨立驗證；**[推論]** 尚未驗證。

## 約束

- AI 在瀏覽器（WASM）執行，server 也要從 (board, seed) 逐手重放驗證，兩邊必須 bit-identical。
- 因此只能用純整數運算，且只能用固定的 depth、node 或 sim 預算，不能用時間截止。
- 不能用 `std::collections::HashMap`（seed 隨機、迭代順序不固定）。
- 預算：瀏覽器每手約 0.5–2 s。server 每局要重放約 50 手，所以原生執行每手最好 ≤ 100–300 ms。

## 本機實驗（[觀察]，scratch 引擎，跟 `ai.rs` 同樣的 negamax）

設定：雙方輪流換邊，前 2 ply 隨機開局。

| 對戰（A vs B） | A 勝 | B 勝 | A 每手平均節點 | A 最差耗時 |
| --- | --- | --- | --- | --- |
| depth 6 vs depth 4（現行） | 31 | 9 | 25,090 | 633 ms |
| depth 4 + 防守型候選牆 vs depth 4 | 28 | 12 | 3,046 | 121 ms |
| depth 4，牆權重 40 vs 14 | 17 | 23 | 775 | 19 ms |
| depth 4，依局面調整牆價值 vs 現行 | 20 | 20 | 796 | 24 ms |
| depth 5 + 防守牆 vs depth 4 | 17 | 13 | 29,938 | 1,023 ms |
| depth 6 + 防守牆 vs depth 6 | — | — | — | 超過 580 s 預算仍未完成 |

結論：

- 搜尋深度和候選牆的覆蓋範圍是主要瓶頸，只調評估函數的牆權重幾乎沒有效果。
- 加深搜尋和擴充候選牆都會讓分支爆炸。現行引擎的 root 不剪枝（full window），也沒有 TT 或走法排序，所以必須先提升搜尋效率，才能同時負擔兩者。

## 文獻與既有引擎（摘要，來源見文末）

- **gorisanson/quoridor-ai**：MCTS 加 heuristic rollout（0.7 機率沿最短路徑走，其餘放 probable wall）。
  - [來源] 60k rollouts 對 2.5k 勝率 98%。
  - [觀察] 原始碼用 `Math.random`，不具確定性。
- **SigmaQuoridor**（AlphaZero，ResNet 10×128）：
  - [來源] Elo 1225（只用網路）／1539（100 sims）／1776（400 sims）；只用網路就能贏 gorisanson。
  - 附 exact endgame solver 與 TT。
- **pavlosdais/quoridor**：alpha-beta + ID + TT。eval 權重為「到目標步數差 1、到下一列步數差 0.6、牆數差 0.7」。
- **CodinGame Great Escape 頂尖 bot**（規則不同，只能類比）：
  - 檢查對手能否用一面牆切斷自己的路。
  - 使用 "super blocking" 牆。
  - 搜尋時限制最多考慮 4 面牆。
  - eval 包含可達面積與路徑分支數。
- **已知剝削**：
  - 人類用牆圍出 box 或走廊。
  - AI 太早把牆用光。
  - 自己放的牆拖長自己的路。

## 建議（依效益與工作量排序）

1. **搜尋效率**：
   - root 改用 alpha-beta 並保留確定性的 tie-break。
   - 加入 iterative deepening、固定大小陣列 TT（Zobrist 常數表、確定性替換規則）、hash/killer/history 走法排序、PVS。
   - 以 node 預算截止。
   - 這是後面所有改良的前提。
2. **候選牆擴充**：加入防守牆（實測 28:12）、延伸既有牆的牆、兩顆棋子周圍的牆，並依切斷量排序。
3. **評估函數**：加入單牆威脅（對手一面牆能讓我多走幾步）、可達面積、到下一列的距離。
4. **終局**：雙方都沒牆時直接用距離和手番判定賽跑勝負；總剩餘牆數很少時用 exact solver。
5. **權重調校**：用 arena 自我對戰做 SPSA/GA。
6. **（選做）NN**：SigmaQuoridor 權重轉成整數推論。[推論] 每次推論 0.1–0.3 s，工作量最大。

**升級門檻**：新版 Hell 對現行 Hell 勝率 ≥ 70%（換邊、≥ 40 局），且 native 與 WASM 的著手序列逐手一致。

## CTF 面的取捨

- AI 越強，server 重放成本越高：depth 6 每手最差 633 ms，重放 50 手可能要數秒到數十秒。
- 需要搭配 node 預算上限、`MAX_CONCURRENT_VERIFY`，必要時再加上速率限制。
- AI 的程式碼在前端公開，挑戰者可以離線搜索對策。強度提升主要是拉高人工對弈的門檻，無法阻止有工具的挑戰者。

## Sources

- https://github.com/gorisanson/quoridor-ai
- https://github.com/bartolomeo3000/SigmaQuoridor
- https://github.com/pavlosdais/quoridor
- https://forum.codingame.com/t/the-great-escape-strategies/592
- https://grantslatton.com/solving-quoridor
- https://www.chessprogramming.org/Iterative_Deepening
- https://www.chessprogramming.org/Late_Move_Reductions
- https://github.com/WebAssembly/design/blob/main/Nondeterminism.md
- https://doc.rust-lang.org/std/collections/struct.HashMap.html
- 未讀全文：Respall et al. 2018 MCTS for Quoridor、Glendenning 2005、Bergsma 2006

## 實作結果：Hell v2（2026-12-01）

`crates/quoridor-core/src/search.rs`：iterative deepening PVS、固定大小 TT（`Board::key`）、killer/history，加上依「切斷量」的牆排序、quiet 牆的 LMR，以及無牆賽跑判定；以節點預算截止。候選牆包含：切斷對手路徑、自己路徑旁的預先防守、兩顆棋子周圍、延伸既有牆。

調參（[觀察]，開局隨機 6 ply、其中 1/4 機率放隨機牆，雙方換邊）：

| 對戰 | 結果 | 決定 |
| --- | --- | --- |
| LMR 開 vs 關（牆價值 14） | 39 : 21 | 開 |
| 牆價值 120 vs 14 | 44 : 16 | 牆價值大幅提高 |
| 牆價值 90 ／ 150 vs 120 | 23 : 55 ／ 39 : 41 | 取 130 |
| 牆價值 250 ／ 350 vs 120 | 21 : 39 ／ 18 : 41 | 太吝嗇反而變弱 |
| 單牆威脅項（權重 30／60／100） | 27 : 33 ／ 26 : 34 ／ 29 : 31，每手慢一倍 | 移除 |
| 節點預算 60k ／ 120k vs 30k | 33 : 25 ／ 34 : 24 | 取 60k（再加倍沒有收益） |

驗收（`HELL_LIMITS` = 60k 節點、牆價值 130、LMR 開）：

- 對 Hell v1（depth 4）**53 : 7**；對舊引擎 depth 6 **32 : 8**。
- WASM（Node 22）與 native 重放 10 局逐手比對全部一致。地獄在 WASM 每手約 0.36–0.62 s（量測時機器同時在跑對戰）。

下一步候選：多特徵評估函數，加上離線 metaheuristic 調權重（GA、CMA-ES、ACO，以自我對戰勝率為適應度）。執行時仍是確定性整數運算，不增加驗證成本。

## 三個難度共用同一引擎（2026-12-01）

三個難度都改用 `search.rs`，只靠 `Limits` 參數區分（`ai.rs` 的 `NOVICE_LIMITS`／`VETERAN_LIMITS`／`HELL_LIMITS`）：

| 難度 | 深度／預算 | 牆價值 | seed 擾動 |
| --- | --- | --- | --- |
| 新手 | 固定 1 ply | 60 | ±450 |
| 老手 | 固定 3 ply | 130 | ±6 |
| 地獄 | ID，60k 節點 | 130 | 前 12 ply ±40，之後 ±10 |

- **seed 擾動**：葉節點評估加上由 `seed ^ Board::key()` 決定的整數擾動。它修掉了一個漏洞：原本 Hell 完全不看 seed，同一份獲勝棋譜可以用在任何 Hell ticket 上。新增測試 `hell_play_depends_on_the_seed` 檢查換 seed 後棋路會分歧。
- **對戰結果**（[觀察]，開局隨機 4 ply，60 局）：
  - 新手 vs 舊新手 41:19。
  - 老手（3 ply）vs 舊老手（2 ply）53:7。
  - 老手 vs 新手 40:0。
  - 地獄 vs 老手 49:11。
  - 地獄 vs Hell v2（無擾動）25:33，在誤差範圍內。
- **節點預算與實際搜尋深度**（[觀察]，self-play）：
  - 1k：3–4 ply。
  - 3k：約 4 ply。
  - 10k：5 ply（中盤 5–7）。
  - 30k：6–7 ply。
  - 60k：中盤 6–10 ply，終盤 9–13 ply。
- **一致性**：WASM 與 native 逐手比對 11 局全部一致。
