# UI, Visual, Animation & Sync Specification: Honogurashi × Anno 1800 × RimWorld / rimworld-go
**目標硬體效能基準：Intel Panther Lake 355 等級內顯（4 Xe3 核心、共享記憶體頻寬，1080p 穩定 60 FPS）**  
**狀態同步基準：方案 D（Core 端 Dirty-Tracking + 靜態/動態分離 + 客戶端增量 Merge）**

---

## 1. 核心設計三角與架構原則 (Design Pillars & Architecture)
- **美術與氛圍層（《ほの暮しの庭》）**：和風鄉村、微暗暮色、溫馨日常、手繪和紙質感、柔和光影與環境粒子。
- **地圖與資源宏觀層（《Anno 1800》）**：多區域/聚落分區（Districts）、清晰的道路與物流網路、多階生產鏈（原料 → 加工 → 消費品）、階層化資源庫存與產銷平衡趨勢。
- **角色與模擬微觀層（《RimWorld》 / `rimworld-go`）**：具備自主 AI 的殖民者（Pawns）、心情與生理需求、部位傷病與免疫、工作優先級、房間/建築藍圖、61 種動物生態、突發事件警報與最高 500×500 地圖導航。
- **邏輯與表現分離**：後端/核心維持確定性的 Grid 模擬與指令排序（Hexagonal Architecture），前端僅負責視覺渲染、UI 互動與指令派發。Godot 客戶端與 Web Demo 共用同一套 Design Tokens、資訊架構與浮動視窗邏輯。

### 1.1 狀態同步規格：方案 D（Core 端 Dirty-Tracking + 靜態/動態分離）
為消除每 200 ms 全量物化世界 JSON 與事後 diff 的瓶頸（原佔 serve cycle 88%），實作端必須嚴格遵循以下 **方案 D** 規範：

1. **靜態 defs 分離與清除純浪費**：
   - `blueprint_defs`、`prefabs`、`recipes`、`crop_defs`、`work_groups` 等靜態定義僅於連線首包（或版本號變更時）傳送一次，**嚴禁每包重建重送**。
   - 刪除 legacy `tiles` 衍生陣列（客戶端已統一使用 `terrain`/`objects`/`zones` 三層）。
   - 清除 `json!` 內重複建構的 `animals`、`trade`、`factions` 欄位。
2. **Objects / Terrain Dirty Set（唯一 Mutator 入口）**：
   - 在 core 內將 `set_object` / `set_terrain` / `remove_object` / `mutate_object_state` 收斂為少數 mutator 方法，寫入時自動標記 dirty cell。
   - 每個同步週期僅輸出 dirty objects 與 terrain 變更格（預估 snapshot 建構由 `9.04 ms` 降至 `<1.5 ms`）。
3. **Pawns 靜態/高頻拆分**：
   - 拆分為每 200 ms 同步的 **`pawns_hot`**（`id, x, y, facing, action/job, needs, hp/status, moving_target`）與僅在變更時隨 `dirty_pawns` 送出的 **`pawns_cold`**（`skills, personality, traits, knowledge, social/relations, inventory`）。
   - 預估 diff 傳輸量由 `~44 KB` 降至 `<8 KB`。
4. **跳過 `serde_json::Value` 直接序列化**：
   - Dirty payload 體積小，序列化時直接寫入 JSON 字串（或 struct `Serialize`），跳過中介 `serde_json::Value` 樹配置。
5. **客戶端增量 Merge**：
   - Godot `_merge_snapshot_diff` 與 Web 版 `applySnapDiff` 改為維護持久 index `Dictionary / Map`，收到 upsert 僅覆寫該筆、收到 remove 僅刪除該鍵。
   - `_rebuild_lookup_maps` 僅在結構性變更時執行，消除每 200 ms 全表重建 index 造成的主執行緒 hitch。
6. **防漏標兜底與自動化校驗**：
   - 保留 `full snapshot` 路徑作為連線首包與週期性校驗（如 Debug 模式或每 30 秒全量比對，發現 mismatch 自動觸發 resync 並記錄 log）。
   - 必須具備自動化測試：**「隨機執行 N tick，將 dirty payload 依序 merge 後必須與 full snapshot 逐欄完全相等」**。

