# session.md — 當前 Session 交接紀錄

> 用途：防止 session 中斷或切換 AI 時遺失脈絡。**開工先看本檔與 [PROGRESS.md](PROGRESS.md)，收工必更新。**

- **最後更新時間**：2026-12-30（`+08:00`）
- **目前進度**：UI Spec v3 + UI Polish **65/65 ✅** ＋ Phase A/B 素材補齊 ＋ 電力狀態限縮 ＋ 獨立指令列／RW 框選／死亡原因顯示 ＋ **全域 i18n 外置與 `set_locale` 雙端同步完成**。
- **主要目標**：最新 `dist/nuwa-core-serve.exe` 與 `dist/nuwa-client.exe` 皆已重新建置／匯出，可供實機驗收。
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
- `2eebd02` `fix(client,core): scale UI & research fonts, close tutorial & instant unlock`（整併原 `c331312` 與 `d8aef84` 程式碼）
- `7aaa425` `fix(client): 2.5D visual picking & natural potato sprites`（整併原 `770dc3c`＋`5ae6179`）
- `8283172` `feat(core,client): movable furniture & sleeping bag pack/deploy`
- `4425b68` `docs(spec): merge UI polish spec & update matrix`
- `abffd69` `feat(core,client): complete UI polish spec POL-01 to POL-07`（整併原 `fee8d82`＋`50ab60b`，**65/65 ✅**）
- `885bec7` `feat(assets,client): add building, nature, crop & raider sprites`（補齊 32 張手繪 PNG 並接線 2D/2.5D）
- `18eebe2` `fix(core,client): scope power to electric objects`
- `74abf64` `feat(core,client): orders bar, box select & death cause`（整併原 `61f6446`＋`ed11afb`＋`a3989bd`＋`983cf86`：單排指令／藍圖列、2D/2.5D 框選與 `_input()` 保護、成熟作物採集與再生提示、指令標記底框、物件彈窗標題與 `fetch_water` 地形碼、死亡原因記錄／回填／UI 顯示）
- （本次）`refactor(i18n): externalize all UI strings to locales`（`client` 1,504 keys、`core` 547 keys、`0` 硬編碼中文於 `client/**/*.gd`、`set_locale` 雙端同步、修復 `room.*`/`personality.*`/`body_part.*`/core 錯誤翻譯）

---

## 2. 驗證與執行檔狀態

| 項目 | 結果 |
|---|---|
| `cargo test --manifest-path D:\AILab\nuwa\core\Cargo.toml --lib` | **127 passed; 0 failed** |
| i18n 靜態稽核 | `client/locales`: **1,504 keys**、`core/locales`: **547 keys**；key / format parity 100%；`en.json` 0 CJK；`client/**/*.gd` 0 硬編碼中文 |
| `godot.cmd --headless --check-only`（`main.gd`, `nuwa_window.gd`, `minimap.gd`, `atlas_builder.gd`, `i18n_data.gd`, `tech_tree.gd`, `world_25d.gd`） | exit 0；0 `SCRIPT ERROR` / `Parse Error` |
| 雙語 smoke test（`NuwaI18n` `zh-Hant` / `en`） | `SMOKE_I18N_PASS`（`food` / `room.cabin` / `personality` / `mood.weather` / `death_cause` / `era` / `menu_orders` / `translate_core_error`） |
| `dist/nuwa-core-serve.exe` | 已安裝（`4,449,280` bytes，`2026/12/30 23:57:57`） |
| `dist/nuwa-client.exe` | 已重新匯出（`108,720,416` bytes，`2026/12/30 23:57:27`，exit 0，無鎖定） |

---

## 3. 目前阻塞點

- 無。兩份 release 執行檔皆已更新且無鎖定。

---

## 4. 接手後立即做的下一步（Next Actions）

1. 實機驗收新版 `dist/nuwa-client.exe` 中的雙語切換（繁中／英文、`set_locale` 即時同步；部分已開啟的靜態 modal 標題切換語系後建議重開該視窗或遊戲以完整刷新）與 UI 項目（房間名稱、性格、傷口部位、研究視窗與錯誤提示）。
2. 確認先前截圖中派系訴求的 `medical_care` raw key 是否仍出現，若仍出現再補 `demand.*` i18n 對照。
3. 轉入 **P2**：
   - `T-PERF-01`：250×250 規模內顯 1080p 實測 60 FPS
   - `T-CORE-01`：食物等級與飲食喜好
