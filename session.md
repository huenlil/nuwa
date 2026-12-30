# session.md — 當前 Session 交接紀錄

> 用途：防止 session 中斷或切換 AI 時遺失脈絡。**開工先看本檔與 [PROGRESS.md](PROGRESS.md)，收工必更新。**

- **最後更新時間**：2026-12-30（`+08:00`）
- **目前進度**：UI Spec v3 **58/58 ✅** ＋ 實測修正完成（2.5D 視覺圈選與礦點／零件對齊、自然分枝馬鈴薯、可搬移家具與睡袋打包／展開）；下一優先項目為 [nuwa_ui_polish_spec_1230-2.md](docs/nuwa_ui_polish_spec_1230-2.md)。
- **主要目標**：最新 `dist/nuwa-client.exe` 已順利覆蓋匯出，供實機驗收；接著可轉往 **P2**。
- **Commit 分組規範**：同組功能（連同該功能更新的進度追蹤）可一起 commit；非同組功能與純規格／規範文件分開 commit（詳見 [AGENTS.md](AGENTS.md)）。

---

## 1. 本次 Session 已完成並 Commit（僅本地，未 push）

- `b0b004c` `feat(core): hunt chain, species needs & combat AI`
- `1930c31` `docs: add asset and object matrix`
- `4c8e1ea` `feat(assets): add 39 item sprites for ground & haul`
- `6721e4e` `docs(spec): merge UI spec v3 and add progress matrix`
- `256c397` `docs(spec): merge night lighting readability spec`
- `7c7af1f` `docs: add multi-AI progress tracker and handoff guide`
- `8b5ebb6` `feat(core,client): rivers, wading, grid UI & night light`
- `33cdb07` `fix(client): add crop sprites & tile item fan-out`
- `8b997b3` `fix(core,client): clear dead pawn state & UI`
- `4aa6b82` `docs: sync progress and session handoff`
- `a5f3b55` `docs: clarify feature and progress commit rule`
- `9a05241` `feat(client): add charcoal window headers & clean HUD`
- `cbf454c` `feat(client): monochrome icons, badges & production bars`
- `69c9990` `feat(client): refactor Pawn Inspector v3 4-tab layout`
- `11caba7` `feat(client): add work/schedule & warehouse/blueprint cards`
- `827a30d` `fix(client): scale fonts, close tutorial & clean speech bubbles`
- `cdb36b5` `fix(client): 2.5D visual picking & non-overlapping inspectors`（含 `main.gd`, `world_25d.gd`, `PROGRESS.md`, `session.md`）
- `d8aef84` `UI Fix plan + temp changes`（研究樹縮放／即時解鎖、`作息` 捷徑、`docs/nuwa_ui_polish_spec_1230-2.md`）
- `4062c49` `fix(client): align resource picking & natural potato sprites`（修正礦點／零件重複 `+0.5` 偏移、`inv_cos_pitch` 圈選高度、重繪自然分枝馬鈴薯）
- （本次）`feat(core,client): movable furniture & sleeping bag pack/deploy`（`move_object`/`cancel_move_object`/`pack_sleeping_bag`/`deploy_sleeping_bag`、捲軸睡袋貼圖、檢查器／右鍵／建造列 UI）

---

## 2. 驗證與執行檔狀態

| 項目 | 結果 |
|---|---|
| `cargo test --manifest-path D:\AILab\nuwa\core\Cargo.toml --lib` | **123 passed; 0 failed** |
| `godot.cmd --headless --check-only`（`atlas_builder.gd`、`i18n_data.gd`、`world_25d.gd`、`main.gd`） | exit 0；0 錯誤 |
| `dist/nuwa-core-serve.exe` | 已安裝（`4,407,808` bytes，`2026/12/30 21:00:59`） |
| `dist/nuwa-client.exe` | 已重新匯出（`107,782,088` bytes，`2026/12/30 21:00:32`，exit 0，無鎖定） |

---

## 3. 目前阻塞點

- 無。兩份 release 執行檔皆已更新且無鎖定。

---

## 4. 接手後立即做的下一步（Next Actions）

1. 實機驗收新版 `dist/nuwa-client.exe` 中的 UI Spec v3 全套（`#2E2924` 標題列、0 彩色 Emoji、Pawn Inspector v3 4 分頁、生產進度條／雙邊圖示、工作優先級與 24h 日程表、倉庫分類卡、藍圖詳情卡）。
2. 轉入 **P2**：
   - `T-ART-01`：`tree_bamboo.png`、`res_stone.png`、`hostile_raider.png`（農作物 3×4 已完成）
   - `T-ART-02`：核心建築／家具 PNG（床、營火、棋桌、爐灶、工作台、研究桌、水井、儲水倉、太陽能板、電池）
   - `T-PERF-01`：250×250 規模內顯 1080p 實測 60 FPS
   - `T-CORE-01`：食物等級與飲食喜好
