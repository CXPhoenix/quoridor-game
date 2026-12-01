# Laya typed-decision model 用於 Quoridor AI 的可行性研究

- 日期：2026-12-01
- 範圍：評估以 Convai Innovations 的 Laya（421M）作為 Quoridor 三種難度（新手／老手／地獄）的決策模型，並比較替代方案。
- 方法：查閱 Hugging Face model card / API、GitHub repo（含 TS / Rust port README、MODELS.md）、官方文件。標註「估計」的數字是推算值，沒有實測。

---

## TL;DR

1. **Laya 不是 LLM**，而是 **ModernBERT-large encoder（395M）加上 decision head（共 421M）的非自迴歸分類器**。一次 forward pass 回答 `choice` / `score` / `noul` 三種 typed question，不生成 token。授權是 **Apache-2.0**，可以微調，也可以放進公開的 CTF container 再散布。
2. **跟 Quoridor 不太合**：它沒有 lookahead／search；一個局面合法步可多達約 130 個，而 card 自承 choice 題超過約 20 個選項就會退化；browser 下載量約 0.4–1.6 GB；在 WASM CPU 上每步估計要數秒。
3. **Determinism 是致命傷**：官方 Python↔Rust 的 parity 只做到 **tolerance 等級**（logits 容差 1e-3、probability 容差 1e-4），**不是 bit-identical**。onnxruntime-web（WASM/WebGPU）跟 server 的 `ort` native kernel 累加順序不同，遇到接近平手的選項時 argmax 可能翻轉，導致合法贏家被 server 拒絕。
4. **建議**：三個難度都用**同一個 Rust 純整數 search engine**（rules、BFS 最短路、alpha-beta／固定 node budget），同時編成 WASM（browser）和 native（Pingora server），這樣才能保證 bit-identical。若要「神經網路味」，可以用 SigmaQuoridor 這類約 12 MB 的 AlphaZero net 當地獄的 policy prior，但要改成 int8 fixed-point 並用 Rust 自己實作推論。Laya 最多只適合做「非驗證路徑」的點綴，不建議放進地獄的驗證鏈。

---

## 1. Laya 到底是什麼