### 1.2 渲染管線與資源預算（針對 4 Xe3 內顯優化）
- **Web 端禁用純 CPU Canvas 2D 逐格繪製**：全面採用 **WebGL 2**（或基於 WebGL 的 2D 批次渲染器），減少記憶體頻寬拷貝。
- **高分屏 DPR 限制**：Web 端 `devicePixelRatio` 上限鎖定為 `1.25`（避免筆電 2.8K/3K 螢幕造成像素填充率過載）。
- **視口裁剪（Viewport Culling）**：嚴格只提交與繪製鏡頭可視範圍（含 1 圈緩衝）內的物件與粒子。

**嚴禁（Anti-Patterns）**：
- 禁止將地圖呈現為死板的純色棋盤格（Checkerboard）。
- 禁止使用引擎預設灰色直角 `Panel` 或死板固定佔滿邊緣的 Excel 式邊欄。
- 禁止在 Fragment Shader 中撰寫動態點光源迴圈（`for light in lights`），避免消耗內顯頻寬。

---

## 2. 地圖與空間架構 (World & Map Architecture)

### 2.1 去棋盤化與離屏 Chunk 快取（Zero Per-Frame Tile Overdraw）
- **地形渲染方式**：邏輯維持 Grid-based，視覺層採用 **離屏 Chunk 快取（16×16 或 32×32 tiles 為一組 RenderTarget / Offscreen Texture）** 搭配邊緣遮罩融合（草地、泥土、石板路、農田、水域），絕不出現生硬直線切邊。
- **局部髒更新**：平時每幀僅貼上鏡頭內的幾張 Chunk 大圖；唯有收到方案 D 的 `dirty cell` 變更時，才重畫對應的單一 Chunk。
- **表面雜訊（Noise Overlay）**：疊加一張預先平鋪的輕量級和紙纖維貼圖（透明度 5%–12%），消除數位色塊塑膠感。
- **Y-Sort 與陰影**：所有建築、樹木、角色（Pawns）與資源堆置於 `YSort` 層（Web 端依 Y 軸排序批次繪製），底部附帶共用貼圖的柔和橢圓接觸陰影（透明度 25%–40%）。

### 2.2 分區與道路連接 (Anno 1800 Style)
- **聚落機能分區（Zoning / Blueprints）**：支援「生活區（住宅/庭院）」、「生產區（農田/工坊）」、「倉儲與物流區（倉庫/驛站）」。
- **道路連接性（Road Connectivity）**：
  - 建築需靠近石板路或土路才能高效率運作；視覺上以**淡暖色虛線/範圍圈**顯示建築影響半徑（如倉庫取貨範圍、燈籠照明範圍、砲塔射程、裝飾美化範圍），而非死板紅綠方格。
  - 角色走在道路上移動速度提升，AI 尋路優先選擇道路。

### 2.3 低頻寬光影與日夜循環 (Honogurashi Style)
- **全局調色（`CanvasModulate` / Color Tint）**：實作平滑日夜色溫變化，不可維持死板純白光照：
  - 清晨（05:00–08:00）：淡冷藍紫 `#B8C8DC` 過渡至暖白
  - 白天（08:00–16:00）：微暖自然光 `#FFF6E8`
  - 黃昏（16:00–19:00）：暮色橘紅 `#E8A67A`（核心氛圍時段）
  - 夜晚（19:00–05:00）：微暗靛藍 `#3A4668`（保持可讀性，絕非全黑）
- **低解析度 Light Buffer 局部暖光**：
  - 建築窗戶、路邊燈籠、工坊爐火、砲塔警示燈與營火皆具徑向暖光（`#FFD08A`），夜晚自動增強。
  - **效能實作**：建立一張 **1/4 螢幕解析度的離屏 Light Buffer**，以加法混合（Additive Blend）貼上所有光源漸層貼圖後，再與主畫面相乘混合（Multiply），避免高解析度逐像素光源計算。
- **環境粒子與後處理**：限制畫面內同屏粒子總數（上限 150–250 顆，含飄浮微塵/花粉、螢火蟲、炊煙、雨/雪）；最上層使用單一輕量級暗角（Vignette，邊緣暗化 15%–20%），**禁止使用多 Pass 高斯模糊（Gaussian Blur）**。

---

## 3. 資源與生產鏈系統 (Resources & Economy)

