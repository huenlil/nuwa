# UI Spec v3 參照與實作進度矩陣（UI Spec Progress Matrix）

> 本文件依據已整併之唯一權威 UI 規格書 [Godot_spec.md](file:///D:/AILab/nuwa/docs/Godot_spec.md)（§4–§7、§9，含 UI Spec v3、ADR-11/15/26），對照目前用戶端實作（[honogurashi_theme.tres](file:///D:/AILab/nuwa/client/ui/honogurashi_theme.tres)、[nuwa_window.gd](file:///D:/AILab/nuwa/client/nuwa_window.gd)、[tech_tree.gd](file:///D:/AILab/nuwa/client/tech_tree.gd)、[main.gd](file:///D:/AILab/nuwa/client/main.gd)）逐項盤點，作為後續 UI 調整與驗收的追蹤表單。
>
> **圖例**：`✅ 已完成`｜`🟡 部分完成／待匯出或補細節`｜`❌ 待實作`

---

## 0. 總覽摘要

| 類別 | 對應章節 | 項目數 | ✅ 已完成 | 🟡 部分 | ❌ 待實作 | 主要實作檔 |
|---|---|:---:|:---:|:---:|:---:|---|
| **全域主題與 Design Tokens** | §4 | 10 | 10 | 0 | 0 | [honogurashi_theme.tres](file:///D:/AILab/nuwa/client/ui/honogurashi_theme.tres)、[main.gd](file:///D:/AILab/nuwa/client/main.gd) |
| **防陽春五條鐵律** | §4.1 | 5 | 5 | 0 | 0 | [nuwa_window.gd](file:///D:/AILab/nuwa/client/nuwa_window.gd)、[main.gd](file:///D:/AILab/nuwa/client/main.gd) |
| **HUD 五大區塊** | §5 | 6 | 6 | 0 | 0 | [main.gd](file:///D:/AILab/nuwa/client/main.gd)、[minimap.gd](file:///D:/AILab/nuwa/client/minimap.gd) |
| **基礎浮動視窗 (`NuwaWindow`)** | §6.1 | 6 | 6 | 0 | 0 | [nuwa_window.gd](file:///D:/AILab/nuwa/client/nuwa_window.gd) |
| **核心管理面板** | §6.2 | 21 | 21 | 0 | 0 | [main.gd](file:///D:/AILab/nuwa/client/main.gd)、[tech_tree.gd](file:///D:/AILab/nuwa/client/tech_tree.gd) |
| **系統選單** | §7 | 5 | 5 | 0 | 0 | [main.gd](file:///D:/AILab/nuwa/client/main.gd) |
| **夜晚光影與可讀性** | §4.2 | 5 | 5 | 0 | 0 | [main.gd](file:///D:/AILab/nuwa/client/main.gd)、[world_25d.gd](file:///D:/AILab/nuwa/client/world_25d.gd)、[atlas_builder.gd](file:///D:/AILab/nuwa/client/atlas_builder.gd)、[paper_vignette.gdshader](file:///D:/AILab/nuwa/client/ui/paper_vignette.gdshader) |
| **UI Polish 最終收尾** | §6.2 / §7 | 7 | 7 | 0 | 0 | [main.gd](file:///D:/AILab/nuwa/client/main.gd)、[i18n_data.gd](file:///D:/AILab/nuwa/client/i18n_data.gd)、[nuwa_window.gd](file:///D:/AILab/nuwa/client/nuwa_window.gd)、[lib.rs](file:///D:/AILab/nuwa/core/src/lib.rs) |
| **合計（Godot 規格）** | — | **65** | **65** | **0** | **0** | — |
| **2026-12-31 增補（Godot minimap/解析度/選人＋web T-WEB-02~15）** | §10 | 17 | 17 | 0 | 0 | `client/main.gd`、`client/minimap.gd`、`client/project.godot`、`web/index.html`、`web/pages-index.html`、`web/harness.mjs` |

---

## 1. 全域主題與 Design Tokens（`Godot_spec.md` §4）

| ID | 規格項目 | 目標 Token / 數值 | 狀態 | 現況與待辦說明 |
|---|---|---|:---:|---|
| T-01 | 和紙淺底（視窗內容區） | `#F3ECE1`（92%–95%） | ✅ | 已於 [honogurashi_theme.tres](file:///D:/AILab/nuwa/client/ui/honogurashi_theme.tres) 定義 |
| T-02 | 卡片微深底／隔行底色 | `#EFE6D8`（邊框 `#D5C8B5` 1px） | ✅ | 已全面套用至系統視窗 6 分頁、Pawn Inspector v3、倉庫分類卡、工作優先級與日程表、建築與預製藍圖卡 |
| T-03 | 暖炭深底（視窗標題列／小地圖外框） | `#2E2924`（禁純黑） | ✅ | 已於 `NuwaWindow.setup_chrome()` 統一實作 `#2E2924` 獨立頂部標題列，套用至全部 9 個 Modal 與 5 個浮動 HUD 視窗 |
| T-04 | 深木邊框 | `#5A4A3A`（`2px`） | ✅ | 已於 `StyleBoxFlat_panel` / `btn` 套用 |
| T-05 | 朱紅印章強調色 | `#C85A44` | ✅ | 已用於 Hover、選中態、危急與倍速高亮 |
| T-06 | 苔綠狀態色 | `#6B8E63` | ✅ | 已用於健康、執行中與良好指標 |
| T-07 | 暖黃警示色 | `#D49A3A` | ✅ | 已用於警示文字／需求條過渡 |
| T-08 | 狀態輔助色（移動藍／休息靛藍） | `#5B7FA6` / `#4E5678` | ✅ | 已套用至 Pawn Inspector v3 置頂 Status Banner Badge（工作苔綠／移動暖藍／戰鬥朱紅／休息靛藍） |
| T-09 | 分級圓角規範 | 視窗／鈕 `8–10px`、卡／Badge `4–6px`、膠囊 `12–16px` | ✅ | 主題與表格面板已符合 |
| T-10 | 陰影與內距留白 | `shadow_size 6–8px`、`offset (0,3)`、內距 `12–16px` | ✅ | 主題 `StyleBoxFlat` 已套用 |

---

## 2. 防陽春五條鐵律（`Godot_spec.md` §4.1）

| ID | 鐵律 | 狀態 | 現況與落差 |
|---|---|:---:|---|
| R-01 | 禁止「純文字列表＋遠端按鈕」；獨立 Card／格線且中段空白 `≤ 15%` | ✅ | 系統視窗 6 分頁、倉庫分類卡、工作優先級／日程表、建築分類卡、預製卡與藍圖詳情卡全數 Card 化／格線化 |
| R-02 | 強制獨立 `#2E2924` 標題列與明確 Tab 選中態 | ✅ | 全遊戲浮動視窗已統一套用 `#2E2924` 深炭木標題列（僅頂部圓角、`#F0E8DC` 淺字、關閉鈕）；系統視窗 Tab 選中態已修正 |
| R-03 | 嚴禁系統彩色 Emoji，統一改用單色向量／SVG 或和風圖示 | ✅ | `main.gd`、`i18n_data.gd`、`locales/*.json` 全數清除彩色 Emoji（驗證 0 筆），改用單色漢字印記、幾何符號與 ADR-11 `||/1x/3x/6x` |
| R-04 | 進度類必用 **ProgressBar**；分類／狀態禁用文字括號改用 **Badge / Chip** | ✅ | 共用 `_make_badge()` 已套用至生產（工作站、自動、狀態）、野生動物（獵殺／馴養）、遠征（遠征中／待命）；生產訂單改用 `ProgressBar`；配方改雙邊 `item_*.png` 圖示流 |
| R-05 | 未解鎖／不可用項整卡透明度 `0.55` ＋單色深木鎖頭圖示 | ✅ | 新增 `_get_lock_icon()` 單色深木鎖頭貼圖，生產配方與建造列未解鎖項皆套用 `modulate.a = 0.55` ＋鎖頭圖示 |

---

## 3. HUD 五大區塊（`Godot_spec.md` §5）

| ID | 區域 | 規格約束 | 狀態 | 現況與落差 |
|---|---|---|:---:|---|
| H-01 | **左上：時間／天氣／倍速膠囊** | 季節、日期、24h、天氣、氣溫、`||`/`1x`/`3x`/`6x`（ADR-11 朱紅高亮） | ✅ | 已實作 |
| H-02 | **正上方：分層關鍵資源條** | 僅關鍵資源＋趨勢箭頭，**嚴禁內部編號 `#0–#7`、`停電#0.0`** | ✅ | 已移除 `電網9` 與 `停電#0.0…` 內部編號，改為精簡彙總 `・停電 N 處`，Tooltip 改 1-based 整數編號 |
| H-03 | **右上：可折疊警報捲軸** | 朱紅／暖黃／苔綠分級、點擊平滑移鏡、**禁混入一般「命令取消」Log** | ✅ | 已透過 `ALERT_IGNORED_KINDS` 與文字過濾排除 `order_cancelled`/`blueprint_cancelled`/`取消命令` 等一般系統 Log |
| H-04 | **右下：圓角深木框小地圖** | 預設 `340×404` 設計單位（2026-12-31 Hu 拍板放大，取代舊 `160–200px`）、靜態地形快取、200ms 僅更動態點與視框 | ✅ | [minimap.gd](file:///D:/AILab/nuwa/client/minimap.gd)：標題字級改 content font、−/+ 鈕與滾輪縮放 200–520（存 `ui_settings.json` `minimap_w`）；四解析度截圖驗證（見 §10 G-01） |
| H-05 | **正下方：建造列與主分頁膠囊列** | `Tab` 切換建造列、主分頁膠囊列 | ✅ | 已實作 |
| H-06 | **中央開闊度** | 預設收合生產／工作／教學視窗，中央保持 `≥ 75%` 開闊 | ✅ | 大型視窗預設隱藏，Pawn Inspector 已改為緊湊 `400×520` 四分頁版面 |

---

## 4. 基礎浮動視窗元件 `NuwaWindow`（`Godot_spec.md` §6.1）

| ID | 能力 | 狀態 | 備註 |
|---|---|:---:|---|
| W-01 | 標題列拖曳＋Viewport 邊界 Clamp | ✅ | [nuwa_window.gd](file:///D:/AILab/nuwa/client/nuwa_window.gd) 已實作 |
| W-02 | 角落／邊緣拖曳縮放＋`min_win_size` | ✅ | 已實作 |
| W-03 | 點擊置頂（`move_to_front()`）＋`ESC` 關閉焦點視窗 | ✅ | 已實作 |
| W-04 | 佈局與尺寸記憶（`user://ui_settings.json`） | ✅ | 已實作 |
| W-05 | GPU 友善開關微動畫（`scale` + `modulate.a` `0.12–0.18s`） | ✅ | 已實作 |
| W-06 | **統一內建 `#2E2924` 深炭木標題列（僅頂部圓角）** | ✅ | 已於 `NuwaWindow.setup_chrome()` 實作並套用至全部 9 個 Modal 與 5 個浮動 HUD 視窗 |

---

## 5. 核心管理面板細部進度（`Godot_spec.md` §6.2）

### 5.1 小人（殖民者）深度資訊視窗（Pawn Inspector — v3 重構重點）

| ID | 規格項目 | 狀態 | 現況與落差 |
|---|---|:---:|---|
| P-01 | 預設尺寸 `400×520 px`（禁超長垂直滾動蓋滿畫面） | ✅ | 已於 `_apply_font_size` 設為 `400×520`（`min_win_size = 330×380`）並拆為 4 分頁 |
| P-02 | 固定頂部 Header（`≤ 88px`，`#2E2924` 標題列＋頭像＋`徵召 [R]`＋`取消命令`） | ✅ | 固定於 `insp_scroll` 之上，含圓角角色頭像、名稱／副標、`徵召 (R)` 與 `取消命令` |
| P-03 | 置頂高對比 **Status Banner**（Now 狀態 Badge＋迷你 ProgressBar／Next／危急膠囊／可點擊大方向標籤） | ✅ | 固定於 Header 下方，含 `#6B8E63`/`#5B7FA6`/`#C85A44`/`#4E5678` Badge、行動進度條、危急膠囊、`接著：` 與可點擊方針鈕 |
| P-04 | **分頁 1：`需求 / 心情`（ADR-26）** — 2 欄×6 核心需求條＋心情修飾詞 Card 列表 | ✅ | 置頂心情條＋2×3 核心需求卡（動態漸層色與 `%`）＋心情修飾詞 Thought Log 卡片 |
| P-05 | **分頁 2：`健康`（ADR-13）** — 4 百分比卡＋傷病 Card＋**疾病 vs 免疫雙條賽跑**＋醫療政策下拉 | ✅ | 2×2 百分比卡、苔綠「狀況良好」卡、傷病 Card 內病程／免疫雙條賽跑、醫療政策選單 |
| P-06 | **分頁 3：`裝備`** — 負重 ProgressBar＋衣物／武器／彈藥／攜帶物獨立 Card | ✅ | 負重進度卡＋衣物／武器／攜帶物獨立 Card（含 `item_*.png` 圖示）＋義體安裝卡 |
| P-07 | **分頁 4：`技能 / AI`** — 背景特質 Chip、技能 **2 欄 × 6 列** ProgressBar、底部預設收起 AI 方向 | ✅ | 物種／背景／特質圓角 Chip、12 技能 2×6 進度條＋熱情星標、底部預設收折 AI 與近期對話 |

### 5.2 生產視窗（Production / Orders，v3）

| ID | 規格項目 | 狀態 | 現況與落差 |
|---|---|:---:|---|
| PR-01 | 裝置篩選列＋用途分類篩選列（同步篩選佇列與配方） | ✅ | 已實作並隨執行檔匯出（含數量與高亮） |
| PR-02 | 格線表格、斑馬紋底色、產出 `20×20` 圖示 | ✅ | 已實作並隨執行檔匯出 |
| PR-03 | 訂單佇列 **ProgressBar**（完成／目標／剩餘） | ✅ | 已於 `_add_grid_row` 實作 `count`/`until`/`forever` 三模式進度條與說明文字 |
| PR-04 | 圓角顏色 **Badge / Chip**（工作站、自動、執行中／等待／缺料） | ✅ | 已全數替換為 `_make_badge()` 圓角顏色膠囊 |
| PR-05 | 配方材料→產出雙邊 `item_*.png` 圖示＋未解鎖 `0.55` 透明度與單色鎖頭 | ✅ | 已實作 `io_maps` 雙邊 `18×18` 圖示流、`modulate.a = 0.55` 與 `_get_lock_icon()` |

### 5.3 其他核心面板

| ID | 面板 | 規格重點 | 狀態 | 現況與落差 |
|---|---|---|:---:|---|
| M-01 | **科技樹（ADR-15）** | 5 階橫向卷軸、貝茲曲線、已完成印章／研究中進度條 | ✅ | [tech_tree.gd](file:///D:/AILab/nuwa/client/tech_tree.gd) 已完整實作 |
| M-02 | **工作優先級矩陣** | `#EFE6D8` 隔行底色、頭像＋情緒點、`1–4`/`X` 視覺層級區分 | ✅ | 已重構為 `#EFE6D8` 隔行表、角色小頭像＋情緒色點、`1–4`/`✕` 層級樣式與勾選模式切換 |
| M-03 | **日程表（Schedule）** | 24h 色帶格子（深木／靛藍／暖橘／苔綠）＋拖曳刷塗 | ✅ | 已整合於工作視窗「日程表 (24h)」分頁，含 4 色畫筆、點擊／拖曳刷塗與日班／夜貓子預設鈕 |
| M-04 | **動物與野生（Animals / Wildlife）** | Def/Mod 多物種、物種篩選、圖示＋格線／Card＋指令切換 | ✅ | 已改格線＋物種篩選＋`20×20` 圖示＋獵殺／馴養 Badge，並清除彩色 Emoji |
| M-05 | **貿易（Trade）** | 電池狀態列、分類篩選、商隊／遠端目錄／訂單格線＋圖示 | ✅ | 已改格線＋分類篩選＋`20×20` 圖示並匯出 |
| M-06 | **派系／組長（Factions & Leader）** | 組長卡、推選表、修正後分工表（`action_id`/`reason`/`status`）、派系與訴求表 | ✅ | 已修正分工表 `pawn → pawn` bug 並改格線匯出 |
| M-07 | **遠征（Expedition）** | 目的地地圖表、選成員表、發射列、進行中表＋預覽 | ✅ | 已改格線＋遠征中／待命 Badge，並清除彩色 Emoji |
| M-08 | **倉庫與產銷平衡（Warehouse）** | 三大分類卡片＋庫存條＋每分鐘趨勢（`+2/m`、`-1/m`）＋物資圖示 | ✅ | 已重構為分類外框卡片、`20×20` `item_*.png` 圖示、庫存條與每小時趨勢 Badge |
| M-09 | **建造藍圖詳情（Blueprint Card）** | 材料進度條、道路連接加成、電網 `network_id` 與供電狀態 | ✅ | 已於地塊資訊視窗加入專屬 `#EFE6D8` 藍圖詳情卡（施工進度條、逐項材料交付進度條與電網供電 Badge） |

---

## 6. 系統選單（`Godot_spec.md` §7）

| ID | 選單 | 狀態 | 現況 |
|---|---|:---:|---|
| S-01 | 啟動主選單（動態背景、垂直排列、Hover 印章點） | ✅ | 已實作 |
| S-02 | 暫停選單（`ESC`、無即時全螢幕高斯模糊、離開存檔確認框） | ✅ | 已實作 |
| S-03 | 設定選單四分頁（畫面／音效／操作／遊戲性＋獨立 AI 分頁） | ✅ | 已實作並核對確認包含 `render_scale`（`0.75×/1.0×/1.25×`）與 `particle_density` 滑桿 |
| S-04 | 存檔／讀檔雙欄（左列表＋右截圖預覽） | ✅ | 已實作 |
| S-05 | 鍵盤操作與淡入淡出轉場 | ✅ | 已實作 |

---

## 7. 夜晚光影與可讀性（`Godot_spec.md` §4.2）

| ID | 規格項目 | 目標值 | 狀態 | 現況與待辦說明 |
|---|---|---|:---:|---|
| N-01 | 夜晚全域環境光底線 | `#5B698C`–`#6A789B`（黃昏 `#E8A67A` 平滑 Lerp） | ✅ | 已於 `8b5ebb6` 調升為 `#637193` 並匯出 |
| N-02 | 柔和琥珀局部暖光與重疊衰減 | `#FFE0A8`、高斯羽化至 0、能量 40%–55%、重疊 Clamp | ✅ | 已於 `8b5ebb6` 完成高斯羽化＋鄰燈重疊衰減並匯出 |
| N-03 | 網格與藍圖吃進日夜調色 | 夜間藍圖透明度 `0.45–0.60`、淡暖灰／靛藍 | ✅ | 已於 `8b5ebb6` 讓 2D/2.5D 藍圖吃進 `day_tint` 並調整夜間 Alpha |
| N-04 | 雨絲粒子與暗角降干擾 | 雨絲 Alpha `0.20–0.30`、`#B8C8DC`、降密度；暗角 `≤ 15%` | ✅ | 已於 `8b5ebb6` 降至雨絲 `#B8C8DC` Alpha `0.26`/`420`、暗角 `0.12` |
| N-05 | 夜晚角色底光與腳底標記圈 | 受光下限高地形 10%–15%、腳底圓環 Alpha `0.20–0.30` | ✅ | 已於 `8b5ebb6` 提亮夜間底光 12%–16% 並加腳底淡環 |

---

## 8. 建議實作排程

- **Phase 1 — 全域骨架與防陽春基礎**
  - 完成 `T-03` / `W-06`（全浮動視窗統一 `#2E2924` 深炭木標題列）。
  - 完成 `R-03`（統一單色向量／和風小圖示，移除全部 64+ 處系統彩色 Emoji）。
  - 完成 `R-04` 共用元件（圓角顏色 Badge/Chip 工廠函式）與 `H-02`（清理頂部資源條 `#0.0/#1.0` 內部編號）。
- **Phase 2 — Pawn Inspector v3 完整重構**
  - 完成 `P-01`–`P-07`（`400×520`、固定 Header `≤88px`、置頂 Status Banner、4 分頁、疾病／免疫雙條、技能 2×6）。
- **Phase 3 — 生產／工作矩陣／倉庫對齊**
  - 完成 `PR-03`–`PR-05`（訂單 ProgressBar、雙邊物資圖示、Badge、`0.55` 鎖定態）。
  - 完成 `M-02`（工作矩陣隔行底色、頭像情緒點、`1–4` 顏色層級）。
  - 完成 `M-08`、`M-09`（倉庫與藍圖卡片化＋物資圖示）與 `S-03` 補齊渲染倍率選項。

---

## 9. UI Polish 最終收尾驗收（[nuwa_ui_polish_spec_1230-2.md](file:///D:/AILab/nuwa/docs/nuwa_ui_polish_spec_1230-2.md)）

| ID | 驗收項目 | 狀態 | 備註 |
|---|---|:---:|---|
| POL-01 | 全畫面無 `water_shortage`、`slept indoors`、`make_*`、`home`、`fallback`、版本 hash 等 raw ID，且無 `[警]` 文字括號 | ✅ | 已補 `TRAITS_ZH`/`RECIPES_ZH`/`map_name`/`reason_name`/`ai_rationale_text`、`mood.slept_indoors`、版本移至設定頁、清除 5 處 `[警]` |
| POL-02 | 所有 `#2E2924` 深炭木標題列皆為 `#F0E8DC` 淺字；和紙底品項文字對比 `≥ #4A4238` | ✅ | `NuwaWindow` 強制 `#F0E8DC`、`COL_MUTED` 加深至 `#4A4238` |
| POL-03 | Pawn Inspector 重組為 **`狀態` / `裝備` / `技能` / `AI`** 四分頁，去重複與 0 庫存義肢單行收合 | ✅ | 已重組 `狀態`（健康 2×2＋條件失血＋需求＋心情）、`裝備`（去重複紅字、並排鈕、0 庫存義肢單行）、`技能`（去重複職業 Chip＋2×6 條）、獨立 `AI` 分頁 |
| POL-04 | 移除左下角常駐座標框；物件資訊卡改為**點選處 `12px` 錨定彈出**，自然物隱藏電網／重複耐久 | ✅ | 已移除左下常駐 `tile_info_panel`，改為緊湊 `fit-content` 錨定彈出（Viewport Clamp／再點關閉／自然物隱藏電網與耐久／並排小鈕） |
| POL-05 | 關閉 Debug Console 後右下角小地圖正常顯示 | ✅ | `minimap_panel` `z_index = 2` 且關閉 `debug_win` 強制恢復顯示與置前 |
| POL-06 | 野生動物座標單行不折行；警示與事件自動換行、教學最小尺寸、殖民者卡上內距與 1080p 預設校準 | ✅ | 座標欄 `min_w = 96`、警示寬度 `300px` 換行、教學 `320×150`、頭像卡內距與 1080p 預設 |
| POL-07 | 離線 AI 狀態下停止每 200 tick 重複刷 `os error 10061`，僅狀態變更或手動重連記錄 | ✅ | Core 新增 `ai_offline` 退避機制與單元測試（124/124 通過） |


---

## 10. 2026-12-31 增補（Godot ＋ web，T-DOC-02 同步）

> 證據欄：`截圖`＝Godot headless+xvfb 或 Hu 實機截圖；`harness`＝`web/harness.mjs` real-snapshot 兩版 ALL OK；`test`＝`cargo test --lib`。web 項目未真機 iPad 驗證者誠實標 🟡 證據等級（功能 ✅、真機待 Hu 部署確認）。

### 10.1 Godot

| ID | 項目 | 狀態 | 現況與證據 |
|---|---|:---:|---|
| G-01 | minimap 放大＋縮放、UI 解析度規劃 720p–4K | ✅ | minimap 216×242→340×404、標題 11px→content font、−/+ 與滾輪縮放 200–520 持久化；`project.godot` 設計基準 1920×1080＋`stretch canvas_items/expand`（720p×0.67、1080p×1、1440p×1.33、4K×2）；證據：四解析度截圖無 script error、無重疊裁切 |
| G-02 | Inspector 400×520（Hu 拍板改 spec，取代 360×440） | ✅ | 四分頁單行列全可見不捲動、選中態朱紅 `#C85A44`；證據：截圖 `nuwa-inspector-tabs.png`（T-UI-09/T-DEC-01）。疾病雙條寬度壓縮未截圖驗證（缺口） |
| G-03 | 開場 3 人選人畫面 | ✅ | 主選單「新聚落」→8 人卡（頭像/技能/性格/背景）勾恰好 3／隨機／確認，sprite 用 `char_index`；證據：截圖 `nuwa-char-select.png`、check-only exit 0（T-UI-10）。英文 background 為 slug 值（缺口） |

### 10.2 web（兩版同步：`index.html` server 版＋`pages-index.html` Pages 版）

| ID | 項目（PROGRESS） | 狀態 | 現況與證據 |
|---|---|:---:|---|
| WEB-02 | inspector 分頁（狀態/裝備/技能/AI，同 Godot）＋iPad 全顯示 | ✅🟡 | sticky 分頁列、viewport meta＋`100dvh`＋safe-area、pawnbar/庫存/events/inspector 不重疊；證據：harness 分頁/viewport 斷言兩版 ALL OK、node --check；未真機 iPad |
| WEB-03 | 分頁過濾修正（狀態頁混裝備） | ✅🟡 | 移除狀態頁衣物/武器/義肢重複三行；證據：harness segment 斷言兩版 ALL OK |
| WEB-04 | 選單/HUD 修復＋設定整併＋minimap 讓位 | ✅🟡 | 點擊無反應根因（每幀 innerHTML 重建吃 click）改 pointer 凍結；面板限高捲動＋sticky ✕＋面板外關閉；設定單一入口分頁（選單/AI/存檔/種子/教學/顯示/除錯）；minimap 不被蓋；證據：harness 四項斷言兩版 ALL OK |
| WEB-05 | inspector 縮小＋可收合＋視窗互斥 | ✅🟡 | `min(300px,32vw)`（後續 review 再縮 260px，見 WEB-09）、開面板收合 inspector、選人展開關面板；證據：harness 尺寸/互斥斷言 |
| WEB-06 | HUD 左右平衡 | ✅🟡 | inspector 左欄、events/minimap/庫存/時鐘右欄（時鐘後移 topbar，見 WEB-14）；證據：harness 定位斷言 |
| WEB-07 | 地形/物品點擊 popup＋pawn 卡縮小 | ✅🟡 | 移除常駐地形欄，`#objpopup` 近點擊 clamp、再點/Esc/✕ 關閉、保留小人選取；pawn 卡 92×64→76×44（後續 64×38）；證據：harness popup 功能測試 |
| WEB-08 | 新聚落移入設定「遊戲」分頁 | ✅🟡 | bottombar 無常駐新聚落、confirm 防誤觸；證據：harness 斷言。**未 push**（Hu 取消該批 push） |
| WEB-09 | UI 全面 review：地圖可視最大化 | ✅🟡 | 常駐 HUD 佔比 48%→15%（地圖可視 52%→85%，1180×820 估算）；inspector/events/其他庫存預設隱藏、泡泡限 4 去堆疊、修設定後地圖點擊永久攔截 bug、Esc 關面板、面板全互斥；證據：harness 六項斷言。**未 push** |
| WEB-10 | topbar 精簡＋chip hover 細節 | ✅🟡 | 只留食物/飲水/電力/人口（＋敵對警示），其餘收「資源 ▾」popup；每 chip hover/點擊細節（組成/人均天數/警示門檻）；證據：harness 斷言。**未 push** |
| WEB-11 | topbar 移除世界種子 | ✅🟡 | 種子只在設定種子分頁；證據：harness 斷言。**未 push** |
| WEB-12 | History 面板＋bottombar 分組＋events 警示 badge | ✅🟡 | `#historywin` 事件/決策分頁（去重上限 200/80、可點跳轉）；bottombar 建造/管理/世界分組、設定 sticky；events 改「⚠ 警示 N」點擊展開；證據：harness 功能測試（index 123 checks）。**未 push** |
| WEB-13 | 時鐘精簡 | ✅🟡 | 只留時段圖示＋第 N 天＋速度，季節/天氣/溫度 hover；證據：harness clock slim 斷言。hover 觸控不顯示（已知限制）。**未 push** |
| WEB-14 | 時鐘移 topbar | ✅🟡 | survivalbar 右端，右下 clockbar 移除，inspector bottom 132→66；證據：harness 斷言（126 checks）。**未 push** |
| WEB-15 | 全 UI 移除 tick 顯示 | ✅🟡 | `fmtDayTime`/`fmtDur` 改天數/時刻/約 X 天小時，debug 分頁除外；證據：harness 斷言。**未 push** |

### 10.3 已知不一致／缺口（誠實標）

| 項目 | 狀態 | 說明 |
|---|:---:|---|
| Godot 設定分頁（顯示/音訊/操作/玩法）vs web（遊戲/選單/AI/存檔/種子/教學/顯示/除錯） | 🟡 | 兩端分頁定義不一致，未整併 |
| Godot minimap 340×404 vs web 110px | 🟡 | 尺寸策略不同（桌面 vs iPad），未對齊 |
| web T-WEB-08~15 未 push、未真機 iPad 驗證 | 🟡 | 本地 harness 兩版 ALL OK；部署後待 Hu 確認 |
| Inspector 疾病雙條寬度壓縮 | 🟡 | 未截圖驗證 |
| 選人卡英文 background slug | 🟡 | core locale 既有值，非 UI 引入 |