| 項目 | 內容 | 來源 |
|---|---|---|
| 開發者 | Convai Innovations；upstream code 在 `NandhaKishorM/laya` | [caplaz](https://www.caplaz.com/laya-coreml-neural-engine/)、[GitHub](https://github.com/NandhaKishorM/laya) |
| HF repo id | `convaiinnovations/laya`（English 在 root，另有 `multilingual/`、`typed-decisions/` 子資料夾；也有 `convaiinnovations/laya-multilingual` 等 mirror） | [HF card](https://huggingface.co/convaiinnovations/laya)、[MODELS.md](https://github.com/NandhaKishorM/laya/blob/main/laya-rust/MODELS.md) |
| 架構 | English／typed-decisions：`answerdotai/ModernBERT-large` encoder（395M，bidirectional，full fine-tune）＋從零訓練的 decision head（2 層 transformer、option-marker scorer、act/escalate head），共 **421M**。Multilingual：`jhu-clsp/mmBERT-base`，322M | HF card、laya-rust README |
| 參數／dtype | HF API：`F16: 421,293,827`、`F32: 3`，共 421,293,830 | `https://huggingface.co/api/models/convaiinnovations/laya` |
| 「Typed decisions」 | 輸入是 state（text 或 JSON）加上一組 typed questions。`choice`（從 criteria dict/list 中挑一個）、`score`（ordinal 等級）、`noul`（yes/no，回傳 P(true)）。每個 option 在自己的 `[MASK]` 位置上打分，所以新的 schema 不用重訓 | HF card、GitHub README |
| 輸出 | `choice`／`score`／`noul`、`probabilities`、`answer_confidence`、`prediction_set`、`abstain`、`route`（auto/review）等。Card 明說 `act_probability` 「no usable signal yet」 | GitHub README、HF card |
| Context | English 512 tokens（`head_max_len=192`）；multilingual／typed-decisions 1024 tokens（`head_max_len=256`） | laya-rust README |
| 訓練方式 | RLCD（以 strictly proper scoring rules 做 RL）。Base checkpoint 在 typed-decisions 上 zero-shot 「near chance」（0.362，低於 majority baseline 0.461）；微調後 0.766 | HF card |
| **License** | **Apache-2.0**（weights 與 `laya` package 皆是）。HF tags 也有 `commercial-use`。可以微調，也可以把衍生權重放進公開 container 散布，但要保留 LICENSE/NOTICE，並標示修改。ModernBERT-large 本身也是 Apache-2.0（依常識判斷，此項未另行查證） | HF card、GitHub README |
| 已有格式 | **safetensors**（typed-decisions `model.safetensors` = 842,609,220 bytes，fp16）。**ONNX**：官方沒有發布，要用 `laya-rust/tools/export_onnx.py` 或 `laya-ts/scripts/export_onnx.py` 自己匯出（opset 18，fp32 external data，`model.onnx.data` 約 1.57 GB）。**CoreML**：社群 port `aac6fef/laya-multilingual-coreml(-ane)`（Apple 專用）。**GGUF：沒有**。`lkarlslund/laya.cpp` 是 ggml 原生 C++ 實作（CUDA/Vulkan/CoreML），沒有 WASM，也不是 llama.cpp／wllama 能載入的 GGUF LLM | MODELS.md、[laya.cpp](https://github.com/lkarlslund/laya.cpp)、[laya.tools](https://laya.tools/laya-core-ml) |
| 官方多語言 port | `laya-ts`（Node 與 **browser**：onnxruntime-web，WebGPU→WASM fallback，split `encoder.onnx`+`head.onnx`）、`laya-rust`（crate `laya-onnx`，用 `ort` 2.x）、`laya-cpp`、`laya-go`、`laya-java`、`laya-dotnet` | laya-ts / laya-rust README |

**注意**：
- laya.tools 自稱是「independent community directory」，與 ConvAI Innovations 無關；themenonlab 與 caplaz 兩篇文章講的是社群 CoreML port（`mizorewww/laya-coreml`），不是官方發布。
- 使用者提到的「GGUF or ONNX」中，**GGUF 這條路不存在**：Laya 是 encoder 加客製 head，不是 decoder LLM。

## 2. 是否適合 Quoridor 走步選擇

### 結構性不合

- **選項數量**：9×9 Quoridor 一步的合法選擇是 pawn 移動（含 jump／diagonal，最多約 5–6 個）加上牆（最多 2×8×8=128 個，扣掉已擋住或會封死路徑的）。開局約 130 個。
  - Card 自承 choice 題「roughly 20+ options degrade」，Banking77 只有 0.425。
  - `serve.py` 的上限 `MAX_CHOICE_OPTIONS = 100`。
  - Option 會被截短：選項太多時，每個 option 被重新限制為 `max(4, (head_max_len-16)//n)` tokens。以 256 的 head budget 放 130 個選項，每個只剩約 4 tokens，前綴相同的選項（例如 `wall h e3` 與 `wall h e4`）可能塌縮成同一段 span，README 稱之為「collapsed options」。
  - 結論：必須先用 `shortlist`／`predict_tournament`（兩次 call 可處理最多 256 labels）或外部 engine 縮小候選。
- **沒有 search**：Quoridor 的強度主要來自最短路計算與牆的戰術 lookahead。單次分類等同於「沒有 MCTS 的 policy head」。可參考 SigmaQuoridor：它的專用 net 在不搜尋時 Elo 1225，加 400 sims 後 1776。Laya 是處理文字的通用 encoder，要從 ASCII 盤面學出空間推理，預期會比專用 CNN 弱，而且大 40 倍以上（此為推論）。
- **Ordinal／calibration 弱點**：`score` 是最弱的 primitive，模型出廠時 over-confident。這對遊戲影響不大，但可以看出它設計給客服分流這類任務。

### 若硬要做：編碼與微調

- **State 編碼**：用 JSON，例如 `{"me":"e1","opp":"e9","my_walls":10,"opp_walls":10,"walls":["h:c3","v:f5",...],"my_dist":8,"opp_dist":8,"board":"<9 行 ASCII>"}`。預先算好的最短路距離等特徵要放進 state，否則模型學不到。估計 200–400 tokens，可以放進 1024 的 context。
- **Question**：`{"move":{"type":"choice","instructions":"Pick the best move for 'me'.","criteria":{...top-K 候選...}}}`，K 取 8–16。候選由 Rust engine 產生並排序，選項文字要用短而互不相同的標籤。
- **資料**：用強 engine（SigmaQuoridor 或自寫的 alpha-beta）做 self-play，每個局面以 engine 的 best move 當 label（SFT／distillation），規模約 10^5–10^6 個局面。
- **微調方式**：官方路線是 full fine-tune，提供 Kaggle notebook。官方數據：2×T4 跑 4 epochs、約 30k questions，耗時 4–5 小時，並啟用 gradient checkpointing；也有 16 GB MacBook 的 MPS 腳本。另外 `fit()` 只在 frozen features 上訓練 logistic head。**LoRA／PEFT 官方沒有記載**。ModernBERT 是 HF transformers 模型，理論上可以接 PEFT，但客製 head 的相容性**未驗證**。
- **VRAM（估計）**：421M full FT 搭配 AdamW mixed precision，weights、grads 和兩份 Adam states 約 6.7 GB，再加 activations。在 1024 長度並開 checkpointing 的情況下，**24 GB 卡（RTX 4090／3090）就夠**。
- **GPU 時數與費用（估計）**：依官方 2×T4 的吞吐外推，100 萬次 sample-pass（例如 50 萬局面跑 2 epochs）在單張 RTX 4090 上約 10–20 小時。GPUtw 定價：RTX 4090 24GB **NT$22.33/hr**、RTX 3090 NT$11.09/hr、H100 80GB NT$105/hr（[pricing](https://gputw.ai/zh-TW/pricing)，2026-12-01 擷取）。換算約 NT$250–450，不含產生資料的 CPU 時間。

## 3. Browser inference

| 路線 | 可行性 | 說明 |
|---|---|---|
| GGUF + wllama／llama.cpp WASM | **不可行** | 沒有 Laya GGUF；wllama 跑的是 llama.cpp 的 causal LM，不支援 Laya 的 option-marker head。laya.cpp 沒有 WASM build |
| ONNX + onnxruntime-web | **可行（官方）** | `laya-ts` 已支援 browser，WebGPU 優先、WASM fallback。官方 web demo 首次下載「~1.3GB」，之後存在 CacheStorage |
| transformers.js | 不建議 | 它不認得 Laya head，等於要自己重寫 laya-ts |

**下載大小**（ONNX 匯出數字見 MODELS.md；其餘為推算）：
- fp32：約 1.57 GB
- fp16：約 0.84 GB（等同 safetensors 大小）
- int8 dynamic quant：約 0.42–0.45 GB（估計）
- q4：約 0.25 GB（估計）。社群 CoreML port 的 4-bit 與 6-bit 版本「failed the fidelity gate」沒有發布，所以低 bit 量化的品質風險有實證。

**記憶體限制**（[ORT large models](https://onnxruntime.ai/docs/tutorials/web/large-models.html)）：
- wasm32 上限 4 GB，Chrome 的 ArrayBuffer 約 2 GB。
- protobuf 上限 2 GB，要用 `externalData`。
- 1.57 GB 的 fp32 版本勉強能跑，但在手機或低階筆電上容易 OOM。

**每步延遲**：
- 官方數據：T4 GPU 每題 39.5 ms；M3 Max ANE 每題約 5 ms（96 tokens）；1024 tokens 約 91.7 ms。
- Browser（估計，未實測）：ModernBERT-large 處理約 400 tokens，大約需要 2×350M×400 ≈ 280 GFLOP。WASM SIMD 多執行緒一般筆電約 20–100 GFLOPS，所以**每步約 3–15 秒**；WebGPU 估計 **0.1–1 秒**。若用 tournament 要兩次 call，時間再加倍。

## 4. Determinism（browser 對 Rust server）

- **官方 parity 是 tolerance，不是 bit-exact**：laya-rust 的 CI 比對 option logits 容差 `1e-3`、softmax probabilities 容差 `1e-4`；laya.cpp 宣稱「numeric absolute error at most 0.0001」；laya-ts 的 exporter 驗證 torch vs ONNX 容差 1e-4。也就是說，作者本身沒有承諾 bit-identical。
- **差異來源**：
  - onnxruntime-web WASM 是把 native CPU engine 用 Emscripten 編譯，但 SIMD128 kernel 與 x86 AVX2/AVX-512 的 MLAS kernel 在 GEMM、reduction 的累加順序不同。
  - WebGPU 每家 GPU driver 的 shader 數值都不一樣，也曾有 WebGPU 與 CPU 輸出不一致的 bug 修正。
  - Thread 數、fp16 自動轉換（例如 CoreML EP 預設 fp16）也會造成差異。
  - 一個 395M 的 28 層 encoder 會累積誤差，只要兩個候選的 logit 差距小於約 1e-3 就可能翻轉。
- **後果**：server 重算 AI 走步時一旦不一致，transcript 的分支就整個不同，合法贏家會被拒絕（false negative）。反過來，如果 server 放寬標準，攻擊者可以在接近平手的步之間挑選。
- **緩解（若一定要用 NN）**：
  1. 只在 engine 產生的合法 top-K 中選。
  2. Greedy／argmax，並固定 tie-break（例如 logit 差 < ε 時選字典序最小的走步）。
  3. **Server 以「容忍接受」驗證**：transcript 中 AI 的走步 m，只要 `score(m) ≥ max − ε` 就接受。
  4. 量化成 int8 並**用 Rust 自寫純整數推論**（i32 accumulator 與 fixed-point requant），同一份 code 編成 WASM 與 native，才是真正的 bit-identical。ONNX Runtime 的 QLinear op 在不同平台的實作與 rounding 不保證一致（此項未查證）。對 421M 的 transformer 自寫整數推論，工程量很大。
- **對照組**：純整數的 search engine（沒有 float、沒有 time-based cutoff、單執行緒、固定 move ordering 與 tie-break），Rust 編成 `wasm32-unknown-unknown` 與 native 時，**bit-identical 有保證**（整數運算在 WASM 規格內是確定的）。

## 5. 替代方案比較

| 方案 | 強度 | 大小 | 每步延遲（browser） | Determinism | 工程量 |
|---|---|---|---|---|---|
| **A. Laya 微調**（ONNX + laya-ts / laya-onnx） | 未知，預期約等於或低於「無 search 的 policy net」；選項多時會退化 | 0.42–1.57 GB | WASM 數秒；WebGPU 約 0.1–1 s（估計） | 差（只到 tolerance） | 高：資料生成、微調、匯出、量化、容忍驗證 |
| **B. SigmaQuoridor 式 AlphaZero net**（MIT，[repo](https://github.com/bartolomeo3000/SigmaQuoridor)） | 強：raw net 就能贏 gorisanson 的 MCTS AI，加 100–400 sims 後更強 | 9×9 `best.onnx` **11.7 MB**（128 filters × 10 res blocks） | 已有 onnxruntime-web 線上 demo，可調 1–5000 sims | 用 ORT float 時同樣只到 tolerance；改成 int8 並用 Rust 自寫 CNN 推論可達 bit-exact | 中：可直接拿 MIT 權重；用整數重寫推論約 1–2 週（估計） |
| **C. Rust 純 search engine**（alpha-beta＋最短路 eval，或 MCTS 搭配 deterministic PRNG） | 可調：depth 1 到 4–6 已經能打敗多數人類；用 node budget 調難度 | 約 100–300 KB WASM | ms 到數百 ms | **完美 bit-identical** | 低到中：一套 crate 兩個 target，server 直接 link 同一個 crate |

SigmaQuoridor 的訓練成本可供參考：RTX 5070 Ti 加 7800X3D，全程 35.7 小時（27.2 小時 self-play、8.4 小時訓練）。也就是說，自己從零訓練一個 Quoridor 專用 net 的成本與 Laya 微調差不多，但產出小 70 倍以上，而且更強。

## 6. 建議（三個難度）

核心原則：**AI 的走步必須是 transcript 加上公開 seed 的純函數，而且 browser 與 server 執行的是同一份 Rust code。**

- **共用 crate `quoridor-core`**：rules、合法步、BFS 最短路，全部用整數。編成 `wasm-bindgen` 給前端，也編成 native 給 Pingora server。驗證時 server 重播 transcript，每一手都斷言 AI 走步一致。
- **新手**：1-ply greedy，以 `opp_dist − my_dist` 作為 eval。用 deterministic PRNG（例如 SplitMix64，seed = server 發的 game_id 與 ply 的 hash）以固定機率選次佳步，讓它「會犯錯」。
- **老手**：alpha-beta depth 2–3，eval 為路徑差加上剩餘牆數，並固定 move ordering。
- **地獄**：iterative deepening alpha-beta 或 MCTS，**以固定 node／simulation 數截止（絕對不能用 wall-clock 截止）**，transposition table 要用 deterministic 的 Zobrist key 與 replacement 規則。
  - 想要 NN 的話：把 SigmaQuoridor 9×9 權重（MIT，要保留 license）量化成 int8，用 Rust 自寫整數 CNN 推論當作 policy／value prior，再搭配固定 sims 數的 MCTS（無 Dirichlet noise，argmax visits，tie-break 用 move index）。
  - CTF 設計提醒：AI 完全在前端執行，選手可以拿到 WASM 或權重，離線搜尋出必勝線，這通常正是預期的解法路徑。難度要以「離線搜尋可解但不 trivial」來調整。
- **Laya 的定位**：若使用者堅持要「Laya」品牌，建議只在**不影響驗證的地方**使用，例如在新手模式解說或「AI 嘴砲」，或做離線分析工具。不要把 421M 的 float 模型放進地獄的驗證鏈。如果一定要放，必須搭配 top-K 候選與 server 的 ε 容忍驗證，並接受首次載入 0.4–1.6 GB 與每步數秒的代價。

## 未能驗證／不確定事項

- 沒有任何人公開過 Laya 在棋類或空間推理任務上的成績。對 Quoridor 強度的判斷是推論。
- Laya 是否能用 LoRA／PEFT 微調、int8／q4 ONNX 量化後的精度損失，官方都沒有文件。
- Browser 每步延遲是 FLOP 推算，沒有實測；SigmaQuoridor 在 browser 的實測速度也沒有量。
- onnxruntime-web WASM 與 native `ort` 的實際差異大小沒有實測；找不到專門討論 WASM 與 native 數值差異的官方 issue，只有 WebGPU 與 CPU 的 bug 修正紀錄。
- laya.cpp 的權重檔格式沒有確認（README 沒有提到 GGUF）。
- ModernBERT-large 的授權依常識判斷為 Apache-2.0，這次沒有開 card 確認。
- GPUtw 的價格是 2026-12-01 的頁面快照，可能變動。

## 來源

- https://huggingface.co/convaiinnovations/laya
- https://huggingface.co/api/models/convaiinnovations/laya
- https://github.com/NandhaKishorM/laya （README、`laya-ts/README.md`、`laya-rust/README.md`、`laya-rust/MODELS.md`）
- https://github.com/lkarlslund/laya.cpp
- https://themenonlab.blog/blog/laya-coreml-neural-engine-local-decisions/
- https://laya.tools/laya-core-ml
- https://www.caplaz.com/laya-coreml-neural-engine/
- https://github.com/bartolomeo3000/SigmaQuoridor
- https://onnxruntime.ai/docs/tutorials/web/large-models.html
- https://opensource.microsoft.com/blog/2021/09/02/onnx-runtime-web-running-your-machine-learning-model-in-browser/
- https://gputw.ai/zh-TW/pricing 、https://docs.gputw.ai
