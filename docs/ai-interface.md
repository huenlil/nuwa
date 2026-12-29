# AI 接口（L3 方向層）

Nuwa 的 AI 只決定**行為方向**，不逐步控制小人：

- **L3（LLM）**：低頻設定方向（目標＋專注動作＋理由）。
- **L2（Utility AI）**：把方向模擬成日常工作；生存需求永遠優先。
- **玩家介入**：直接命令／清除方向／手動觸發 AI 更新，方向被取代時事件可見。
- **決策反查**：每次 AI 決策（成功或 fallback）都進 audit，除錯視窗與角色
  inspector 顯示目標、理由與原始回應摘要。

核心（Rust）不做網路 I/O：`step()` 只在觸發點把請求排入佇列，host 負責
HTTP，結果交回 core 驗證。這保持模擬 deterministic、replay 不需重跑 LLM。

## 本地模型接法

介面是 OpenAI-compatible `POST /v1/chat/completions`，本地模型免 API key。

### Ollama

```bash
ollama serve
ollama pull qwen3:8b        # 任一模型
```

遊戲內 AI 面板：Endpoint `http://localhost:11434/v1`，模型填 `qwen3:8b`，
勾「啟用 AI 方向」→ 儲存 → 測試連線 → 全體更新方向。

### LM Studio

啟動 Local Server（預設 port 1234），載入模型。Endpoint
`http://localhost:1234/v1`，模型填 LM Studio 顯示的 model id。

### 其他

llama.cpp `llama-server`、vLLM、LocalAI 等 OpenAI-compatible 服務同理。
雲端 HTTPS endpoint 目前 core std HTTP 不支援（無 TLS stack），會明確
報錯並 fallback；請用本地模型或本地反向代理轉 http。

### 環境變數（web server 版可選）

```bash
NUWA_AI_ENDPOINT=http://localhost:11434/v1 \
NUWA_AI_MODEL=qwen3:8b \
cargo run --bin web
```

`NUWA_AI_API_KEY`、`NUWA_AI_TIMEOUT_MS` 亦可。未設則用遊戲內 AI 面板
（設定存瀏覽器 localStorage，api_key 不進 snapshot／存檔）。

## 兩種 client 的呼叫路徑與 CORS

| Client | 誰呼叫模型 | CORS |
|---|---|---|
| web server 版（`cargo run --bin web`） | core server 的 worker thread 代呼叫，逐一處理、不阻塞模擬 | 無（server 對 server） |
| Pages 版（WASM 靜態） | 瀏覽器 `fetch` 直呼本地模型 | **需要**本地模型允許此 origin |

Pages 版 CORS 設定：

- Ollama：啟動前設 `OLLAMA_ORIGINS=https://<你的-pages-網域>`（或 `*` 僅限本機測試）。
- LM Studio：Local Server 設定開啟 CORS。

CORS 被擋時請求失敗，方向自動 fallback 預設方向，audit 會記錄錯誤。

## 觸發點（五個）

1. **每日早晨** 07:00 全體更新方向。
2. **重大事件**：科技解鎖（全體）、小人餓死（附近目擊者，知識邊界）。
3. **玩家手動**：AI 面板「選中角色／全體更新方向」、角色卡「AI 更新方向」。
4. **承諾**：到期前 150 tick 提醒 promiser；履行／違約通知雙方。
5. **心情崩潰**：mood 跌破 critical 門檻。

自動觸發有去重與冷卻（同角色同原因 150 tick），佇列逐一處理，本地模型
慢也不會卡住模擬。AI 未啟用時不排自動觸發；手動觸發會用預設（mock）方向。

## Prompt 與知識邊界

Prompt 以玩家語言組裝（繁中／英文依 locale）。Observation **只含該角色
親自知道的資訊**：

- 自身需求、性格、技能、特質、目前工作與方向、工作優先級、作息；
- `known_stock`：上次在儲物區／終端覆蓋內看到的庫存（**不是**全域真相）；
- 個人知識話題（目擊／八卦得知）、附近定居者與對其關係、自己參與的承諾；
- 可用工具清單（Action Registry 自動暴露，mod 動作自動出現）。

