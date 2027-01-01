# PROGRESS.md — Nuwa 總進度看板與多 AI TODO List

> **狀態圖例**：`[x]` 已完成並 commit｜`[~]` 進行中／工作區已修改未 commit｜`[ ]` 待辦｜`[!]` 阻塞｜`[Z]` 延後至最後階段（音效）  
> **協作規則**：詳見 [AGENTS.md](AGENTS.md)。認領任務時請填入 `owner` 與預計觸碰檔案，避免平行 AI 撞檔。  
> **最後更新**：2026-12-31（補齊 `wall_wood`/`wall_stone`/`wall_metal`、`mood.*`、`condition.*`、`action.core:*`/`icon.action.core:*` 與派系訴求 detail 翻譯：`client` 1,538 keys；稽核與雙語 smoke test 通過並重匯出 `dist/nuwa-client.exe`，尚未 push）

---

## 1. 目前狀態快照（Active Workspace WIP）

- **Git 分支**：`master`（本地超前 origin，尚未 push）
- **Commit 分組規範**：同組功能（連同該功能更新的進度追蹤）可一起 commit；非同組功能與純規格／規範文件分開 commit（詳見 [AGENTS.md](AGENTS.md)）。
- **本批已完成**：
  - `T-I18N-02`（i18n 漏譯補齊）：補齊 `structure.wall_wood`/`wall_stone`/`wall_metal`/`tree`、`prefab.cabin2`/`workshop`、12 筆 `mood.*`、`condition.missing_arm`/`missing_leg`、`weapon.unarmed`、4 筆 `action.core:*` 與 9 筆 `icon.action.core:*`（`client/locales/{zh-Hant,en}.json` 達 **1,538 keys**），清理 `ui.s0127`–`ui.s0129` snake_case 字樣，並將派系訴求明細改以 `I18n.demand_name()` 格式化取代 raw `medical_care 0/3`。
  - `T-I18N-01`（全域 i18n 外置與雙端同步）：移除 `client/*.gd` 所有硬編碼中文字串與重複對照表（`client/locales/{zh-Hant,en}.json` 共 **1,504 keys**，`0` CJK in `en.json`、`0` 硬編碼中文於 `client/**/*.gd`）；`core/locales/{zh-Hant,en}.json` 補齊至 **547 keys**；`serve.rs` 新增 `set_locale` 指令，client 連線／切換語言即時同步並重繪 HUD、建置列、底列與研究視窗；修復未翻譯的房間名稱（`room.*`）、性格（`personality.*`）、傷口部位（`body_part.*`）與 core 錯誤訊息（`translate_core_error`）。
  - `T-UI-06`（`M-02`, `M-03`）：工作視窗升級為雙分頁 — **工作優先級矩陣**（`#EFE6D8` 隔行底色、頭像＋情緒點、`1–4`/`✕` 視覺層級＋勾選模式切換）與 **日程表 (24h)**（深木／靛藍／暖橘／苔綠畫筆、拖曳刷塗、日夜班預設）。
  - `T-UI-07`（`M-08`, `M-09`, `R-01`, `T-02`, `S-03`）：倉庫三大分類外框卡＋`item_*.png` 圖示＋趨勢 Badge、建築／預製視窗分類卡片＋鎖頭 `0.55`、地塊資訊藍圖詳情卡（施工進度條＋材料交付進度＋電網供電 Badge），並核對 `S-03` 已含 `render_scale` 與 `particle_density`。
  - [docs/ui-spec-progress-matrix.md](docs/ui-spec-progress-matrix.md) 達成 **65 / 65 ✅（0 🟡 / 0 ❌）**。
- **驗證狀態**：`client/**/*.gd` 硬編碼中文 `0` 筆；雙端 JSON key／format parity 100%；`--check-only` exit 0（0 errors）；雙語 smoke test `SMOKE_I18N_PASS`；`cargo test --lib` **127/127 通過**；兩份 release 執行檔已重新建置／匯出。

---

## 2. 優先順序 TODO Backlog（多 AI 可認領）

### P0 — 立即收尾與驗證

| 狀態 | ID | 任務 | Owner | 相關檔案 | 驗收標準 |
|:---:|---|---|---|---|---|
| `[x]` | `T-REL-01` | 覆蓋匯出最新 `dist/nuwa-client.exe` 與 `dist/nuwa-core-serve.exe`（已含河流、涉水過河、6 分頁、夜晚光影、作物與物資分格、死亡狀態清理） | 已完成 | `dist/nuwa-client.exe`, `dist/nuwa-core-serve.exe` | 兩者皆 exit 0、無鎖定殘留 |
| `[x]` | `T-REL-02` | 更新 [docs/ui-spec-progress-matrix.md](docs/ui-spec-progress-matrix.md) 的 `N-01`–`N-05` 與 6 分頁狀態為 `✅` | 已完成 | `docs/ui-spec-progress-matrix.md` | 隨功能 commit 同步完成（34/58 ✅） |

### P1 — UI Spec v3 對齊（詳細表見 [docs/ui-spec-progress-matrix.md](docs/ui-spec-progress-matrix.md)）

| 狀態 | ID | 任務（對應矩陣 ID） | Owner | 相關檔案 | 驗收標準 |
|:---:|---|---|---|---|---|
| `[x]` | `T-UI-01` | Phase 1：所有浮動視窗統一內建 `#2E2924` 深炭木標題列（`W-06`, `T-03`, `R-02`） | 已完成 | `client/nuwa_window.gd`, `client/main.gd` | 僅頂部圓角、淺字 `#F0E8DC`、可拖曳＋關閉鈕 |
| `[x]` | `T-UI-02` | Phase 1：清除 `main.gd` 內 64+ 處系統彩色 Emoji，改用單色向量／和風圖示（`R-03`），並將共用 `_make_badge()` 全面套用至狀態／工作站（`R-04`） | 已完成 | `client/main.gd`, `client/i18n_data.gd`, `client/locales/*` | 掃描 0 筆彩色 Emoji，狀態／工作站皆用 Badge |
| `[x]` | `T-UI-03` | Phase 1：頂部資源條移除 `#0–#7`、`停電#0.0` 等內部編號（`H-02`），警報列過濾一般命令取消 Log（`H-03`） | 已完成 | `client/main.gd` | 停電彙總成精簡膠囊，警報僅含需注意事件 |
| `[x]` | `T-UI-04` | Phase 2：**Pawn Inspector v3 重構**：`360×440`、固定 Header `≤88px`、置頂 Status Banner（Now 進度條／Next／危急膠囊／大方向切換）、4 分頁（需求｜健康＋疾病免疫雙條｜裝備｜技能 2×6＋折疊 AI）（`P-01`–`P-07`） | 已完成 | `client/main.gd` | 符合 `Godot_spec.md` §6.2 第 1 點 |
| `[x]` | `T-UI-05` | Phase 3：生產視窗補訂單 `ProgressBar`、圓角顏色 Badge、原料→產出雙邊 `item_*.png` 圖示、未解鎖 `0.55` 透明度（`PR-03`–`PR-05`, `R-05`） | 已完成 | `client/main.gd` | 無文字括號堆砌，進度可視化 |
| `[x]` | `T-UI-06` | Phase 3：工作優先級矩陣補 `#EFE6D8` 隔行底色、頭像／情緒點、`1–4`/`✕` 視覺強弱層級，並整合 24h 日程表色帶拖曳刷塗（`M-02`, `M-03`） | 已完成 | `client/main.gd` | 數字 `1–4` 顏色層級分明、日程表支援點擊／拖曳刷塗 |
| `[x]` | `T-UI-08` | 最終收尾修正規格（見 `Godot_spec.md` §4–§6（polish 規格已整併））：全域 i18n 清內部 ID、深炭木標題列 `#F0E8DC` 對比、Pawn Inspector 4 分頁重組（狀態/裝備/技能/AI）、錨定物件資訊卡、小地圖復位與離線 AI Log 降噪 | 已完成 | `client/main.gd`, `client/i18n_data.gd`, `client/nuwa_window.gd`, `core/src/lib.rs` | `POL-01`–`POL-07` 全數達成（65/65 ✅） |
| `[x]` | `T-UI-07` | Phase 3：倉庫分類卡片＋`item_*.png` 圖示（`M-08`）、建築／預製卡片化、藍圖詳情卡（`M-09`）、確認設定選單渲染倍率與粒子密度（`S-03`） | 已完成 | `client/main.gd` | 倉庫／藍圖與設定對齊 `Godot_spec.md` §6.2 / §7.3 |

### P2 — 美術素材補齊（詳細表見 [docs/asset-object-matrix.md](docs/asset-object-matrix.md)）

| 狀態 | ID | 任務 | Owner | 相關檔案 | 驗收標準 |
|:---:|---|---|---|---|---|
| `[x]` | `T-ART-01` | Phase A：補齊 `tree_bamboo.png`、`res_stone.png`、`hostile_raider.png` 與 3 種農作物（`potato`/`rice`/`herb` 成長階段圖） | 已完成 | `client/assets/*`, `client/world_25d.gd`, `client/main.gd` | 消除世界自然物件與敵人程式假圖（全數手繪 PNG 接線） |
| `[x]` | `T-ART-02` | Phase B：核心高能見度建築／家具 PNG（`bed`, `sleeping_bag`, `campfire`, `chess_table`, `stove`, `crafting_bench`, `research_bench`, `well`, `water_tank`, `solar_panel`, `battery` 等 20 座＋`obj_caravan.png`＋`item_sleeping_bag.png`） | 已完成 | `client/assets/*`, `client/world_25d.gd`, `client/main.gd` | 2D / 2.5D 一致顯示並更新矩陣 |
| `[x]` | `T-ART-03` | 微調：`item_milk.png` 重繪為無耳玻璃牛奶瓶，徹底移除白塊 | 已完成 | `client/assets/item_milk.png` | 綠底檢視無白塊、瓶身完整 |

| `[x]` | `T-DOC-01` | 文件整理包 1+4+5：spec 升版 ADR-28、production-chains/asset matrix 更新、Godot_spec 補 12/31 規格 | Muse | `docs/spec.md`, `docs/production-chains.md`, `docs/asset-object-matrix.md`, `docs/Godot_spec.md`, `PROGRESS.md`, `session.md` | 過時敘述清零、殘留 spec 檔刪除清單列明 |

### P2 — 核心玩法與效能