### 3.1 資源分層
採用 **Anno 1800 的「階層化資源條」＋ RimWorld 的「實物搬運」** 混合架構：
- **基礎原料（Raw）**：木材、石材、黏土、水源、稻穀/野菜。
- **加工建材與物資（Processed）**：木板、瓦片/石磚、布料、工具、醫藥/草藥、炭薪。
- **生活消費品（Goods / Luxury）**：飯糰/料理、茶葉、清酒、燈油、和紙、季節裝飾品。

### 3.2 生產鏈與搬運（Logistics）
- 建築顯示簡單的 **輸入 → 輸出** 圖示與進度環（如：`稻穀 ×2 → 料理 ×1`），避免塞滿冗長文字。
- 工坊原料不足或成品滿載時，自動派發「搬運（Hauling）」任務，由角色或手推車沿道路於「生產建築 ↔ 倉庫」之間實際運送。
- 支援點擊倉庫查看各物資的 **產銷平衡趨勢（+2/m, -1/m）**。

---

## 4. 全域 UI 視覺主題 (`res://ui/honogurashi_theme.tres` / Web CSS Tokens)
所有前端介面共用同一套視覺規範：
- **色彩系統（Color Palette）**：
  - 和紙淺底：`#F3ECE1`（透明度 92%）
  - 暖炭深底（標題列/小地圖外框/重點卡）：`#2E2924`（非純黑 `#000000`）
  - 深木邊框：`#5A4A3A`（`border_width = 2px`）
  - 朱紅印章強調色（警告/危急/選取/按鈕 Hover）：`#C85A44`
  - 苔綠狀態色（良好/充足/健康/確認）：`#6B8E63`
  - 文字主色：`#3B322A`（淺底）/ `#F0E8DC`（深底）
- **容器與形狀**：
  - 禁止直角：所有視窗、按鈕、提示框（Tooltip）必須設定圓角 `corner_radius = 8px ~ 12px`。
  - 陰影：開啟柔和陰影 `shadow_size = 6px ~ 8px`、`shadow_offset = (0, 3)`、`shadow_color = Color(0.1, 0.08, 0.05, 0.25)`（Web 端避免對頻繁重繪的浮動元素使用過大 `box-shadow` 造成重排開銷）。
  - 內距（Content Margin）：至少保留 `12px ~ 16px` 留白，避免文字緊貼邊框。

---

## 5. HUD 佈局規格 (保持畫面中央 75% 以上開闊)
所有 HUD 元件皆採圓角和紙膠囊/卡片設計：

1. **左上：時間、天氣與環境膠囊 (Time & Atmosphere)**
   - 顯示季節圖示、日期、時辰（24h）、天氣（晴/秋雨/初雪/微風）與室外氣溫。
   - 倍速按鈕群：`||` (`Space` 暫停) / `1x` / `2x` / `3x`，以朱紅 `#C85A44` 高亮當前速度。
2. **正上方：分層關鍵資源條 (Anno 1800 Style)**
   - 僅顯示常駐關鍵資源（糧食、木材、石材、建材、醫藥、炭薪、殖民者人數與整體心情均值），附帶微小趨勢箭頭（`▲` / `▼`）。
   - 右側附「倉庫總覽」按鈕，點擊展開完整資源視窗。
3. **右上：警報捲軸與事件通知 (Alerts & Events)**
   - 可折疊的垂直捲軸/卡片清單，區分等級：
     - **朱紅（危急）**：襲擊（Raid）、失血過多（Bleeding）、疾病危急。
     - **暖黃（警示）**：原料不足、食物短缺、角色心情低落。
     - **苔綠（日常）**：藍圖完工、作物收成、馴服動物。
   - 點擊任一卡片，攝影機平滑移動（Lerp）至該事件座標。
4. **右下：小地圖 (Minimap)**
   - 圓角深木框包覆的縮圖（約 `160×160` ~ `200×200` px），對應最高 500×500 大地圖導航。
   - **效能實作**：靜態地形層僅在初始及 `dirty terrain` 變更時更新快取貼圖；每 200 ms 僅在頂層繪製殖民者（苔綠點）、敵對威脅（朱紅閃爍點）與當前攝影機視框；支援點擊/拖曳跳轉視角。