未目擊事件、他人需求、全域庫存不會進 prompt，AI 不能讓角色說出它不可能
知道的事。

## Intent schema（模型回覆）

只回覆一個 JSON 物件（容忍 markdown fence 與前後雜訊文字）：

```json
{"goal": "先囤木材蓋小木屋", "focus_action": "core:chop", "rationale": "木材不足以施工"}
```

| 欄位 | 規則 |
|---|---|
| `goal` | 必填，≤120 字，玩家語言一句話目標（亦接受 `goal_key` i18n key） |
| `focus_action` | 工具清單中的 name 或 `null`；不在清單內整筆拒絕（亦接受 `focus`／`action`） |
| `rationale` | 選填，≤300 字，顯示於 inspector／除錯視窗 |

驗證失敗、timeout、HTTP 錯誤、連線失敗 → **fallback MockL3 預設方向**，
audit 記錄 `status=fallback` 與錯誤，小人不會沒方向。原始回應摘要截 240 字
保存於方向與 audit 供反查。

## API（core）

- `AiConfig { enabled, endpoint, model, api_key, timeout_ms, temperature }`
  （`api_key` skip_serializing：不進 snapshot／save）
- `Sim::set_ai_config` / `queue_ai_manual(pawn_id?)` / `take_ai_requests(n)`
  / `apply_ai_result(id, content|error, model)` / `apply_ai_cmd(json)`
  （web `POST /ai/config`、`/ai/manual`、`/ai/test`；Pages WASM
  `{"type":"ai","op":"config|manual|result"}`）
- `OpenAiCompatibleProvider::chat(messages)` / `test_connection()`
  （std TcpStream，支援 chunked、Bearer key、timeout 1–120 秒）
- `parse_ai_direction(content, valid_actions)` intent 驗證
- Snapshot `ai: { config（無 key）, pending, requests（含 messages）,
  audit }`；角色 `direction` 含 rationale／raw_summary／trigger／model。

## 方向如何影響小人（2026-12-29 強化）

舊版方向排在非生存需求之後，且庫存一達生產目標就「已滿足」失效，
看起來像沒作用。現在 L2 優先序：生存（睡/吃）→ **方向焦點** →
非危急需求/娛樂時段/自主工作；玩家指定（designation）與直接命令
仍優先，Work 面板禁用該工作群組時方向不驅動。方向持續生產到
庫存達「生產目標 × `params.ai.direction_target_multiplier`（預設 4）」
才暫停。派工時方向生效中的小人對無關工作排最後（無人可用時仍會接）。

可見化：小人列 🧭＋焦點工作；inspector「方向影響」顯示狀態
（生效中/已達目標/被禁用/缺材料/生存需求優先）與庫存→目標；
選取目標線紫色＋「🧭方向·工作」；決策反查標 🧭方向影響
（`DecisionRecord.direction_influence`，只記真的由方向驅動的選擇）。
Snapshot 每人 `direction_effect {status, focus, target_stock, stock,
driving}`，`job_target.via_direction`。

## AI 聊天（社交台詞）

社交完成時先依話題池說一句模板台詞（不阻塞），AI 啟用且通過節流
（`params.ai`：`chat_cooldown_ticks` 900、`chat_probability` 0.6、
`chat_max_pending` 2；方向請求永遠排在聊天前）才排 `kind:"chat"`
請求；模型回覆驗證後（純文字或 `{"line":...}`，去引號/旁白、≤80 字）
取代對話泡泡並寫入 `social_log`（inspector 最近社交、🤖 標示 AI 台詞，
💬 為模板）。失敗保留模板台詞，audit 記 fallback。

話題池依該角色親自知道/感受的選：需求（餓/累/孤單/無聊/不安）、
已知庫存短缺、方向目標、承諾、與對話對象的關係、已知話題、季節/夜晚；
加權隨機且不連續重複，舊世界只是低權重之一。Chat prompt 含性格、
話題、對象與關係、自己最近說過的話（避免重複）、知識邊界 observation；
只回一句口語台詞。`parse_ai_chat_line(content)` 為驗證入口。