| 狀態 | ID | 任務 | Owner | 相關檔案 | 驗收標準 |
|:---:|---|---|---|---|---|
| `[x]` | `T-SURV-01` | 小人自主生存一週：8 人無干預 7 天需求不崩 | Muse | `core/src/lib.rs`, `core/src/bin/perf.rs`, `mods/core-params/params.json` | 兩 seed 7 天無死亡/倒地、需求不長期貼0、食物淨水不長期歸零 |
| `[x]` | `T-UI-09` | Inspector 分頁實跑驗證/修正（§6.2.1）＋web 觸控（拖曳/pinch/長按） | Muse | `client/main.gd`, `web/index.html`, `web/pages-index.html`, `web/harness.mjs` | 截圖狀態+技能頁、harness touch 斷言通過 |
| `[x]` | `T-DEC-01` | 2026-12-31 決策落地：inspector 400×520 改 spec、roadmap 排序、拆 crate 規劃、decisions 記錄、cabin 預接線 | Muse | `docs/Godot_spec.md`, `docs/ui-spec-progress-matrix.md`, `docs/decisions.md`, `PROGRESS.md`, `session.md`, `core/src/lib.rs` | cabin 建成 lamp/heater 同電網 test 通過 |
| `[x]` | `T-CORE-02` | 開場 3 人選人 core（Hu 決策）：`load_characters_selected` 預設前 3／指定 ids、Pawn `char_index`/`char_id`、snapshot `character_pool`、`new_game` 帶 `characters`、perf survival pop 參數 | Muse (core) | `core/src/lib.rs`, `core/src/bin/serve.rs`, `core/src/bin/web.rs`, `core/src/bin/perf.rs`, `PROGRESS.md`, `session.md` | 未知 id Err 且不換 sim；舊 8 人存檔 roundtrip；`cargo test --lib` 全套；3 人 survival 7 天兩 seed |
| `[x]` | `T-UI-10` | 開場 3 人選人 UI（Hu 決策，接 T-CORE-02）：Godot 主選單「新聚落」→8 人卡勾恰好 3／隨機／確認送 `new_game{seed,characters}`；client sprite 改 `pawn.char_index`（缺欄 fallback 舊邏輯，world_25d 同步）；web 兩版同等選人 UI＋sprite char_index；harness 選人/char_index 斷言 | Muse | `client/main.gd`, `client/world_25d.gd`, `client/locales/{zh-Hant,en}.json`, `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | Godot headless+xvfb+serve 選人截圖無 script error；`--skip-main-menu` 不受影響；node --check；harness 兩版 ALL OK |
| `[x]` | `T-WEB-01` | web 兩版內嵌 base64 圖拆至 `web/assets-js/` 多檔（每檔 <800KB）script src 載入；web.rs serve 靜態檔；pages.yml 複製 assets-js（本地改＋完整新檔交 Hu 手動上傳） | Muse | `web/index.html`, `web/pages-index.html`, `web/assets-js/*`, `web/harness.mjs`, `core/src/bin/web.rs`, `.github/workflows/pages.yml`, `PROGRESS.md`, `session.md` | 128 char frames 數量不變、harness 兩版 ALL OK、HTML/assets-js 大小量測 |
| `[x]` | `T-CORE-03` | raid 依存活人數縮放（Hu 拍板）：params.combat 縮放參數、spawn_raid 依 alive 人數計算 wolves/raiders、3 人 survival 7 天兩 seed 無倒地 | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `PROGRESS.md`, `session.md` | 不同人數波次組成 test；perf survival 3 人兩 seed；cargo test --lib |

| `[x]` | `T-CORE-04` | 修 3 人平穩（Hu 核准）：safety 模型（營地/室內不衰減、半徑/衰減參數化）＋生產目標 per-capita | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `PROGRESS.md`, `session.md` | perf survival 1/3/4/8/16 人 7 天；3 人 mood crisis 大幅下降、淨水歸零下降、8 人不退步；cargo test --lib 全套 |
| `[x]` | `T-WEB-02` | web inspector 分頁（狀態/裝備/技能/AI，同 Godot）＋iPad HUD 全顯示（viewport/dvh/safe-area、pawnbar/庫存/事件/inspector 不重疊） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs` | harness 兩版 ALL OK（含分頁/viewport 斷言）；node --check |
| `[x]` | `T-CORE-05` | 敵對感知（Hu）：hostile 視野半徑+LOS、未發現搜索遊蕩、失去目標回搜索、夜間/室內修正 | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `PROGRESS.md`, `session.md` | 視野外不朝玩家/進入視野追擊/失去停止 test；cargo test；perf survival 3 人 |
| `[x]` | `T-CORE-06` | 天氣/溫度行為（Hu）：雨雪低溫避室內、暴露健康代價、衣物保暖參數化 | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `PROGRESS.md`, `session.md` | 雨天偏好室內/低溫無保暖受影響/heater 回暖 test；perf survival 不退步 |
| `[x]` | `T-CORE-07` | 防禦建設（Hu 核准）：沙包掩體/陷阱/砲塔（供電+彈藥） | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `client/main.gd`, `client/world_25d.gd`, `web/index.html`, `web/pages-index.html`, locales, `docs/asset-object-matrix.md` | 沙包掩體/陷阱觸發/砲塔射擊無電無彈 test；cargo test 全套；perf survival 3 人 |
| `[x]` | `T-WEB-03` | web inspector 分頁過濾修正（Hu）：狀態頁混入裝備內容 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs` | 狀態頁不含衣物/武器/義肢、裝備頁含；harness 斷言；node --check |
| `[x]` | `T-WEB-04` | web 選單/HUD 全面修復（Hu「一堆選單問題」iPad 橫向）：選單自訂面板限高、所有彈出面板不超 viewport/不重疊/關閉鈕可見、bottombar/topbar/pawnbar 溢出、觸控點擊區與面板外關閉 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs` | harness 面板尺寸/定位斷言；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-05` | web inspector 尺寸/視窗（Hu「人物資訊選單太大在右側又一堆視窗」）：面板縮小（iPad 橫向 ≤1/3 寬）、與 events/minimap/時鐘不重疊、同時只開一個資訊視窗、可收合 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs` | harness 尺寸邏輯斷言；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-06` | web HUD 左右平衡（Hu「左側空間要利用」）：inspector 移左欄、events/minimap/其他庫存/時鐘右欄、地圖中央最大化 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs` | harness 定位斷言；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-07` | web 資訊卡改 popup（Hu「地形跟物品應該是在點擊時候pop up」＋「上方人物資訊空間也佔太多了」）：地形/物品/物件/敵對點擊浮動卡（近點擊、clamp viewport）、再點同一格/Esc/✕/開面板/選小人關閉、小人 inspector 維持左欄分頁且不被物件卡覆寫、移除常駐地形資訊欄；pawnbar 卡 92×64→76×44（名字12px/心情條4px/動作10px）、inspector top152→122 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness popup 斷言；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-08` | web 新聚落入口（Hu「你覺得這個應該是直接顯示的喔」）：bottombar 移除「新聚落」，移入設定「遊戲」分頁（新聚落/重新開始＋確認防誤觸） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 斷言 bottombar 無新聚落、設定遊戲分頁含入口與確認；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-09` | web UI 全面 review（Hu「你要不要整個review一次」）：iPad 橫向+桌面逐項 HUD/選單/面板/popup/inspector/bars/minimap/events/時鐘/選人/設定分頁，小修直接修、大改列清單 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 斷言；node --check；兩版 ALL OK；已修/待決清單 |
| `[x]` | `T-WEB-10` | web topbar 精簡（Hu「上方那排也是，為何要列一堆」＋「食物移上去顯示細節」）：只留食物/飲水/人口/電力警示（敵對警示），其餘收資源 popup；chip hover/點擊顯示組成/人均天數/警示門檻 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-62 兩版 173 checks ALL OK；node --check；未 push、未真機 |
| `[x]` | `T-WEB-11` | web topbar 移除世界種子（Hu「為啥要顯示世界種子」）：種子只在設定種子分頁，人口 chip 細節不帶種子 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 斷言 topbar/人口細節無種子、設定種子分頁保留；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-12` | web 選單/UI 繼續整理（Hu「你還是先把選單跟UI整理」）：History 實作面板（事件/決策紀錄，與 events 整合）、bottombar 14 鈕分組（建造/管理/世界，設定 sticky）、events 預設只顯示警示數點擊展開、全 HUD 常駐佔位/重疊再掃 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-62 兩版 173 checks ALL OK；node --check；未 push、未真機 |
| `[x]` | `T-WEB-13` | web 時鐘精簡（Hu「時間季節tick 速度」多餘常駐）：只留第 N 天＋時段圖示＋速度控制，移除 tick 數字，季節/天氣/溫度改 hover 細節 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-62 兩版 173 checks ALL OK；node --check；未 push、未真機 |
| `[x]` | `T-WEB-14` | web 時鐘移 topbar（Hu「這些精簡後移到top bar」）：時段圖示＋第 N 天＋速度控制移入 survivalbar 右端，移除右下 clockbar 常駐，inspector/topbar bottom 132→66 回收空間 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-62 兩版 173 checks ALL OK；node --check；未 push、未真機 |
| `[x]` | `T-WEB-15` | web 全 UI 移除 tick 顯示（Hu「Tick這種玩家根本不該知道的」）：歷史/事件/遠征/貿易/派系/分工/難民期限/再生重置全改 fmtDayTime（第N天 HH:00）/fmtDur（約X天/小時），debug 除錯分頁除外 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-62 兩版 173 checks ALL OK；node --check；未 push、未真機 |
| `[x]` | `T-DOC-02` | matrix 同步（Hu 核准）：ui-spec-progress/asset-object/colonist-needs 三份 matrix 同步至 2026-12-31 現況（T-WEB-02~15、Godot minimap/解析度、inspector 400×520、選人、防禦/衛生 PNG 缺口、16 幀/128 frames、safety 營地/人均目標/shelter/失溫中暑），每項標狀態與證據 | Muse | `docs/ui-spec-progress-matrix.md`, `docs/asset-object-matrix.md`, `docs/colonist-needs-priority-matrix.md`, `PROGRESS.md`, `session.md` | 三份 matrix 與 PROGRESS/session 現況一致、缺口誠實標、未 push |
| `[x]` | `T-DOC-03` | RW 第一月系統對照文件（Hu）：docs/rw-first-month-comparison.md 逐系統對照 Nuwa 現況 | Muse | `docs/rw-first-month-comparison.md`, `PROGRESS.md`, `session.md` | 15 系統有/部分/缺＋數值差異；未 push |
| `[x]` | `T-DOC-04` | 科技樹規劃（Hu「科技樹先規劃吧」）：docs/tech-tree-plan.md 5 階 42 科技（生存8/基礎設施10/舊世界復原10/自動化8/新文明6），每科技成本/前置/解鎖/碎片領域，RW 量級對照，第一月節奏，實作分期 A–D；只規劃不實作 | Muse | `docs/tech-tree-plan.md`, `PROGRESS.md`, `session.md` | 5 階全表＋RW 對照＋第一月節奏＋待拍板 4 項；未 push |
| `[x]` | `T-UI-11` | UI 繼續改善（Hu「繼續吧」）：Godot/web 設定分頁一致化、選人卡英文背景 slug 修復、inspector 疾病雙條截圖驗證、minimap 尺寸策略文件化 | Muse | `client/main.gd`, `client/locales/*`, `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `docs/ui-spec.md`, `docs/ui-spec-progress-matrix.md`, `PROGRESS.md`, `session.md` | harness/node --check/Godot check；疾病雙條截圖 |
| `[x]` | `T-WEB-16` | web popup 分兩區（Hu）：上區選定物品/物件、下區地形/溫度/環境，視覺分隔 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs` | harness 斷言；兩版 ALL OK |
| `[x]` | `T-WEB-17` | web bottombar 精簡（Hu「底下還是太多」）：常駐只留建造/管理/世界/設定 4 鈕，分組鈕向上展開子選單（原 13 功能鈕全保留於子選單，選單自訂顯示/順序相容），選項目/Esc/開面板自動收合 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-17 斷言；node --check；兩版 ALL OK（130 checks） |
| `[x]` | `T-WEB-18` | AI/debug 入口只在設定（Hu「Ai debug 應該都在設定裡面」）：web 兩版確認無 bottombar/其他入口（僅設定 AI/除錯分頁）；Godot 底列移除 ai/debug（MENU_DEFS），設定已有 AI 分頁與除錯分頁開啟鈕，debug handler 改開設定除錯分頁 | Muse | `client/i18n_data.gd`, `client/main.gd`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-18 斷言兩版 ALL OK；Godot check-only main/i18n_data 通過 |
| `[x]` | `T-WEB-19` | web 指令第一層（Hu「指令是常用的吧」+「使用率高的才該在第一層常駐」）：常用指定工具（砍樹/採集/開採/取水/搬運/播種/收穫/拆除/取消）圖示鈕常駐 bottombar 第一層（.orderbar，setBpMode designate:*、syncOrderBtns 同步選中態），分組鈕保留建造/管理/世界/設定，低頻指定（維修/滅火）留建造→指定；原則寫入 ui-spec | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `docs/ui-spec.md`, `PROGRESS.md`, `session.md` | harness T-WEB-19 斷言；node --check；兩版 ALL OK |
| `[x]` | `T-UI-12` | Godot HUD 第一層掃描（Hu「為何你的還有倉庫跟字型調整」+「其他物品還是有」+「Pot saw」）：移除常駐倉庫總覽鈕與 A-/A+ 字型鈕（字型只在設定顯示分頁，既有滑桿）；資源標籤點擊展開倉庫；其他庫存面板預設隱藏（鍋具/鋸子等工具只在點擊展開的倉庫/資源細節）；空警示面板不常駐；時鐘移除 Tick 顯示。web 資源 popup 預設隱藏確認（T-WEB-20） | Muse | `client/main.gd`, `client/locales/*`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | Godot check-only 通過；xvfb 截圖確認無倉庫/A±/其他庫存/Tick；harness 兩版 ALL OK |
| `[x]` | `T-WEB-21` | web 教學卡不常駐（Hu「那個教學一直顯示很煩」）：預設不自動顯示，首次一次性可關閉且 localStorage 記住不再顯示，只在設定教學分頁開啟 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-21 斷言；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-22` | web minimap 右上＋提醒接下方（Hu 佈局）：minimap 移右上（my=44），警示 badge 接 minimap 下方（top:160） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-22 斷言；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-23` | web HUD 背景半透明（Hu「背景可以透明」）：面板/minimap/提醒/pawn 卡/topbar/bottombar 半透明地圖透出、文字可讀 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-23 斷言；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-24` | web 截圖自審修復（Hu 截圖 9cc1510）：inspector 再縮小/收合明顯、food_shortage 等 reason i18n 人話、觸控文案取代右鍵/Shift、泡泡避 minimap/警示區、minimap 下移不被 topbar 切、標題+版本移設定、對比修復（Hu「UI的對比又改爛了」：面板近不透明可讀優先） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-24 斷言；node --check；兩版 ALL OK |
| `[x]` | `T-WEB-25` | web 提醒改 WoW 任務清單式透明（Hu「我說的是wow的任務清單那種」）：警示/事件列表無面板底框、背景全透明、文字陰影描邊可讀，minimap 下方；其他面板完全不透明 alpha 1、取消所有半透明（Hu「其他的沒必要的幹嘛要半透明」） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-25 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-26` | web iPad 藍圖不能部署（Hu 回報 9cc1510＋「iPad沒有按鍵，應該提供旋轉icon」＋「原本是雙擊可以部署」）：根因雙層——archmenu 選藍圖後不關，面板外點擊 capture 攔截吃掉地圖 tap；且觸控 mouse 模式只合成 mousedown/mouseup，放置在 cv.onclick 永不觸發（指定/刪除靠 mouseup 故正常）。修：放置模式 tap 關面板但放行、touchEnd 合成 click（指定/刪除被 suppressClick 吞不重複）、雙點同格 500ms 去重只部署一次、預製放置模式右下 ⟳ 旋轉圖示鈕（60px，rotatePrefab，不靠 R 鍵） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 觸控模擬（藍圖/雙點一次/預製+旋轉/搬移/指定一次）；node --check；兩版 ALL OK（138 checks）；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-27` | web 截圖對比檢查（Hu「你先截圖看看顏色對比符合spec了沒」）：headless 截圖對照 Godot_spec §4 色票/§9 對比逐項量測 topbar/bottombar/pawn 卡/inspector/提醒/按鈕，不符修 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | 截圖 your_files/nuwa-web-contrast.png；對比量測；harness 兩版 ALL OK |
| `[x]` | `T-WEB-28` | web 截圖自審2（Hu 截圖 c5b7b94＋「人物資訊還是重複裝備，一堆顏色都錯」）：topbar chip 文字恢復、裝備只在裝備分頁且只列庫存持有/緊湊中文、設定鈕對比、泡泡避讓加強、inspector 顏色對照 spec 色票校正 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-28 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-29` | web 全 UI 去重審計（Hu「Popup還是顯示重複的資訊」+「到處都有重複」）：inspector/popup/topbar/bottombar/面板/提醒同一資訊只在一處顯示，逐處清單修復 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-29 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-30` | web iPad 藍圖放置偏移（Hu「必須長拖，放開後部署且位置不是放開位子」）：單點 tap 直接部署於點的位置、座標換算校正（canvas 縮放/DPR/偏移）、放開位置=部署位置 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | 觸控模擬座標斷言（單點精確格/拖曳放開點/CSS-backing 縮放）；node --check；兩版 ALL OK（141 checks）；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-31` | web 截圖自審3（Hu 截圖 9a3b7ba）：資源 popup 避 minimap、電力細節與資源清單分區＋零數量不顯示、藍圖材料不足只彙總提示不每格警告 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 斷言；node --check；兩版 ALL OK（143 checks）；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-32` | web 藍圖拖曳預覽（Hu 核准）：拖曳只預覽放開不部署，單點 tap（位移≤10px）才部署，指定/刪除/allowed 框選拖曳不受影響 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 觸控斷言（拖曳預覽格跟隨/放開不部署/之後 tap 部署）；node --check；兩版 ALL OK（143 checks）；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-33` | web topbar chip 細節只顯示該資源（Hu「Top bar hover/點擊後只顯示該資源相關」）：chip 點擊隱藏全資源清單，資源清單只從「資源」入口開啟 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 斷言；node --check；兩版 ALL OK；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-34` | web 所有資源選單分頁分類（Hu「再增加一個所有資源選單，用分頁分類」）：全部/食物/材料/工具/醫療/其他分頁，零數量與空分類隱藏 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 斷言；node --check；兩版 ALL OK；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-35` | web chip 細節/資源選單錨定 chip 正下方（Hu「顯示的地方在其下面」）：anchorBelow 依 chip 位置定位、右緣 clamp 不蓋 minimap | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 斷言；node --check；兩版 ALL OK；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-36` | web topbar chip 滑鼠 hover 即時 tooltip（Hu「滑過去馬上顯示在游標位置下方」）：#chiptip 游標下方跟隨、移開消失、移除原生 title 延遲，點擊/觸控行為保留 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-36 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-37` | web 牆壁厚度修正（Hu「太誇張厚了」）：drawWall 厚度帶 0.68 格（a=0.16,b=0.84）→0.40 格（a=0.30,b=0.70），頂面 inset/木紋/鉚釘/門框同步調薄 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-37 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-38` | web 牆厚分材質（Hu「木板可以薄一點，石牆就厚一點，但不要顯示成整格」）：木牆 0.30 格、金屬 0.40、石牆 0.50，皆不滿格 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-38 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-39` | web 截圖自審4：藍圖每格改顏色+圖示、文字只 hover/選取；商隊標籤 pill+避藍圖上移 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-39 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-40` | web 樹材質+睡覺壓縮（Hu「左下的樹材質沒正確，睡覺時候變成壓縮」）：cedar 改 pine sprite、竹色調 muted；睡覺/倒地寬高比修正 wid=len*ar 不 squash | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-40 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-41` | web 商隊呈現（Hu「商隊為何是駱駝？應該是商人跟運貨的」）：商人角色+運貨動物並行，不用單駱駝 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-41 斷言；node --check；兩版 ALL OK；未 push |
| `[x]` | `T-CORE-08` | 睡眠時長（Hu「睡覺的持續時間太短了」+「看起來根本不是在睡覺」）：sleep 恢復/衰減參數調至約 8 小時、job 時長、躺姿對齊床+毯子+Zzz（web 兩版） | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | core test；perf survival 3 人 7 天兩 seed；harness 兩版 ALL OK；未 push |
| `[x]` | `T-WEB-43` | 門形狀+popup 去解釋（Hu 截圖）：開門門板依牆向薄板旋轉；popup 移除 desc 解釋只留數據，解釋移教學/說明 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 兩版 ALL OK；未 push |
| `[x]` | `T-CORE-09` | 睡眠立刻醒+作息全面審計（Hu「幾乎下去就醒來」「作息系統真的正常嗎」）：量測揪出每晚飢餓 20 打斷睡眠（睡中飢餓全速衰減）；修睡中飢餓衰減 0.35x（params）、睡前進食、sleep job 上限睡眠時段內延長、睡袋舒適 0.95、救援臥床 60tick 殘留、社交不選睡者、自主 intent 不覆寫 job、時段切換打斷不合時段工作/休閒、intent 覆寫正式取消（replay） | Muse | `core/src/lib.rs`, `core/src/bin/perf.rs`, `mods/core-params/params.json`, `PROGRESS.md`, `session.md` | test sleep_not_fragmented_and_schedule_transitions；cargo 142/142；perf schedule 3人3天 seed42/2026 每晚單段 7.8-8.4h 醒來 sleep=100；survival 7天兩 seed PASS；未 push |
| `[x]` | `T-CORE-10` | 睡眠部署後仍醒（Hu 已部署 a83283e）：查 Pages WASM 是否新 core、params 打包、舊存檔 autoload 舊參數/job；新局 vs 舊存檔重現 | Muse | `web/pages-index.html`, `web/index.html`, `web/harness.mjs`, `core/src/lib.rs`, `PROGRESS.md`, `session.md` | test old_save_sleep_job_and_params_migrated_on_load；cargo 143/143；perf schedule 新局單段 7.8-8.4h；harness pages ALL OK、index touch 2 FAIL（既有、與本改無關）；未 push |
| `[x]` | `T-CORE-11` | 邊界進場（Hu「只要不是原地圖的，都應該從邊界進來」）：商隊邊界生成走進營地才開交易、離開走回邊界才消失；難民邊界走進、拒絕/逾時走回邊界；襲擊改 map-size-aware edge_cell（修 250 圖沿邊 clamp 98）；野生動物低於初始量時遷入邊界走進內陸；遠征返家改邊界進場帶貨 | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `core/locales/{zh-Hant,en}.json`, `PROGRESS.md`, `session.md` | test border_entry_caravan_refugee_raid_migration；cargo 144/144；未 push |
| `[x]` | `T-CORE-12` | 邊界完成（Hu「完成剩下的」，接 T-CORE-11 已知未做）：遠征出發隊員走邊界離開才 away/進遠征地圖（取消/失敗退款）；遠端訂單 courier 邊界進場送達再走回邊界消失 | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `core/locales/{zh-Hant,en}.json`, `PROGRESS.md`, `session.md` | test border_departure_expedition_and_courier；cargo test --lib 145/145；未 push |
| `[x]` | `T-CORE-13` | idle 集中修復（Hu「完成剩下的」）：work filler 階梯（surplus gather/chop、preserve/purify、repair、mine，全無才 relax/socialize）、bench 容量計數、research 派工 priority+skill+輪替、leader/direction 容量感知 fallthrough、初始 work priorities 依技能種子化 | Muse | `core/src/lib.rs`, `core/src/bin/perf.rs`, `mods/core-params/params.json`, `docs/colonist-needs-priority-matrix.md`, `PROGRESS.md`, `session.md` | perf schedule 3天 work idle seed42 3.8/3.9/3.7%、seed2026 3.8/4.3/3.8%（修前最高 81.6/87.0%）；research seed42 5.3/57.2（最高技能）/37.5%、seed2026 20.8/37.6/41.5%；perf survival 3人7天兩 seed PASS；cargo test --lib 146/146；未 push |
| `[x]` | `T-ART-04` | 新設施素材 ObjKind 34-41（Hu「做好吧」）：冷氣/被動冷卻/通風口/晾曬架/水耕槽/帳篷/自動門/加工台 PNG 暖水彩，web base64 接入，PNG 待 Hu 上傳 client/assets | Muse | `web/assets-js/obj-sprites.js`, `web/harness.mjs`, `PROGRESS.md`, `session.md`, `~/workspace/your_files/nuwa-obj-png/` | 8 PNG 192x192 透明底、OBJSPRITES 8 key、harness 兩版 ALL OK、未 push |
| `[x]` | `T-CORE-14` | 第一月系統做完（Hu「先把第一個月的做完」+「初始地區現在也沒有遺跡」）：地圖預設 250x250、遺跡/POI 散布+碎片拾荒（ADR-15）、食物腐敗冷藏鏈（冷氣機/被動冷卻/通風口/逐房溫度）、心情三段崩潰+期望值、襲擊財富縮放節奏、感染競賽、科技樹 1-2 階 18 項+研究無目標不累積、食物分級/中毒、俘虜招募 | Muse | `core/src/lib.rs`, `mods/core-params/params.json`, `mods/tech/tech.json`, `core/locales/{zh-Hant,en}.json`, `client/locales/{zh-Hant,en}.json`, `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | cargo test 149/149；harness 兩版 174 checks ALL OK；perf survival 42/2026 PASS（250 圖）；Godot headless check 通過；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-44` | web 河流/水域岸線平滑化（Hu「河流還是方形」）：drawWaterTile/waterPath autotile blob——陸地邊連續 sine 波浪 inset（全域座標、鄰格岸線對齊）、凸角圓角、凹角切入、沙岸底+泡沫線、深水對淺水波浪過渡、水紋 clip 在水域內，不再方形格 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-44 斷言（156 checks）；幾何單測（岸格 inset/內部無泡沫/池塘 4 岸/凹角切入）；node --check harness+兩版 inline；兩版 ALL OK；未 push、未真機驗證 |
| `[x]` | `T-WEB-45` | web 藍圖觸摸確認部署（Hu「我定位後還要點旁邊地圖才能」+「結果位置就亂掉」）：拖曳定位預覽後顯示 ✓/✕ 確認鈕，確認部署必須用預覽格座標（非點擊格），tap 直接部署保留 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness 觸控斷言（拖曳→✓/✕出現鎖定預覽格→hover 移走後 ✓ 仍部署預覽格/✕取消確認/tap 保留）；node --check harness+兩版 inline；兩版 ALL OK（各 157 checks）；未 push、未真機 iPad 驗證 |
| `[x]` | `T-WEB-46` | web 時間顯示（Hu「時間現在完全看不到，小地圖上面那個太陽橫條到底有啥用」）：移除小地圖太陽橫條、topbar 明確顯示 HH:MM＋時段＋第N天 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-46 斷言（158 checks）；node --check harness+兩版 inline；兩版 ALL OK；未 push、未真機驗證 |
| `[x]` | `T-WEB-47` | web 地圖移除房間/藍圖名稱標籤（Hu「藍圖蓋好的地方為啥要有名稱」）：地圖不畫小木屋等房間名，名稱只在 popup | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-47 斷言（159 checks）；node --check harness+兩版 inline；兩版 ALL OK；未 push |
| `[x]` | `T-WEB-48` | web 截圖 UI spec 審計＋河流岸線（Hu 截圖 2027-01-01）：tracker tick/承諾人話、沙岸波浪寬度變化、pawn 卡/泡泡等違反 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-48 兩版 160 checks ALL OK；node --check；cargo 146/146；未 push、未真機 |
| `[x]` | `T-WEB-49` | web 河流根本重做（Hu「河流還是一樣效果很差」）：連續曲線河道非逐格、岸線平滑、沙岸自然、水色漸層 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-49 兩版 161 checks ALL OK；node --check；真實 snapshot 地形離線渲染目視連續河道；未 push、未真機 |
| `[x]` | `T-WEB-50` | web topbar 空框（Hu「Top bar 點擊後出現的右上角是一個空的框，按下去跳到資源資訊」）：stocktoggle 無文字且 toggleStock 跳資源清單，改 ✕ 關閉鈕 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-50 兩版 162 checks ALL OK；node --check；未 push、未真機 |
| `[x]` | `T-WEB-51` | web 資源列表分頁表格（Hu「資源列表之前就說要做成分頁，現在看起來是四個按鈕跟沒格式的text，沒正確用表格」）：連接式分頁 Tab（選中深炭底+朱紅頂線+數量徽章、role=tablist）＋表格名稱/分類/數量/趨勢欄對齊（thead 深炭、斑馬紋、數量右對齊 tabular-nums、趨勢 ▲▼ 逐項 delta） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-51 兩版 163 checks ALL OK；node --check harness+兩版 inline；未 push、未真機 |
| `[x]` | `T-WEB-52` | web 設施 PNG sprite 接線＋缺口 6 件生成（Hu「設施的資源都做好了嗎。看起來就是幾何圖形堆疊」「工作桌那些也是幾何」）：client/assets obj_*.png 打包 web/assets-js/obj-sprites.js、draw* 幾何改 sprite+狀態 overlay、wash_basin/shower/toilet/sandbag/trap/turret 生成 | Muse | `web/index.html`, `web/pages-index.html`, `web/assets-js/obj-sprites.js`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-52 兩版 ALL OK（164 checks）；node --check harness+obj-sprites+兩版 inline；6 PNG 在 your_files/nuwa-obj-png 待 Hu 上傳 client/assets；未 push、未真機 |
| `[x]` | `T-WEB-53` | web 截圖審計五處（Hu 截圖）：popup 移動成本重複、popup 關閉鈕空框、資源面板重複標題、趨勢全 —、泡泡被面板遮切 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-53 兩版 165 checks ALL OK；node --check harness+兩版 inline；未 push、未真機 |
| `[x]` | `T-WEB-54` | web 關閉鈕縮小＋資源 tab 選中態（Hu「關閉按鈕太大了，資源的tab的標籤有問題，選擇中的tab hover的時候咖啡色，移開是黑色」） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-54 兩版 166 checks ALL OK；node --check harness+兩版 inline；未 push、未真機 |
| `[x]` | `T-WEB-55` | web 牆壁轉角木板＋家具接地（Hu「牆壁轉角沒木板這個沒修到」「家具看起來漂浮在空中」）：純轉角填外角象限成實心木板柱、頂面連續 run 不斷、3x3 zone 外露邊；設施 sprite 內容底對齊 0.97T（扣透明 padding）＋雙層接觸陰影 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-55 兩版 ALL OK；node --check harness+兩版 inline；離線渲染轉角目視；未 push、未真機 |
| `[x]` | `T-WEB-56` | web 風格統一（Hu「風格也沒有統一」「種植物的圖不見了」「本來有馬鈴薯生長中跟長成的圖片」「樹的白邊，石頭圓球」）：種植區去逐格大「種」只留框線+犁溝+區角小芽；作物四階段 sprite 接回（stage2/3 用 client/assets crop_*.png、stage0/1 繪製補齊，CROPSPRITES 打包 obj-sprites.js）；設施 sprite 烘焙暖水彩調色（降飽和/對比、暖色、深描邊轉暖棕、柔邊）+縮放 1.32→1.14 統一；樹/漿果 sprite 白邊去背（tiles-assets pine/oak/dead/berry/birch/palm 邊緣淺色像素換本地色）；石頭改多邊形切面岩塊非橢圓球 | Muse | `web/index.html`, `web/pages-index.html`, `web/assets-js/obj-sprites.js`, `web/assets-js/tiles-assets.js`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-56 兩版 168 checks ALL OK；node --check harness+assets；作物 sheet 目視；未 push、未真機 |
| `[x]` | `T-WEB-57` | web 睡覺毯子床單形狀＋牆轉角再修（Hu 截圖藍矩形毯子像方塊、「轉角還是很奇怪」）：毯子改只蓋下半身（0.55 起）、窄於床、曲線摺邊/圓角下襬/垂墜收邊、漸層+織紋條紋+摺疊帶+接觸陰影；牆轉角移除 T-WEB-55 象限角柱（突出 0.65 格），回 L 形雙臂+中心塊、內凹角描邊 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-57 兩版 169 checks ALL OK；node --check harness+兩版 inline；未 push、未真機 |
| `[x]` | `T-WEB-58` | web 資源 tab 移除頂部咖啡色/朱紅條（Hu「一個tab上面有一條」）：選中態改和紙淺底 #F3ECE1＋深字＋粗體，hover 同色 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-58 兩版 ALL OK；node --check harness+兩版 inline；未 push、未真機 |
| `[x]` | `T-WEB-59/60` | 截圖審計＋藍圖放置重做（Hu）：tracker HP 整數/wolves raw 人話/座標移除、預製預覽逐格圖示、缺料顯示共需；放置統一預覽跟隨→✓確認部署（觸控滑鼠一致，點按只定位） | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-59/60 完整流程兩版 ALL OK；node --check；未 push、未真機 |
| `[x]` | `T-WEB-61` | 藍圖觸發點靜態檢查（Hu「你真的有檢查放置的觸法點嗎」「這不用真機啊」）：archmenu/objpopup/inspector 選藍圖後不關遮地圖吃點擊→進入模式 closePanels+follow=null+預覽置中、提示改 #placehint pointer-events:none 常駐條；minimap rect 放置死區（跳鏡頭）→放置優先；滑鼠放開在面板/bottombar click 不到 canvas→document mouseup 定位；確認鈕 fixed 座標漏 canvas rect offset、近底翻上不蓋預覽/bottombar；tracker 連結放置時 pointer-events none；startMove/startAllowed 關面板；座標 clamp 地圖內 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-61 兩版 172 checks ALL OK；node --check harness+兩版 inline；未 push、未真機 |
| `[x]` | `T-WEB-62` | 藍圖預覽跳位（Hu「預覽的範圍在按確認鍵時就跳到確認鍵位置」）：按 ✓ 時 hover/touch 座標更新預覽格，確認鈕按下不更新預覽、部署鎖定格 | Muse | `web/index.html`, `web/pages-index.html`, `web/harness.mjs`, `PROGRESS.md`, `session.md` | harness T-WEB-62 兩版 173 checks ALL OK；node --check；未 push、未真機 |
| `[ ]` | `T-CORE-01` | 食物等級與殖民者飲食喜好（依使用者指示排至後續導入） | — | `core/src/lib.rs`, `docs/colonist-needs-priority-matrix.md` | 單元測試涵蓋心情加減 |
| `[ ]` | `T-PERF-01` | 250×250 規模在 Intel Panther Lake 355 內顯 1080p 實測 60 FPS | — | `client/world_25d.gd` | 俯瞰／微觀無 200ms 週期性掉幀 |


### Roadmap — 未實作承諾（Hu 2026-12-31 拍板：全排、依序做）

| 順序 | ID | 任務 | 排序理由 |
|:---:|---|---|---|
| 1 | `T-RM-01` | API key 憑證庫（OS keyring） | 最小、解鎖 AI 安全使用，後續遙測/成就的隱私基礎 |
| 2 | `T-RM-02` | 俘虜/投降/招募（10C.5）+ 士氣潰逃（10C.3） | 戰鬥已落地，補齊非致命流程成本最低、玩法增益直接 |
| 3 | `T-RM-03` | Storyteller 預算/節奏（第 11 章） | 事件系統已有骨架，節奏層讓俘虜/襲擊/商隊成體系 |
| 4 | `T-RM-04` | 成就與統計（01B） | 本地帳本先行，平台對接等 Steam 定案 |
| 5 | `T-RM-05` | 遙測 opt-in（27A） | 依賴憑證庫與隱私文案，預設不上傳 |
| 6 | `T-RM-06` | WASM 沙盒 mod（第 20 章、ADR-05） | 架構級：host API/沙盒/確定性邊界，須先有拆 crate 邊界 |
| 7 | `T-RM-07` | 真多地圖同時模擬（07A.3） | 效能與存檔影響最大，放最後；map_id 已預留 |

### Roadmap — lib.rs 拆 crate 規劃（Hu 2026-12-31 拍板：拆，本次只規劃）

現況：`core/src/lib.rs` 單檔約 24.5k 行。建議邊界（由內而外、低耦合先拆）：
1. `nuwa-defs`：Def/params/locale 資料型別與載入（無模擬邏輯）。
2. `nuwa-world`：地圖/地形/物件層、空間索引、電力網、尋路。
3. `nuwa-sim`：tick 模擬、需求/工作/社交/戰鬥（依賴 defs+world）。
4. `nuwa-ai`：方向層/L3 provider/Action Registry（依賴 sim 的公開介面）。
5. `nuwa-sync`：snapshot/dirty diff/存檔序列化（依賴 sim 狀態型別）。
6. `nuwa-core`（facade）：重匯出上述 crate，serve/web/WASM 入口不變，拆分期間 API 相容。
原則：每步 `cargo test --lib` 全綠才下一步；先搬型別不改邏輯；WASM mod（T-RM-06）在邊界穩定後接 host API。

### Phase Z — 延後項目（最後製作）

| 狀態 | ID | 任務 | Owner | 相關檔案 | 驗收標準 |
|:---:|---|---|---|---|---|
| `[Z]` | `T-AUD-01` | 音效系統（`Ambient`/`BGM`/`UI` bus 池、UI SFX、對照 [docs/asset-object-matrix.md](docs/asset-object-matrix.md) 全部 cue、環境音與 BGM） | 延後 | `client/audio/*` | `[DEFERRED / 最後製作]` |

---

## 3. 近期已完成里程碑

- `[x]`（本次）`fix(i18n): add wall, mood, action & demand locales` — 補齊 `wall_wood`/`wall_stone`/`wall_metal`/`tree`、`prefab.*`、12 筆 `mood.*`、`condition.missing_*`、`weapon.unarmed`、`action.core:*`/`icon.action.core:*`（共 **1,538 keys**），清理 `ui.s0127`–`ui.s0129` 並將派系訴求明細改走 `I18n.demand_name()`（移除 raw `medical_care 0/3` 與 `rest 0/0`）；Python 稽核與雙語 smoke test 通過並重匯出 `dist/nuwa-client.exe`
- `[x]` `50f6dba` `refactor(i18n): externalize all UI strings to locales` — 將 `client/*.gd` 全部硬編碼中文字串（955 處／758 個唯一字串）與對照表外置至 `client/locales/{zh-Hant,en}.json`（1,504 keys），補齊 `core/locales` 至 547 keys 並新增 `serve.rs` `set_locale` 同步指令；修復 `room.*`、`personality.*`、`body_part.*` 與 core 錯誤訊息未翻譯問題；清理 `zh-Hant.json` 中英夾雜詞彙；雙語 smoke test 與 127/127 測試通過並重匯出 `dist/*.exe`
- `[x]` `74abf64` `feat(core,client): orders bar, box select & death cause` — 獨立單排「指令」列與「藍圖」列（移除 `ScrollContainer` 裁切與重複分類列）、RW 風格 2D/2.5D 左鍵拖曳框選與 `_input()` 防吃事件保護、採集框選涵蓋成熟作物與再生中漿果提示／枯綠區分、移除無效「指定採集」按鈕、強化指令標記底框與高度、修復物件彈窗標題縮排與 `fetch_water` 水域地形碼 `5/6`、Core 補齊死亡原因 `death_cause`/`death_detail`/`death_tick` 與舊存檔回填及矩形藍圖（`127/127` 通過）
- `[x]` `18eebe2` `fix(core,client): scope power to electric objects` — 限縮 `object_powered()`／`build_object_json()` 僅對電力裝置輸出 `powered`/`network_id`、非電力物件恆視為不需要電力；機器人充電判定改依 `has_power_for_charge()` 避免孤立燈誤吃 `mood.power_outage`；client 新增 `POWER_OBJ_KINDS`、簡化未接線電器顯示、區分頂部列真停電與未接線電器、藍圖／家具下層電線改明確標示；新增單元測試（`125/125` 通過）
- `[x]` `885bec7` `feat(assets,client): add building, nature, crop & raider sprites` — 補齊全部 32 張手繪水彩透明 PNG（20 座建築／家具＋商隊＋`tree_bamboo`＋`res_stone`＋`hostile_raider`＋6 張成長／成熟農作物＋`item_sleeping_bag`＋無白塊新版 `item_milk`），2D/2.5D 全面接線（4096 Atlas）
- `[x]` `abffd69` `feat(core,client): complete UI polish spec POL-01 to POL-07` — 完成全套 UI Polish（i18n 清理、移除 raw ID／`[警]`／`[AI]`/`[對話]`、和紙對比 `#4A4238`、小地圖復位、離線 AI 退避降噪、Pawn Inspector 四分頁 `狀態`/`裝備`/`技能`/`AI`、點選處錨定物件彈窗），**UI 矩陣 65/65 ✅ 達成**
- `[x]` `4425b68` `docs(spec): merge UI polish spec & update matrix` — 整併 `nuwa_ui_polish_spec_1230-2.md` 至 `Godot_spec.md` 並加入 `POL-01`–`POL-07`
- `[x]` `8283172` `feat(core,client): movable furniture & sleeping bag pack/deploy` — 開放所有可移動家具搬移／取消搬移；新增 RW 風格睡袋打包與快速展開、捲軸睡袋貼圖與單元測試（`123/123` 通過）
- `[x]` `7aaa425` `fix(client): 2.5D visual picking & natural potato sprites` — 2.5D 前後層螢幕空間精準點選（物件、2×2 大樹、地面物品、礦點偏移修正與 billboard `inv_cos_pitch`）、防止底部檢視面板重疊、重繪自然馬鈴薯 stage 2/3
- `[x]` `2eebd02` `fix(client,core): scale UI & research fonts, close tutorial & instant unlock` — 移除硬編碼小字級並縮放研究樹節點與字體、ADR-15 階層名稱、即時解鎖科技、底列 `作息` 捷徑、教學視窗加關閉鈕、移除 `[對話]` 前綴並新增「對話泡泡顯示說話者」（預設關）、修正小人列誤標 `遠`
- `[x]` `11caba7` `feat(client): add work/schedule & warehouse/blueprint cards` — 完成工作優先級／24h 日程表（`T-UI-06`）、倉庫分類卡／建築預製卡／藍圖詳情卡（`T-UI-07`），**UI Spec v3 矩陣 58/58 ✅ 達成**
- `[x]` `69c9990` `feat(client): refactor Pawn Inspector v3 4-tab layout` — `360×440` 固定 Header／Status Banner／4 分頁（需求心情／健康雙條／裝備卡／技能 2×6＋收折 AI），同步 UI 矩陣至 51/58 ✅
- `[x]` `cbf454c` `feat(client): monochrome icons, badges & production bars` — 清除全部 OS 彩色 Emoji（`T-UI-02`）、新增 `_get_lock_icon()`、升級 `_add_grid_row` 支援進度條／雙邊物資圖示／Badge／`0.55` 鎖定態（`T-UI-05`），同步 UI 矩陣至 42/58 ✅
- `[x]` `9a05241` `feat(client): add charcoal window headers & clean HUD` — 統一 `#2E2924` 視窗標題列（`T-UI-01`）、資源條去 `#0.0` 編號與警報過濾（`T-UI-03`）、新增 `_make_badge()`、同步 UI 矩陣至 34/58 ✅
- `[x]` `a5f3b55` `docs: clarify feature and progress commit rule` — 更新 `AGENTS.md` commit 分組規範
- `[x]` `4aa6b82` `docs: sync progress and session handoff`
- `[x]` `8b997b3` `fix(core,client): clear dead pawn state & UI` — 死亡統一清理 `job`/`job_queue`/`drafted`/`attack_target`/`leader_assignment`/`bed`/`recent_steps`、掉落攜帶物資／家具、重選 dead leader、`load_json` 舊存檔自動清理；上方小人列排序與灰化 `☠ 已死亡`、Inspector 禁用指令與紅字橫幅、隱藏屍體工作虛線與心情條；新增單元測試（121/121 通過）
- `[x]` `33cdb07` `fix(client): add crop sprites & tile item fan-out` — `potato`/`rice`/`herb` 4 階段貼圖取代立方體、2D/2.5D 同格多物資分格展開（`1`/`2`/`2×2`/`3×3`）
- `[x]` `8b5ebb6` `feat(core,client): rivers, wading, grid UI & night light` — 有機雙諧波河流、淺灘涉水減速與 `"trail"` 平滑插值、系統視窗 6 分頁格線與篩選、夜晚光影可讀性 `N-01`–`N-05`
- `[x]` `7c7af1f` `docs: add multi-AI progress tracker and handoff guide` — 建立 `AGENTS.md`、`PROGRESS.md`、`session.md`
- `[x]` `256c397` `docs(spec): merge night lighting readability spec` — 整併夜晚光影規格至 `Godot_spec.md` §4.2 & 進度矩陣
- `[x]` `6721e4e` `docs(spec): merge UI spec v3 and add progress matrix` — 整併 UI Spec v3 並建立 `docs/ui-spec-progress-matrix.md`（58 項）
- `[x]` `4c8e1ea` `feat(assets): add 39 item sprites for ground & haul` — 39 張 `128×128` 透明物資 PNG，2D／2.5D 地面與搬運接線
- `[x]` `1930c31` `docs: add asset and object matrix` — 建立物件／資源／圖像／延後音效矩陣
- `[x]` `b0b004c` `feat(core): hunt chain, species needs & combat AI` — 打獵製武鏈、娛樂平衡（營火／棋桌）、`飢餓 > 飲水 > 睡眠 > 其它`、機器人／義體人差異、戰鬥反擊／逃跑
- `[x]` `c526f34` `feat(client): organic water edges & animal hunting` — 動物選取／狩獵、初版有機岸線
- `[x]` `b03f079` `feat(client): add 2.5D renderer & compact inspector` — Godot 2.5D 正交管線與折疊式人物資訊
- `[x]` `d1fb70d` `docs(spec): merge ADR-28 2.5D & 250x250 baseline` — Option D 增量同步驗收與 250×250 基準

---

## 4. 追蹤文件索引

- 協作規範：[AGENTS.md](AGENTS.md)
- 交接日誌：[session.md](session.md)
- UI 進度矩陣：[docs/ui-spec-progress-matrix.md](docs/ui-spec-progress-matrix.md)
- 物件／素材／音效矩陣：[docs/asset-object-matrix.md](docs/asset-object-matrix.md)
- 殖民者需求優先級矩陣：[docs/colonist-needs-priority-matrix.md](docs/colonist-needs-priority-matrix.md)
- 權威規格：[docs/Godot_spec.md](docs/Godot_spec.md)、[docs/spec.md](docs/spec.md)、[docs/decisions.md](docs/decisions.md)

- T-ART-05（2027-01-01）：物件比例審計（Hu「現在幾乎物件都沒考慮過比例」）：web 兩版 OBJ_SCALE 全物件逐項定尺寸（人物 1.5 格基準；帳篷 2.35 格繪製約 2.1x1.7 內容、床/睡袋 1.85/1.9 長、淋浴/自動門 1.85/1.9 高、椅/廁所 0.95、通風口 0.85 等），帳篷/床/睡袋幾何 fallback 同步放大，Godot 帳篷幾何 2.2x1.55、2.5D 2.1x1.9。比例對照圖 ~/workspace/your_files/nuwa-proportion-audit.png。core footprint 維持 1 格（帳篷遮蔽區本為 3x3）。

- T-WEB-63 所有物件/動物/角色可選取（見 session.md）。

- `[x]` `T-WEB-64` 商隊可選取（Hu「商隊還是不能選取」）：web 兩版商人+運貨動物視覺範圍點選 popup＋交易入口；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs
- `[x]` `T-WEB-65` 睡袋與睡姿搭配（Hu「睡袋跟人物睡覺根本沒搭配」）：web+Godot 人物躺進睡袋對齊、毯子覆蓋、方向一致；owner: Muse；檔案 web 兩版, client/main.gd, client/world_25d.gd, web/harness.mjs
- `[x]` `T-WEB-66` 牆壁轉角木板接合重修（Hu「轉角木板還是沒做好」）：web 兩版（+Godot 若同問題）截圖驗證；owner: Muse；檔案 web 兩版, web/harness.mjs
- `[x]` `T-CORE-15` 雪原地表雪覆蓋（Hu「雪原根本沒雪」）：地圖生成雪地形＋web/Godot 繪製；owner: Muse；檔案 core/src/lib.rs, web 兩版, client/main.gd, web/harness.mjs
- `[x]` `T-CORE-16` 相鄰/同房社交觸發（Hu「小人旁邊還可以社交，這基本原則都沒了嗎」）：檢查社交觸發是否失效並修復；owner: Muse；檔案 core/src/lib.rs
- `[x]` `T-CORE-17` 活動/反應條件先檢審計（Hu「小人活動反應不是應該都要先檢查條件是否符合」）：社交對象在場清醒、睡覺床位、吃飯食物等全面審計缺漏並修；owner: Muse；檔案 core/src/lib.rs
- `[x]` `T-ART-06` 設施素材 3/4 俯視角重做（Hu 同意：人物 3/4 俯視角 ONI/RW 風，不用斜視角）：全部設施 PNG 重做、比例對照人物、web 打包、先產對照圖；owner: Muse；檔案 client/assets/obj_*.png, web/assets-js/obj-sprites.js

- 2027-01-01 夜批次完成（本地，未 push）：商隊可選取 popup+交易入口（web 兩版+Godot inspector）；睡袋/睡姿同 rect 對齊（1.18x1.85、頭在枕、毯覆下身，web+Godot 2D/2.5D）；牆轉角連續 run+45° 斜切木紋（web+Godot 2D 薄牆+2.5D 薄臂）；雪原雪地形 code7（生成 97% 雪覆、web/Godot/shader 繪製、移動 1.35、肥力 0.15）；相鄰/同房 ambient 社交（冷卻 750、條件先檢、閒聊不劫持工作）；活動條件三層 gate（utility 選擇/submit_intent 入口/完成重檢：社交需清醒對象、研究需目標、吃飯需食物在手、充電需電力、洗澡需設施、實體動作需釘目標等）；設施 34 張 3/4 俯視角重做（ONI/RW 風、192px、web base64 打包、Godot 比例表同步、對照圖 your_files/nuwa-facility-34topdown-proportion.png；PNG 二進位需 Hu 手動上傳 client/assets/，包在 your_files/nuwa-obj-png/ 共 34 張）。驗證：cargo 150/150、harness 兩版 181 ok 無 FAIL、Godot main/world_25d check 過、雪原 snapshot 60929/62500 雪格。
- `[x]` `T-ART-07` 背面工作幀（Hu「角色使用工具桌這些，沒有背面視角嗎」）：8 角色 char{N}_work_back.png 背對玩家面對工作台，web 打包+工作台類工作使用，Godot main/world_25d 接線（PNG 待 Hu 上傳）；owner: Muse；檔案 web/index.html, web/pages-index.html, web/assets-js/char-frames-{0..3}.js, web/harness.mjs, client/main.gd, client/world_25d.gd, client/atlas_builder.gd（若需）, PROGRESS.md, session.md
- `[x]` `T-WEB-67` 區域 RW 全套＋框選部署（Hu「部署區域時候也應能框選部署，原則上不能覆蓋原本物件」「RW的區域應該不只兩種吧」「反正這操作要跟RW一致」）：儲存/傾倒（新 ZoneKind code 9，預設低優先只收材料）/種植/允許（逐人，web 指派+區域選單、Godot 新增）/家園（覆蓋層，自動滅火維修限家園內）/建屋頂（6 格支撐、派工）/拆屋頂（派工、露天溫度）/清雪（雪地派工清成泥地）＋縮小區域工具（只刪區域/指定不拆物件）；地面區框選拖曳部署、物件/他區/水格預覽標紅自動跳過不覆蓋（core place_blueprint_rect/set_area_rect 回 placed/skipped，完工再檢）；儲存區設定（優先級低/正常/優先/最高＋物品分類食物/材料/紡織/醫療/其他，整片相連區套用，搬運依優先級+分類+傾倒偏好）；種植區作物整片更換（web 既有、Godot 新增）；zones diff identity 含 kind（同格地面+覆蓋不碰撞）；存檔/雜湊含 areas+settings；web 兩版（Architect 區域分類、綠/紅逐格預覽+格數、觸控放開部署、popup 設定、覆蓋層繪製）+Godot（build bar 區域分類、紅/綠預覽、2D/2.5D 繪製、inspector 設定/作物）；驗證 cargo 151/151（新增 rw_zones 專項測試）、harness 兩版 ALL OK（新增 T-WEB-67 斷言）、Godot headless main/world_25d check 通過、HTTP 端點實測（blueprint rect placed/skipped、area、shrink）。未 push、未真機 iPad 驗證。
- `[x]` `T-WEB-68` 截圖修復（Hu 截圖「牆壁還是不行」「牆壁內部必須覆蓋滿地板」）：牆帶貼外緣（室內=地板側、轉角斜切一體、3x3 輪廓）、地板全覆蓋至牆基不溢出牆外、門板貼外緣、地板色淡化去格線、popup 全去座標、買價/賣價 fmtPrice 一位小數、藍圖格虛線 ghost 去字（hover/選取才顯示名稱、電線小點、預製預覽去字）；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs；驗證 harness 兩版 ALL OK、離線幾何渲染 your_files/nuwa-wall-floor-68.png。未 push、未真機 iPad 驗證。
- `[x]` `T-WEB-69` 地板/門/室外鋪面銜接自動補完（Hu「如果有地板銜接就要在銜接處自動補完」「門也是」「在外面改地板也是要能銜接」）：web 兩版地板/道路/泥地 autotile 銜接（同材連續紋理、異材過渡帶、邊緣收邊、對角補角、牆基/門檻補完）；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs, PROGRESS.md, session.md；驗證 harness 兩版 ALL OK（184 checks）、離線幾何渲染 your_files/nuwa-floor-junction-69.png（室內地板/隔間牆兩側/門檻/室外 patio/道路 T 接/地板-道路異材/泥地羽化/對角補角）。未 push、未真機 iPad 驗證。
- `[x]` `T-WEB-70` 睡袋/床睡姿分開（Hu「睡袋跟床應該是分開的睡覺姿態」）：睡袋=頭肩出袋口＋連帽邊＋絎縫袋身拉鍊覆軀幹腿（無毯無臂）、床=全身床上＋毯子覆下半身、地面=素躺；owner: Muse；檔案 web 兩版, web/harness.mjs；驗證 harness 兩版 ALL OK、離線渲染 your_files/nuwa-sleep-poses-70.png。未 push、未真機。
- `[x]` `T-WEB-71` 動物選取跟隨（Hu「動物選取後，居然會跑掉」）：選取以 id 鍵、popup 每幀跟隨動物格、選取金圈跟隨、點同一動物以 id 切換關閉、動物消失乾淨關閉（商隊同機制）；owner: Muse；檔案 web 兩版, web/harness.mjs；驗證 harness 兩版 ALL OK。未 push、未真機。
- `[x]` `T-WEB-72` 生產佇列頁面重做（Hu「生產佇列的頁面太差了」）：RW bills 卡片表（站別/分類篩選、材料→產出+庫存、模式/數量可編輯、進度條、狀態徽章、優先序上下移），web 兩版+Godot 同步，core bill set op；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs, client/main.gd, core/src/lib.rs
  完成：web 兩版 RW bills 卡片表（深炭標題列、工作站/分類篩選、優先級徽章、材料→產出+庫存缺料紅字、進度條、狀態徽章、模式分段鈕+數量步進可編輯、上下移/暫停/刪除、配方列新增、14 配方中文名補齊無 raw key）；全站原生 select 移除改 render 分段鈕（存檔/除錯/指派/動物主人）；popup 操作移到最上（sticky）、去座標/故障風險原始值/使用次數/不可穿越/地形環境區/肥力 0、耐久滿不顯示；core bill set op；Godot 訂單模式循環+數量增減+做到庫存新增。驗證 cargo 151/151、harness 兩版 ALL OK、Godot check 過、渲染圖 your_files/nuwa-bills-72.png。未 push、未真機。
- `[x]` `T-WEB-74` 生產佇列精簡（Hu「庫存為何要重複顯示」+DPI/資訊密度）：庫存去重（括號數字、圖例一次）、iPad 密度、實際尺寸渲染檢查；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs
- `[x]` `T-WEB-76` 生產佇列拖曳條（Hu「上下改成拖曳條，垂直顯示在最前」）：上下移鈕移除，卡片最前垂直拖曳條（CSS grip 點陣、20px、touch-action none、pointer 拖曳 mouse+touch、drop 指示線、篩選感知全域 index），core 新增 move_bill_to＋bill op move(to)（up/down 保留 Godot 相容）；拖曳中 renderBills 不重建。owner: Muse；檔案 web 兩版, web/harness.mjs, core/src/lib.rs；驗證 cargo 151/151、harness 兩版 ALL OK。未 push、未真機。
- `[x]` `T-WEB-77` 庫存總覽＋去已做（Hu「上面很空」「直接顯示庫存，不用顯示製作多少了」）：篩選區下方庫存總覽 chips（篩選後配方材料/產出/工具、0 紅底）、訂單 meta 去已做數量（做N個・剩/目標庫存/無限重複）；web 兩版同步；驗證 harness 兩版 192 checks ALL OK。未 push、未真機。
- `[x]` `T-WEB-75` 缺材料顏色區別（Hu「缺材料的顏色要不一樣」）：缺料整段（材料名×需求(庫存)）亮紅 #B42318＋淺紅底 #FBE3DC 粗體（原只有材料名棕紅、庫存數字灰色不夠區別），缺工具同色，標題列圖例加「紅色=缺料」，藍圖 popup 缺料行同紅；web 兩版同步；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs；驗證 harness 兩版 190 checks ALL OK。未 push、未真機。
- `[x]` `T-WEB-73` 關閉鈕 render 統一（Hu「你這右上方的關閉還是沒render」）：所有面板關閉鈕（.panelx 注入式/#objpopupx/#stocktoggle/生產佇列）改 CSS 繪製 X（::before/::after 雙斜線），不用文字 ✕ 字元（注入式原本 textContent='' 空框）；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs；驗證 harness 兩版 188 checks ALL OK（新增 T-WEB-73、T-WEB-24/50 舊斷言同步）、離線渲染 your_files/nuwa-closebtn-73.png。未 push、未真機。
- `[x]` `T-WEB-78` 拖曳條與外框一體化＋訂單卡兩行（Hu「拖曳條應該跟外框一體化，希望能精簡到兩行結束」）：owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs；拖曳條 flush 左框無內嵌邊框（18px、右界同外框色、overflow hidden 圓角一體）、訂單卡兩行（grid 24+30px：資訊行含材料→產出、控制行模式/數量/暫停/刪除、進度併入底框 3px 條）；驗證 harness 兩版 193 checks ALL OK（新增 T-WEB-78、T-WEB-76 斷言同步 18px）、最終圖 your_files/nuwa-bills-final.png 離線渲染自檢。未 push、未真機。

- `[x]` `T-WEB-79` 庫存 chips 寬度（Hu「庫存這樣數量一多還是會超過寬度」）：庫存框 max-width:100%+max-height 58px（約兩行）內部換行+垂直捲動、overflow-x hidden 永不超寬；預設只顯示 16 項、其餘「+N 展開/收合」toggle（展開上限 118px 捲動）；零庫存排序最前（缺料先看見）；大數字縮寫 fmtStockNum（12345→1.2萬、title 保留原數）；chip max-width:100%+ellipsis。web 兩版同步；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs；驗證 harness 兩版 194 checks ALL OK（新增 T-WEB-79）、最終圖 your_files/nuwa-bills-final.png 離線渲染自檢（30 項庫存收合示意）。未 push、未真機。

- `[x]` `T-WEB-80` 庫存預設整個折疊（Hu「預設整個折疊吧」）：生產佇列庫存總覽預設只顯示一行標題（庫存 N 項・缺 M 紅字・▸ 展開），點擊展開全部 chips（118px 上限捲動、零庫存最前），再點收合；移除 T-WEB-79 的 16 chips 部分收合。web 兩版同步；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs；驗證 harness 兩版 195 checks ALL OK（新增 T-WEB-80、T-WEB-79 斷言同步）、最終圖 your_files/nuwa-bills-final.png 離線渲染自檢（折疊狀態）。未 push、未真機。

- `[x]` `T-WEB-81` 生產佇列模式順序＋數量步進恢復（Hu「看起來有東西消失了」「無限放到最左邊才合理」）：模式 無限/做N個/指定庫存，數量步進恢復顯示；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs, PROGRESS.md, session.md
- `[x]` `T-WEB-82` 生產佇列截圖修復（Hu 截圖+「淨水不能選擇無限」）：面板 760→680px+100vw-24/max-height 扣上下條（不再佔滿寬被切）、篩選+庫存 sticky 不捲走、配方列 io nowrap ellipsis+名稱徽章同行不換行、模式選取加粗+內框且觸控裝置停用 hover（iOS 首點只 hover、顏色與選取相同致無限看似不能選）、數量框 44x30（全域 min-height 40 撐高）、billSet 樂觀更新立即顯示選取；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs；驗證 harness 兩版 197 checks ALL OK。未 push、未真機

- `[x]` `T-WEB-83` 社交紀錄包含對象（Hu「社交紀錄應該包含對象」）：web 兩版+Godot 最近社交改「說話者 → 對象：文字」（core listener_id 既有；被搭話者也入列、玩家對話對象顯示指揮官、client locales +ui.hud.commander）；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs, client/main.gd, client/locales/{zh-Hant,en}.json；驗證 harness 兩版 199 checks ALL OK（新增 T-WEB-83、real snapshot tick 5566）、Godot headless check main.gd 過。未 push、未真機
- `[x]` `T-CORE-18` 淨水無限驗證+閃紅根因（Hu「你驗證給我看」「不管怎麼按都是閃紅條不會切到無限」）：根因 billModeSeg onclick=`m=>billSet(...)('forever')` 是箭頭函式定義未呼叫，點擊只閃 :active 紅；改 MODE 佔位生成真呼叫 billSet(id,'forever',amount)（訂單+配方 draft，web 兩版）；core 新增 purify_water_forever_bill_repeats 測試（done=3、淨水 0->6、訂單保留）；HTTP 實測 add/set forever 成功；harness 兩版 199 ALL OK（T-WEB-84）、cargo 152/152。未 push、未真機。owner: Muse；檔案 core/src/lib.rs, web/index.html, web/pages-index.html, web/harness.mjs, PROGRESS.md, session.md
- `[x]` `T-WEB-85` 人物資訊技能＋狀態並排顯示（Hu「人物資訊的技能做成並排顯示」「狀態也是」）：根因 inspector 寬 220px、技能格 min-width:104px 兩格超內寬故單欄直排 12 列、狀態 7 列全寬；web 兩版改共用 .inspgrid 2 欄 grid（技能格名稱/等級/熱情星+經驗條滿格寬、狀態格標籤+數值+條滿格寬，12 技能→6 列、7 狀態→4 列）；順修熱情星原為 ''.repeat 空字串看不見，改 ★/☆（同 Godot）；Godot 本已 2 欄（skills_grid/needs_grid）不動。owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs, PROGRESS.md, session.md；驗證 harness 兩版各 200 checks ALL OK（新增 T-WEB-85）。未 push、未真機。
- `[x]` `T-CORE-19/T-WEB-86` 每工作台獨立生產佇列（Hu「那你要改嗎」）：Bill 綁 bench_x/y（舊存檔/自動訂單未綁定、首次執行綁定該台），add/clear 帶 x,y 驗證台型、move/up/down 只在同台佇列內、assign_bills 每台 1 人多台並行、綁定台拆除則阻塞不遷移、snapshot bills 帶 x/y/ord；web 兩版點工作台（popup/右鍵，含晾曬架/機加工台）開其佇列（標題台名+同類編號、工作台篩選列、配方依台型、新增綁台、全部檢視多台時先選工作台、取消此台訂單、優先級/拖曳台內序）；Godot 工作台篩選列+綁台新增+ord 排序。owner: Muse；檔案 core/src/lib.rs, web/index.html, web/pages-index.html, web/harness.mjs, client/main.gd, PROGRESS.md, session.md；驗證 cargo 154/154、harness 兩版 202 checks ALL OK、Godot check-only exit 0、HTTP add 綁台實測。未 push、未真機 iPad 驗證。
- `[x]` `T-WEB-87` 拖曳重排真的變更（Hu「拖曳功能可以拖但不能真的變更」）：根因 keyed diff merge 保留 client 順序且純重排不改 entry 內容，diff 不帶任何 upsert，UI 永遠彈回；修 bills_snapshot 加 ord 佇列序、web/Godot 依 ord 排序、web 放開樂觀本地重排。驗證 core test bill_drag_reorder_reaches_client_diff（diff upsert 2 筆）、HTTP move 後 ord 互換、harness T-WEB-87 兩版 ALL OK。未 push、未真機。
- `[x]` `T-WEB-88` 其它選單基本原則全面 review（Hu「其它選單照這個基本原則去review」）：render 不用原生、資訊精簡不重複、操作最上、兩行精簡、缺料紅、DPI 密度、onclick 真呼叫、拖曳生效、每台獨立；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs, PROGRESS.md, session.md

完成（2027-01-02，Muse，未 push）：全面 review 選單——研究/建造/右鍵/工作/作息/指派/動物/野生/貿易/派系/任務/遠征/歷史/對話/設定（遊戲/顯示/操作/AI/存檔/種子/教學/選單/除錯）/選人/資源 chip/底欄。修：原生 confirm/alert 全改 render 確認框/toast、checkbox 全改 render toggle（AI/選單/遠征隊員/除錯）、number 全改步進/分段（遠征補給、AI 逾時；生產數量改 text+numeric 鍵盤去 spinner）、選單設定 ↑↓ 改拖曳條真重排、缺料紅擴及建造費用（附庫存）/研究缺前置/貿易買賣訂購（不足禁用）/遠征補給超庫存、座標全去（右鍵標題/指派允許區/動物/任務錨點/遠征隊員節點小地圖/inspector 預期行動；除錯錨點保留）、種子不顯示（遠征地圖/卡片/訊息；種子分頁本身保留）、說明段落移除（對話/任務/遠征/存檔/選單/工作/作息/指派/研究/建造/動物/貿易/派系/設定/chip 警示行）、重複精簡（歷史標題、任務進度、組長分工、chip 細節）、底欄英文標籤中文化、作息圖例黃框→紅框（原寫錯）、工作禁用格空白→「禁」、選人熱情星 ''.repeat 空字串→★、顯示字級選取態、研究面板 760→680+卡片 grid 密度、歷史面板補 max-height、價格/費用 fmtPrice、資源數量整數。保留：文字輸入（對話/任務/目的地/種子/endpoint/模型/key/槽位名，無 render 替代）、Godot 原生控制項（引擎主題渲染，非網頁元素，未重寫）。驗證 harness 兩版各 203 checks ALL OK（新增 T-WEB-88、舊斷言同步新行為，real snapshot）。未 push、未真機 iPad 驗證。
- `[x]` `T-CORE-20` 電線穿牆（Hu「電線怎麼穿牆」「我測試沒辦法」）：牆格電線藍圖交付/施工/跨牆連通端到端驗證修復；owner: Muse；檔案 core/src/lib.rs, web/index.html, web/pages-index.html, web/harness.mjs, PROGRESS.md, session.md

完成（2027-01-02，Muse，未 push）：根因 core 本就允許電線鋪牆下且施工可從牆邊做（新測試 wire_through_wall_end_to_end：牆列隔電池/燈、牆格電線藍圖交付施工、牆保留、燈跨牆通電），但 web 電線只能單格點按+確認、牆下電線被牆遮住看不見，Hu 測不出來。修 web 兩版：電線改拖曳拉線（L 形水平→垂直、rect 兩段部署、預覽逐格黃=可鋪含牆格/紅=深水或已有電線、顯示格數與廢金屬需求/庫存不足紅字、提示明寫可穿牆）、牆/門格電線在牆基上方繪製可見。Godot 本已拖曳部署（DRAG_BLUEPRINT_STRUCTURES 含 wire）。驗證 cargo 155/155、harness 兩版各 204 checks ALL OK（新增 T-CORE-20 斷言）。未 push、未真機 iPad 驗證。
- `[x]` `T-CORE-21` 電線材料銅/鐵皆可（Hu「電線需求有問題」「銅跟鐵應該都能製作電線」）：新增銅礦節點/銅礦石，電線每格需求改替代材料（銅礦石/鐵礦石/廢金屬任一×1），交付/缺料警示/預覽/建造費用全走替代合計；owner: Muse；檔案 core/src/lib.rs, web/index.html, web/pages-index.html, web/harness.mjs, client/main.gd, client/locales/{zh-Hant,en}.json, core/locales/{zh-Hant,en}.json, PROGRESS.md, session.md
完成（2027-01-02，Muse，未 push）：電線需求原僅廢金屬×1/格，Hu「銅跟鐵應該都能製作電線」。新增銅礦節點（12/100圖、山地加權同鐵）+銅礦石物品（分類/貿易價/重量/locales/web+Godot 標籤與礦脈色/微光，PNG 缺口走程式繪製 fallback）；電線需求改虛擬鍵 wire_metal，交付接受廢金屬/銅礦石/鐵礦石任一（偏好廢金屬>銅>鐵，鐵保留煉鋼），delivered 記實際物品故取消退還精確、永不生成虛擬物品；stock/demand/缺料警示/建造費用缺料紅/拖曳預覽（銅/鐵/廢金屬×N、庫存合計）/popup 已交付全走替代合計（web 兩版 stockFor/deliveredFor、Godot popup 同）；舊存檔待建電線藍圖 needs scrap_metal 載入遷移 wire_metal。新測試 wire_accepts_copper_iron_and_scrap（三種金屬各付一格建成、無假缺料、取消退銅、銅節點存在）。驗證 cargo 156/156、harness 兩版各 205 checks ALL OK（新增 T-CORE-21、real snapshot）、Godot headless check main.gd exit 0。未 push、未真機 iPad 驗證。
- `[x]` `T-CORE-22` 地圖資源一個月生存評估（Hu「評估地圖資源是否提供基本生存一個月」）：報告 docs/map-resource-month-evaluation.md——資源過剩一個數量級（食物約 33 倍月需求、木材約 18,000、礦物百至千級），瓶頸是保存期限/勞動搬運/襲擊傷病/社交衛生而非資源量；30 天無操作模擬 seed42 存活、seed2026 第22天襲擊傷病全滅（庫存仍有食物）。平衡調降建議未實作待 Hu 拍板。owner: Muse
- `[x]` `T-CORE-23` 礦物無山修復（Hu「現在的資源如礦物沒有山」）：新增岩層地形 code8（噪聲山脊、不可通行/建造、電線可穿岩、擋視線、營地24格平地、河岸清岩保渡口、營地四角14格保證石丘），石/鐵/銅/金/煤全嵌岩壁面（採礦站位保證）、廢金屬/殘骸/零件留平地，遺跡不覆蓋岩層/礦脈；web兩版+Godot岩層繪製/小地圖/popup山岩；owner: Muse；檔案 core/src/lib.rs, web/index.html, web/pages-index.html, web/harness.mjs, client/main.gd, client/minimap.gd, client/shaders/terrain_25d.gdshader, client/locales/{zh-Hant,en}.json, mods/core-params/params.json, docs/map-resource-month-evaluation.md, PROGRESS.md, session.md；驗證 cargo 158/158（新增 mountains_host_minerals_and_block_building）、harness兩版206 checks ALL OK（真快照含岩層）、Godot check main/minimap exit0。未 push、未真機 iPad 驗證。

- `[x]` `T-ART-08` 偽3D建議製作（Hu「照你建議製作吧，先把評估規格push」）：1資產自動檢查腳本 2素材密度規格 3水面焦散/雨漣漪 4Dual-Grid雪/草試點；owner: Muse；檔案 docs/pseudo-3d-pipeline-evaluation.md, tools/check_assets.py, docs/asset-density-spec.md, web/index.html, web/pages-index.html, web/harness.mjs, client/main.gd
完成（2027-01-02，Muse）：評估規格已 push f642eea。1 tools/check_assets.py（262 PNG 0 errors、322 warnings 既有白邊/貼邊，warnings 不擋）2 docs/asset-density-spec.md 3 web 兩版水面焦散+雨漣漪 4 Dual-Grid 雪/草試點 drawSnowDualGrid（+0.5 偏移四角 16 case，web 先行，Godot 未做）。harness 兩版 ALL OK（新增 T-ART-08）。實作未 push、未真機。

- `[x]` `T-WEB-90` 截圖修復2（Hu 截圖岩層/雪原）：岩層三角格紋、雪地格線、警示排版、礦標重疊、小地圖噪訊、泡泡底欄；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs, PROGRESS.md, session.md
完成（2027-01-02，Muse，未 push）：自審截圖——岩層逐格三角面+地層線成三角格紋，改連續岩體（均勻底+跨格色斑/裂紋、僅外露邊北緣亮邊/南崖漸層/東西側影）；雪地小數格寬接縫成格線，雪/岩 fillRect 外擴 0.6px 消除，雪堆更稀疏淡；警示 chips 參差改右欄 flex 統一、文字靠左，生產阻塞去配方公式（木材→木板×3）與（自動訂單）改 recipeShort，藍圖放置/建成資訊移出警示 tracker；礦/採指定圖示置中重疊小人，改去重+左上小徽章、小人站該格不畫；小地圖資源點 1.5px 橙噪訊改 1px 半透明、雪地底色加深、岩層加深；對話泡泡夾在底欄上方；小人列「閒置 取水」矛盾改只顯示方向；雪地樹/漿果叢加雪塵。web 兩版同步；harness 兩版各 209 checks ALL OK（新增 T-WEB-90，real snapshot 新雪原局含岩層 6753 格；舊 autosave 無岩層會 FAIL T-CORE-23，非本次回歸）。未真機 iPad 驗證。
- `[x]` `T-WEB-89` 截圖修復（Hu 截圖雪原/cabin2/警示/藍圖）：雪地格紋、cabin2 英文、警示對比與冗餘、藍圖棋盤；owner: Muse；檔案 web/index.html, web/pages-index.html, web/harness.mjs
完成（2027-01-02，Muse，未 push）：自審截圖——雪地逐格橢圓凹影+交替填色成格紋，改均勻底+4x3 區塊跨格雪堆+稀疏閃光；警示事件 cabin2/workshop 原始 id 改小木屋/工作間（humanizeEventText）；缺料警示共需=缺量時不重複顯示；WoW tracker 白字在雪地不可讀，加深色半透明底襯；藍圖 inset 棋盤改地板/牆全格連續、家具藍改暖棕、未施工不畫黑色進度條紋；指定圖示文字色明定 #FFF8EC；小地圖資源點縮小柔化（雪地黃點噪訊）。web 兩版同步；harness 兩版 208 checks ALL OK（新增 T-WEB-89）。未真機 iPad 驗證。
- `[x]` `T-CORE-24` 預製藍圖豐富化（Hu「藍圖豐富一點，包括簡化版的無電小屋」）：預製 2→12 種——簡化小屋（無電・5x4・睡袋x2・木板44、無燈/暖爐/電線）、小木屋、四人宿舍、帳篷營地、廚房、倉庫、衛浴間、醫療間、交誼間、工作間、農田、防禦哨；core enclosed_cells helper＋PREFAB_IDS 目錄序、prefab 成本補 wash_basin/shower/toilet/chess_table/campfire/well/growing（原落 default 木板2）；新藍圖全避科技門檻結構（prefab 放置無科技檢查，含門檻會繞過研究）；web 兩版藍圖選單改資料驅動（snap.prefabs 目錄序＋尺寸、PREFAB_ZH 名稱表供預覽/取消整組/缺料警示/事件人話、archSig 納入目錄）；Godot 本就資料驅動（build bar＋預製視窗），補 structure.*/prefab.* locales（core+client zh/en 各 +20 key）；owner: Muse；檔案 core/src/lib.rs, web/index.html, web/pages-index.html, web/harness.mjs, core/locales/{zh-Hant,en}.json, client/locales/{zh-Hant,en}.json, PROGRESS.md, session.md
完成（2027-01-02，Muse，未 push）：新測試 prefab_catalogue_rich_and_simple_cabin_unpowered（12 種、格位在足跡內、結構已知、無科技門檻、同層不重疊、簡化小屋無電力格且木板44<77、12 種×4 旋轉在空地全格放置不跳格）；HTTP 實測 cabin_simple/defense_post 放置 26/20 格＋取消整組；harness 兩版各 210 checks ALL OK（新增 T-CORE-24、T-WEB-89 斷言同步 prefabZh；pages 版 WASM 為舊 binary，目錄數斷言只驗 index，pages 靠 CI 從 source 重編）；Godot headless check main.gd exit 0。未真機 iPad 驗證。
- `[x]` `T-CORE-25` 煤炭高效燃料（Hu「設定為更高效燃料」）：發電機可燒煤、1 煤=參數化木材燃料單位（預設 3）、優先燒煤、拆除退還精確、web 煤礦說明更新；owner: Muse；檔案 core/src/lib.rs, mods/core-params/params.json, web/index.html, web/pages-index.html, web/harness.mjs, docs/production-chains.md, PROGRESS.md, session.md
- `[x]` `T-CORE-26` 新手導引任務鏈（Hu「另外增加新手導引任務，比如收集多少資源跟建造目標」）：教學步驟加數量目標（收集/建造/區域/研究）＋進度顯示，core+web/Godot+locales；owner: Muse；檔案 core/src/lib.rs, mods/tutorial/tutorial.json, core/locales/{zh-Hant,en}.json, web/index.html, web/pages-index.html, web/harness.mjs, client/main.gd, PROGRESS.md, session.md
- `[x]` `T-CORE-27` 七天新手任務規劃（Hu「先規劃七天的任務，讓小人就算沒有控制也能做到」）：docs/seven-day-onboarding-plan.md——逐日任務/數量/自主機制/玩家加速/驗收量測；owner: Muse；檔案 docs/seven-day-onboarding-plan.md, PROGRESS.md, session.md
- `[x]` `T-CORE-27` 七天任務依地圖類型變更（Hu「還要根據地圖類型變更，比如雪地應該要先取暖」）：教學步驟加 map_types 過濾、各類型首要任務置前（雪地營火取暖＋自主藍圖營火、沙漠儲水、森林木板、山地石材、河岸/海岸食物）、locales；owner: Muse；檔案 core/src/lib.rs, mods/tutorial/tutorial.json, core/locales/{zh-Hant,en}.json, PROGRESS.md, session.md
完成（2027-01-02，Muse，未 push）：發電機燃料改煤優先、木材其次；1 煤 = `power.coal_fuel_value`（params.json 可調，預設 3）木材單位，續航 3 倍；ObjectState 新增 `fuel_coal` 記煤 portion（比例燃燒、拆除退還煤/木精確、state_hash/snapshot 帶出）；web 兩版煤礦說明與發電機 popup 燃料標籤更新（原「燃料系統之後接」/「燃料（木材）」）；docs/production-chains 煤改 ✅。被動冷卻器維持燒木（蒸發式）、營火本無燃料消耗未動。驗證：新測試 coal_is_higher_efficiency_generator_fuel + physical_power 通過；全套 cargo 159 passed、2 failed（tutorial_engine/tutorial_events，平行 T-CORE-26/27 教學任務進行中，非本次回歸）；harness 兩版 ALL OK（新增 T-CORE-25）。未 push、未真機。
完成（2027-01-02，Muse，未 push）：教學步驟加 `map_types` 過濾（空=全類型），變體步驟置於 tutorial.json 最前故為該類型第一任務——雪地 warm_campfire（營火1，先取暖）、沙漠 desert_water（淨水15，先儲水）、森林 forest_planks（木板20）、山地 mountain_stone（石材20）、河岸 river_food／海岸 coast_food（食物20）；平原維持基準鏈 12 步、其餘 13 步。雪地取暖自主化：ensure_warmth 無營火/暖爐且無待建時自動在儲存區旁藍圖營火，小人不控制也能完成首要任務；非雪地不自動規劃。舊存檔 done 依共同步驟位置 remap、變體 fresh；TutorialEngine 跳過數量/異地圖步驟。locales zh/en +6。驗證：新測試 tutorial_quests_vary_by_map_type_snow_warmth_first 通過（七類型首任務/總數、雪地 400 tick 自主藍圖營火、建成完成、雪地存檔 hash roundtrip、平原不自動營火）；tutorial 測試 3 passed、1 failed（tutorial_events_skip_reset_and_save hash，平行 T-CORE-26 進行中既有失敗，非本次）。未 push、未真機。
完成（2027-01-02，Muse，未 push）：教學 4 步事件式擴為 12 步任務鏈——砍樹→收集木材30→收集食物15（食物/餐點/保存食合計）→儲存區12格→放藍圖→建成→床3張→營火1座→淨水20→種植區12格→社交→研究1項。mods/tutorial/tutorial.json 步驟加 goal{kind:stock|structure|zone|tech,ids,count} 資料驅動；core tick 判定數量目標（stock_of/structure_cells/zone_cells/unlocked_tech）、done latch（花掉庫存不取消完成）、snapshot steps 帶 progress/target/goal_kind；web 兩版教學面板顯示進度數字＋當前任務進度條；Godot 進度列加當前任務 x/y；core locales zh/en +8。驗證：新測試 tutorial_goal_quests_progress_and_latch（29/30 未完成、30 完成+事件、花掉不取消、床3 建造目標）、tutorial 4 tests 全過（含平行 T-CORE-27 地圖類型變體）、cargo 全套 162/162、harness 兩版各 212 checks ALL OK（新增 T-CORE-26）、Godot headless check main.gd exit 0。未 push、未真機 iPad 驗證。