5. **正下方：建造工具列與主分頁列 (Architect & Main Tabs)**
   - **建造工具列（`Tab` 鍵呼出/切換）**：指令（開採/砍伐/搬運）、道路與分區（Anno 加成）、生活與農牧（住宅/農田/畜欄）、防禦（沙包/尖刺陷阱/砲塔）、倉儲與工坊。
   - **主分頁膠囊列**：`工作 (Work)` | `日程 (Schedule)` | `指派 (Assign)` | `動物 (Animals)` | `科技樹 (Research)` | `歷史與族群 (History / Colony)`。

---

## 6. 強制浮動視窗元件與核心管理面板

### 6.1 基礎浮動視窗規範 (`BaseFloatingWindow.tscn` / Web Component)
**所有詳情與管理面板皆須繼承此元件，並內建以下行為：**
1. **可拖曳（Draggable）**：滑鼠按住深炭木色標題列移動，自動限制不超出 Viewport 可視範圍（Clamp）。
2. **可縮放（Resizable）**：右下角或邊緣拖曳縮放大小，並設定合理的 `custom_minimum_size`（如 `260×180`）防止壓扁。
3. **層級與關閉（Focus & Close）**：點擊時自動移至最上層（`move_to_front()`），支援右上角關閉鈕與 `ESC` 鍵關閉當前焦點視窗。
4. **微動畫回饋（GPU 友善屬性）**：開啟/關閉僅操作 `scale`（`0.95 → 1.0`）與 `opacity / modulate.a`（`0 → 1`），時長 `0.12s–0.18s`，避免觸發版面重排（Layout Reflow）。

### 6.2 必備浮動視窗清單
1. **小人（殖民者）深度資訊視窗 (Pawn Inspector)**
   - 支援單選與框選（`Shift+Click` / `Drag Box`）後於左下角浮出，並整合 `R` 鍵徵召（Draft）狀態切換。
   - **心情與需求（Needs）**：左欄核心生理需求條（飲食/休息/娛樂/舒適/美觀，苔綠→朱紅漸變）；右欄心情修飾詞列表（Thought Log，含數值與剩餘時間）。
   - **健康與醫療（Health）**：整體健康/移動/意識/操作百分比、部位傷口與失血度、**疾病進度 vs 免疫進度賽跑條**、醫療政策下拉選單（無/草藥/精良醫藥）。
   - **裝備與背包（Gear）**：衣物、武器、負重與攜帶物。
   - **特性與背景（Bio / Social）**：特質標籤（Traits）、技能等級（0–20，含熱情火苗圖示）、好感度關係清單。
2. **科技樹視窗 (Research Tree)**
   - 橫向捲動（`ScrollContainer`）的手繪卷軸/和紙節點圖，時代由左至右分層：`草創期` → `農耕與木作` → `鍛冶與水利` → `機關與電氣`。
   - 節點狀態：`已完成`（苔綠框 + 朱紅「完」印章）、`研究中`（暖金發光框 + 底部進度條 `x / y`）、`可解鎖`（清晰和紙底）、`未解鎖`（半透明暗灰，Hover 顯示前置條件與解鎖項目）。
   - 節點間以深木色 `Line2D` / SVG 貝茲曲線連接，避免直角折線。
3. **工作優先級矩陣 (Work Priorities)**
   - 橫軸為工作類型（滅火、醫療、搬運、清潔、農耕、建造、研究、狩獵、鍛造），縱軸為殖民者（含頭像、名字、情緒小圓點）。
   - 支援 **數字模式（1–4，1 最高）** 與 **勾選模式** 切換，左右鍵快速增減。
4. **日程表 (Schedule)**
   - 24 小時色帶格子（工作：深木 / 睡眠：靛藍 / 娛樂：暖橘 / 自由：苔綠），支援滑鼠拖曳刷塗設定。
5. **動物與生態視窗 (Animals / Pen Panel)**
   - 對應 61 種動物（家畜、野生動物、掠食者、寵物、昆蟲），顯示名稱、物種、狀態（馴服/野生/圍欄內）與指令切換（馴服 / 狩獵 / 規避）。
6. **倉庫與產銷平衡視窗 (Warehouse & Production)**
   - 依 `基礎原料 / 加工建材 / 生活消費品` 分類，顯示庫存量與每分鐘產銷趨勢（Anno 風格）。
