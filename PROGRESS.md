# PROGRESS.md — Nuwa 總進度看板與多 AI TODO List

> **狀態圖例**：`[x]` 已完成並 commit｜`[~]` 進行中／工作區已修改未 commit｜`[ ]` 待辦｜`[!]` 阻塞｜`[Z]` 延後至最後階段（音效）  
> **協作規則**：詳見 [AGENTS.md](AGENTS.md)。認領任務時請填入 `owner` 與預計觸碰檔案，避免平行 AI 撞檔。  
> **最後更新**：2026-12-30（修正非電力物件誤標未供電／停電與 `POWER_OBJ_KINDS` 限縮，125/125 測試通過並重新匯出，尚未 push）

---

## 1. 目前狀態快照（Active Workspace WIP）

- **Git 分支**：`master`（本地超前 origin，尚未 push）
- **Commit 分組規範**：同組功能（連同該功能更新的進度追蹤）可一起 commit；非同組功能與純規格／規範文件分開 commit（詳見 [AGENTS.md](AGENTS.md)）。
- **本批已完成**：
  - `T-UI-06`（`M-02`, `M-03`）：工作視窗升級為雙分頁 — **工作優先級矩陣**（`#EFE6D8` 隔行底色、頭像＋情緒點、`1–4`/`✕` 視覺層級＋勾選模式切換）與 **日程表 (24h)**（深木／靛藍／暖橘／苔綠畫筆、拖曳刷塗、日夜班預設）。
  - `T-UI-07`（`M-08`, `M-09`, `R-01`, `T-02`, `S-03`）：倉庫三大分類外框卡＋`item_*.png` 圖示＋趨勢 Badge、建築／預製視窗分類卡片＋鎖頭 `0.55`、地塊資訊藍圖詳情卡（施工進度條＋材料交付進度＋電網供電 Badge），並核對 `S-03` 已含 `render_scale` 與 `particle_density`。
  - [docs/ui-spec-progress-matrix.md](docs/ui-spec-progress-matrix.md) 達成 **58 / 58 ✅（0 🟡 / 0 ❌）**。
- **驗證狀態**：禁止 Emoji 掃描 `0` 筆；`main.gd` `--check-only` exit 0；`cargo test --lib` **121/121 通過**（Core 未動）。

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
| `[x]` | `T-UI-08` | 最終收尾修正規格（見 [docs/nuwa_ui_polish_spec_1230-2.md](docs/nuwa_ui_polish_spec_1230-2.md)）：全域 i18n 清內部 ID、深炭木標題列 `#F0E8DC` 對比、Pawn Inspector 4 分頁重組（狀態/裝備/技能/AI）、錨定物件資訊卡、小地圖復位與離線 AI Log 降噪 | 已完成 | `client/main.gd`, `client/i18n_data.gd`, `client/nuwa_window.gd`, `core/src/lib.rs` | `POL-01`–`POL-07` 全數達成（65/65 ✅） |
| `[x]` | `T-UI-07` | Phase 3：倉庫分類卡片＋`item_*.png` 圖示（`M-08`）、建築／預製卡片化、藍圖詳情卡（`M-09`）、確認設定選單渲染倍率與粒子密度（`S-03`） | 已完成 | `client/main.gd` | 倉庫／藍圖與設定對齊 `Godot_spec.md` §6.2 / §7.3 |

### P2 — 美術素材補齊（詳細表見 [docs/asset-object-matrix.md](docs/asset-object-matrix.md)）

| 狀態 | ID | 任務 | Owner | 相關檔案 | 驗收標準 |
|:---:|---|---|---|---|---|
| `[x]` | `T-ART-01` | Phase A：補齊 `tree_bamboo.png`、`res_stone.png`、`hostile_raider.png` 與 3 種農作物（`potato`/`rice`/`herb` 成長階段圖） | 已完成 | `client/assets/*`, `client/world_25d.gd`, `client/main.gd` | 消除世界自然物件與敵人程式假圖（全數手繪 PNG 接線） |
| `[x]` | `T-ART-02` | Phase B：核心高能見度建築／家具 PNG（`bed`, `sleeping_bag`, `campfire`, `chess_table`, `stove`, `crafting_bench`, `research_bench`, `well`, `water_tank`, `solar_panel`, `battery` 等 20 座＋`obj_caravan.png`＋`item_sleeping_bag.png`） | 已完成 | `client/assets/*`, `client/world_25d.gd`, `client/main.gd` | 2D / 2.5D 一致顯示並更新矩陣 |
| `[x]` | `T-ART-03` | 微調：`item_milk.png` 重繪為無耳玻璃牛奶瓶，徹底移除白塊 | 已完成 | `client/assets/item_milk.png` | 綠底檢視無白塊、瓶身完整 |