7. **建造藍圖詳情 (Blueprint / Building Card)**
   - 點擊建築或藍圖時顯示：`需要材料 → 已搬運進度`、輸入→輸出圖示、道路連接狀態與效率加成。
8. **聚落與族群需求總覽 (Colony & Factions)**
   - 以卡片呈現整體族群的 `溫飽率`、`庇護所品質`、`娛樂滿足`、`安全感`，並提示下一階段聚落升級條件；另含周邊派系/商隊好感度列表（敵對/中立/結盟）。

---

## 7. 選單與系統介面規格 (Menus & System UI)

### 7.1 啟動主選單 (Main Menu)
- **動態背景**：即時渲染微暗黃昏（`#E8A67A`）的示範庭院（含緩慢飄動的螢火蟲/微塵、搖曳草木與燈籠暖光），視角極緩慢平移。
- **佈局**：標題置中偏左或上方（充足留白，不遮擋主建築）；選單垂直排列，採無底框文字或半透明和紙膠囊（Hover 時左側浮現朱紅印章圓點 `#C85A44`）。
- **項目**：`繼續遊戲 (Continue)`、`新聚落 (New Colony)`、`讀取存檔 (Load Game)`、`設定 (Options)`、`離開 (Quit)`。

### 7.2 遊戲內暫停選單 (Pause / Escape Menu)
- 未有開啟的浮動視窗時按 `ESC` 呼出（若有視窗開啟，優先關閉最上層焦點視窗）。
- 背景施加暖炭黑半透明遮罩（`Color(0.18, 0.16, 0.14, 0.55)`，**禁用耗費頻寬的即時全螢幕高斯模糊**），中央浮出圓角和紙卡片。
- 項目：`返回遊戲 (Resume)`、`儲存 (Save)`、`讀取 (Load)`、`設定 (Options)`、`返回主選單 (Main Menu)`、`離開遊戲 (Quit)`。

### 7.3 設定選單 (Options Menu)
繼承 `BaseFloatingWindow` 或置中和紙雙欄卡片，包含以下分頁：
- `畫面 (Video)`：解析度 / 渲染倍率（0.75x / 1.0x / 1.25x）、視窗/全螢幕、VSync、畫質/粒子密度（低/中/高，預設中以適配內顯）、和紙紋理透明度滑桿。
- `音效 (Audio)`：主音量、環境音（雨/風/蟲鳴）、BGM、UI 音效滑桿。
- `操作 (Controls)`：鍵位綁定列表（WASD/方向鍵平移、滾輪縮放、Space 暫停、1/2/3 倍速、R 徵召、Tab 建築選單）。
- `遊戲性 (Gameplay)`：自動存檔頻率、鏡頭平移速度、邊緣捲動開關、語言切換（i18n）。
- 底部含 `套用 (Apply)`、`重設預設值 (Reset)`、`關閉 (Close)`，變更未套用時關閉須跳出確認框。

### 7.4 存檔 / 讀檔介面 (Save / Load Panel)
- **左列表 + 右預覽** 雙欄和紙視窗：左側顯示聚落名稱、日期/季節、人數、存檔時間；右側顯示 Viewport 截圖縮圖與 `讀取` / `覆蓋儲存` / `刪除` 按鈕。

### 7.5 通用選單互動規範
- 支援鍵盤 `ESC` 返回、`Enter` 確認、`Tab` 切換焦點。
- 場景切換使用 `0.3s–0.5s` 暖炭色淡入淡出（Fade Transition），嚴禁瞬間黑屏閃切。

---

## 8. 角色、動物與物件資源動畫規格 (Animation & Visual Feedback)

### 8.1 動畫實作與內顯效能原則
- **手繪呼吸感**：優先使用頂點/變換層級的 `scale`、`rotation`、`position`（批次渲染友善），實作呼吸縮放（Breathing）、移動彈跳（Bobbing）與輕微壓縮拉伸（Squash & Stretch）。
- **嚴格視口與畫面外裁剪**：畫面外實體透過 `VisibleOnScreenNotifier2D`（或 Web 端視口邊界判定）完全跳過動畫與排序計算，僅保留後端邏輯運算。

### 8.2 小人（殖民者 / Pawns）動畫狀態機
至少支援 `左 / 右` 翻轉或 `前 / 後 / 側` 朝向：
- **待機（Idle）**：低頻呼吸縮放（`scale.y: 1.0 ↔ 1.04`，週期 2.5s–3.5s），偶爾微幅轉頭。
- **行走 / 搬運（Walk / Haul）**：上下彈跳（Bobbing）+ 微傾（Rotation ±4°）；搬運時手持/背負對應資源圖示，負重影響移動節奏。
- **工作（Work）**：揮動工具 + 擊中點木屑/碎石/火花粒子（單次噴發 4–8 顆）；農耕/烹飪/研究採低幅度擺動，頭頂浮現極簡微透明進度環。
- **戰鬥與徵召（Drafted / Combat）**：腳底顯示柔和朱紅/暖金圓環；攻擊具前搖、閃光/揮擊弧線與後座力位移。
- **休息與傷病（Sleep / Downed）**：睡眠橫臥並飄出柔和 `Z` 粒子；重傷倒地姿態傾斜並帶緩慢閃爍的失血微粒。
- **情緒氣泡（Thought Bubbles）**：偶爾於頭頂淡入淡出小巧和風圖示（愛心/音符/水滴/怒氣/問號），0.5s 過渡。

### 8.3 動物（Animals）動畫
- **待機與移動**：呼吸 + 偶爾低頭啄食/嗅地；依體型區分節奏（大型沉穩、小型輕快彈跳、鳥類展翅/昆蟲振翅）。
- **互動狀態**：睡眠時捲曲/趴伏；受驚逃跑時快速彈跳並附帶塵煙粒子；掠食攻擊具短距離衝刺（Lunge）位移。

### 8.4 建築、作物與物件資源動畫
- **掉落物與資源堆**：剛開採/收成時執行一次 **拋物線彈跳（Pop & Bounce）** 落地；稀缺物資夜晚帶微弱柔和反光。
- **植物與農作物**：共用輕量級 `Vertex Shader` 實作 **風吹搖曳（Wind Sway）**（零 CPU 負擔）；作物區分 `種子 → 發芽 → 成長 → 成熟` 4 階段，成熟時泛暖金光澤；受擊砍伐時左右搖晃（Shake）+ 落葉粒子。
- **工坊與建築**：火爐/營火具火焰搖曳與上升炊煙；水車/風車旋轉；燈籠暖光（於 1/4 解析度 Light Buffer 內）具 `±5%–10%` 燭火閃爍（Flicker）。
- **建造藍圖**：未完工前呈半透明和紙線稿，材料送達時微亮，完工瞬間執行「落定微縮放 + 塵煙擴散」動畫。
- **水域與地形**：流動 UV 偏移或輕微波紋貼圖動畫，夜晚反射燈籠暖光。

---

## 9. 驗收清單 (Acceptance Criteria)
- [ ] **方案 D 同步達標**：已分離靜態 `defs`、刪除 legacy `tiles` 與重複建構欄位、實作 `objects`/`terrain` dirty set、`pawns_hot`/`pawns_cold` 拆分、直接序列化 JSON 字串及客戶端增量 merge；`serve cycle` 壓至 **~3 ms**、diff 壓至 **<8 KB**。
- [ ] **防漏標校驗通過**：已具備「隨機跑 N tick，`dirty-merge == full`」自動化測試，並保留首包 full 與週期性 resync 兜底。
- [ ] **效能目標達標**：在 Intel Panther Lake 355 等級內顯（4 Xe3 核心）上，1080p（DPR ≤ 1.25）100×100 規模聚落穩定維持 **60 FPS**，且每 200 ms 同步無週期性掉幀。
- [ ] **離屏快取與低頻寬光影**：地形採離屏 Chunk 快取（僅 dirty cell 重繪），局部暖光採 1/4 解析度 Light Buffer 混合，無全螢幕高斯模糊或 Shader 點光源迴圈。
- [ ] **統一視覺主題**：全專案套用和紙木框主題（圓角、陰影、和紙配色、內距），無預設灰色直角 `Panel` 與純色棋盤格。
- [ ] **HUD 與浮動視窗**：實作五大 HUD 區塊與 `BaseFloatingWindow`（拖曳、縮放、置頂、Clamp、`ESC` 關閉），並具備完整主選單、暫停選單、設定四分頁與存讀檔介面。
- [ ] **核心模擬面板與動態**：包含小人詳情（需求/傷病免疫/技能/徵召）、橫向卷軸科技樹、工作矩陣、日程表、動物與倉庫產銷面板，且角色/動物/作物具備指定動態回饋。