### P2 — 核心玩法與效能

| 狀態 | ID | 任務 | Owner | 相關檔案 | 驗收標準 |
|:---:|---|---|---|---|---|
| `[ ]` | `T-CORE-01` | 食物等級與殖民者飲食喜好（依使用者指示排至後續導入） | — | `core/src/lib.rs`, `docs/colonist-needs-priority-matrix.md` | 單元測試涵蓋心情加減 |
| `[ ]` | `T-PERF-01` | 250×250 規模在 Intel Panther Lake 355 內顯 1080p 實測 60 FPS | — | `client/world_25d.gd` | 俯瞰／微觀無 200ms 週期性掉幀 |

### Phase Z — 延後項目（最後製作）

| 狀態 | ID | 任務 | Owner | 相關檔案 | 驗收標準 |
|:---:|---|---|---|---|---|
| `[Z]` | `T-AUD-01` | 音效系統（`Ambient`/`BGM`/`UI` bus 池、UI SFX、對照 [docs/asset-object-matrix.md](docs/asset-object-matrix.md) 全部 cue、環境音與 BGM） | 延後 | `client/audio/*` | `[DEFERRED / 最後製作]` |

---

## 3. 近期已完成里程碑

- `[x]`（本次）`fix(core,client): scope power to electric objects` — 限縮 `object_powered()`／`build_object_json()` 僅對電力裝置輸出 `powered`/`network_id`、非電力物件恆視為不需要電力；機器人充電判定改依 `has_power_for_charge()` 避免孤立燈誤吃 `mood.power_outage`；client 新增 `POWER_OBJ_KINDS`、簡化未接線電器顯示、區分頂部列真停電與未接線電器、藍圖／家具下層電線改明確標示；新增單元測試 `non_power_objects_never_report_unpowered_or_network_id`（`125/125` 通過）
- `[x]` `ef67f83` `feat(assets,client): add building, nature, crop & raider sprites` — 補齊全部 32 張手繪水彩透明 PNG（20 座建築／家具＋商隊＋`tree_bamboo`＋`res_stone`＋`hostile_raider`＋6 張成長／成熟農作物＋`item_sleeping_bag`＋無白塊新版 `item_milk`），2D/2.5D 全面接線（4096 Atlas）並完成匯出
- `[x]` `50ab60b` `feat(client): reorganize Pawn Inspector 4-tabs & anchored Cell Popover` — 完成 `POL-03`/`POL-04`（`狀態`/`裝備`/`技能`/`AI` 四分頁、移除左下常駐座標框改點選處 `12px` 錨定彈出、自然物隱藏電網與耐久），**UI 矩陣 65/65 ✅ 達成**
- `[x]` `fee8d82` `fix(core,client): i18n cleanup, HUD polish & offline AI backoff` — 完成 UI Polish `POL-01`/`POL-02`/`POL-05`/`POL-06`/`POL-07`（離線 AI 退避降噪、`124/124` 測試通過、清除 `[警]`／raw ID／`[AI]`/`[對話]`、和紙對比 `#4A4238`、小地圖復位、警示換行、教學最小尺寸、野生動物座標欄寬、版本號移至設定頁）
- `[x]` `4b82712` `docs(spec): merge UI polish spec & update matrix` — 整併 `nuwa_ui_polish_spec_1230-2.md` 至 `Godot_spec.md` 並加入 `POL-01`–`POL-07`
- `[x]` `7d3ba4c` `feat(core,client): movable furniture & sleeping bag pack/deploy` — 開放所有可移動家具（床、睡袋、工作台、研究台、爐灶等）搬移／取消搬移；新增 RW 風格睡袋打包（`core:pack_sleeping_bag`）與快速展開（`deploy_sleeping_bag`）、捲軸睡袋貼圖、檢查器／右鍵／建造列捷徑與單元測試（123/123 通過）
- `[x]` `5ae6179` `fix(client): align resource picking & natural potato sprites` — 修正 2.5D/2D 礦點與零件重複 `+0.5` 偏移導致點選框錯位、`_pick_visual_cell()` 納入 billboard `inv_cos_pitch` 縮放與地面物品點選、重繪馬鈴薯 stage 2/3 為自然分枝葉莖與柔軟土壟
- `[x]` `770dc3c` `fix(client): 2.5D visual picking & non-overlapping inspectors` — 新增 2.5D 前後層螢幕空間精準物件／資源／藍圖／人物點選、大樹 2×2 選取框、左下 Hover 面板補齊藍圖／礦點／物品／作物／電線、`_layout_bottom_inspectors()` 自動並排或堆疊防止面板重疊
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