---

## 附錄 A：架構對照與效能評估（Nuwa 現行 vs RimWorld）

### A.1 現行瓶頸摘要（release build、seed 42、暖機 3600 tick）
- **Core step（1 tick 模擬）**：`1.78 ms`（僅佔 serve cycle **12%**，不到 200 ms 槽位 1%）。
- **`snapshot()` 建構 Value 樹**：`9.04 ms`（佔 serve cycle **58%**）。
- **diff 計算 + 序列化（44 KB）**：`~4.6 ms`（佔 serve cycle **30%**）。
- **Full snapshot 大小**：`328,264 B`（`objects` 佔 61%、`tiles`+`terrain` 佔 12%、`pawns` 佔 10%、靜態 defs 約 14 KB 每包重建）。
- **核心結論**：卡頓根源不是模擬，而是「每 200 ms 把整個世界重新物化成 JSON Value 樹再事後 diff」——建構與 diff 合計佔 serve cycle **88%**。

### A.2 RimWorld（Unity）vs Nuwa（現行）差異對照

| 面向 | RimWorld（Unity） | Nuwa（現行） |
|---|---|---|
| Process 模型 | 單 process，模擬 + render 同記憶體 | core 獨立（serve/web host）或 WASM；客戶端另一 process/頁面 |
| 狀態傳遞 | 無。render 直接讀模擬物件 | 每 200 ms 全量 snapshot 建構 → diff → JSON 序列化 → 傳輸 → 解析 → merge |
| 每更新週期成本 | tick 模擬 + 視口繪製 | tick 模擬（12%）+ 物化/diff（88%）+ 客戶端 parse/merge 主執行緒尖峰 |
| 更新節奏 | tick 與 frame 解耦，位置每幀連續 | 200 ms 一包，客戶端插值補間 |
| 靜態資料 | Defs 載入一次，常駐記憶體 | `blueprint_defs`/`prefabs`/`recipes` 等每包重建重送（約 14 KB） |
| UI 資料 | 直接讀物件欄位 | 讀 snapshot 副本，靠 diff 保持新鮮 |
| 繪製範圍 | camera 視口裁剪 + 地形快取 | 已做視口裁剪與地形 chunk 快取 |
| 確定性 / replay | 非設計目標 | 設計目標：command log + hash，core 無網路 I/O |
| 多客戶端 | 無（單一 Unity client） | Godot / web / Pages 共用 core——分離架構換來的 |
| Mod 方式 | Harmony patch 改程式 | WASM 沙盒 + Defs/Patch + Action Registry 自動暴露給 AI |

### A.3 根本解選項 A–D 比較

| 選項 | 消除什麼 | 不消除什麼 | 工時（估） | 風險 |
|---|---|---|---|---|
| **A. Godot GDExtension**（core 編成 DLL，Godot 直接呼叫） | TCP、JSON 序列化/解析 | 若仍回傳等價 Dictionary，轉換成本與現在同級；須改成直讀 core 狀態才有根本收益 | 3–6 天 | **高**：godot-rust 版本綁定、Windows DLL 建置與打包、web 版完全不受惠 |
| **B. WASM 直讀**（typed arrays over linear memory） | Web 的 JSON 建構/解析；地形/物件/角色零拷貝 | Godot 不受惠；UI 面板資料仍需小 JSON | 1–2 天（僅 web） | 中：binary layout 版本管理、memory grow 後 view 失效 |
| **C. 二進位協議**（varint/field-id diff） | 傳輸量（44 KB → 估 5–8 KB）；web 解碼快 | **Core 仍要建構全量再 diff**（88% 成本不動）；GDScript 逐 byte 解碼可能更慢 | 2–4 天 | 中高：雙端 codec、schema 演進、Godot 解碼效能未證 |
| **D. Core 端 dirty-tracking + 靜態/動態分離**（**本規格採用**） | snapshot 全量建構、Value 樹 diff、靜態 defs 重送、客戶端全表 merge | 仍是 JSON over TCP/HTTP/WASM（但體積降一個數量級） | 1.5–2 天 | 低中：須稽核 mutation 點確保 dirty 不漏（以全量校驗測試兜底） |