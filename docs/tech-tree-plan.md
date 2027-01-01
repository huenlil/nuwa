# Nuwa 科技樹規劃（5 階）

> 狀態：**規劃文件，未實作**（Hu 2027-01-01「科技樹先規劃吧」）。
> 依據：spec ADR-15（5 階：1 生存／2 基礎設施／3 舊世界復原／4 自動化與強化／5 新文明，
> 自由分支不分時代門檻、拾荒碎片→逆向工程）、[rw-first-month-comparison.md](rw-first-month-comparison.md) §12、
> 現行 `mods/tech/tech.json`（8 科技，成本 50–350）。
> RW 數值為 RimWorld Wiki 1.6 量級對照；Nuwa 成本沿用現行點數制（見 §2 換算）。

---

## 1. 設計原則

1. **回收舊世界知識，不是從石器爬樹**（ADR-15）：科技碎片（拾荒/貿易/AI 記憶）＋研究站逆向工程。
   碎片領域匹配影響效率；碎片是實體物品，可交易、可遺失。
2. **自由分支、無時代門檻**：前置只表達知識依賴，不鎖階級。想先衝通訊可以，代價是碎片與研究人力。
3. **每科技必須解鎖看得見的東西**：設施、配方、能力三選一以上；純數值加成只作副解鎖，不單獨成科技。
4. **第一月摸不到頂**：現況 8 科技第一月摸頂（對照文件缺口 #5）。規劃後全樹 42 科技，
   第一月（專職研究員約 1 人）合理進度約 8–12 科技、到第 2 階中段、第 3 階入口。
5. **未解鎖不顯示**（Hu UI 原則）：建築/配方未解鎖隱藏；研究樹本身顯示未解鎖節點（研究進程）。
6. **參數 data-driven**：成本/前置/解鎖全進 `mods/tech/tech.json` Def，mod 可加分支；循環前置載入期報錯。
7. **AI 邊界**：L3 可提議研究優先序，不得宣稱解鎖；角色不知道的科技不進 Observation。

## 2. 成本量級與 RW 對照

| 項目 | RW | Nuwa 現況 | Nuwa 規劃 |
|---|---|---|---|
| 全樹規模 | 100+ 科技 | 8 | **42**（Alpha 前 2 階 18，Beta 補 3–4 階，1.0 補 5 階） |
| 單科技成本 | 300（被動冷卻）– 6,000+（高階），微電子 3,000 | 50–350 | 第1階 40–80／第2階 100–250／第3階 300–600／第4階 700–1,200／第5階 1,500–2,500 |
| 研究速度 | 智力 8 約 20.6 點/遊戲小時（hi-tech 台），簡易台 ×0.75 | bench＋技能，量級未校準 | 目標：研究技能 8、簡易研究台約 **6 點/遊戲小時**（見下） |
| 科技等級懲罰 | 部落研工業 ×2 成本 | 5 階概念、實際 3 階 | 不做等級懲罰；改碎片領域匹配（匹配 ×1.5 速度、無碎片 ×0.5） |
| 研究站分級 | 簡易台→hi-tech 台（微電子解鎖） | research_bench 一種 | 簡易研究台（1–2 階）→實驗室台（3 階起，微電子等值）→舊世界終端（5 階加速） |

**節奏換算**：Nuwa 1 天 = 3,600 tick。研究員工作時段約 10 遊戲小時/日、6 點/小時 ≈ 60 點/日（專職）。
第 1 階科技（40–80）約 1 天一項；第 2 階（100–250）2–4 天一項；第一月專職研究總產出約 1,200–1,500 點，
恰好走完第 1 階大半＋第 2 階核心支線（電力→電池/太陽能→冷藏），與 RW 第一月
「冷凍庫→電池/太陽能→微電子入口」節奏對齊。兼職研究（半天）約半速，第一月到第 2 階入口。

> 校準待辦（實作時）：現行 research 產點速度需量測後對齊 6 點/小時目標，寫入 params，不寫死。

## 3. 科技樹全表

標記：★ = 現行已實作（8 項）；其餘為規劃新增。解鎖欄：設施／配方／能力。
「碎片」欄為建議碎片領域標籤（power/food/medical/comms/defense/industry/bio）。

### 第 1 階 — 生存（8 項，成本 40–80）

| ID | 名稱 | 成本 | 前置 | 解鎖 | 碎片 |
|---|---|---|---|---|---|
| `basic_agriculture` ★ | 基礎農業 | 50 | — | 草藥/稻米作物 | food |
| `food_preservation` | 食物保存 | 60 | basic_agriculture | 保存食物配方（燻製/醃製，腐敗 70 天量級）、晾曬架 | food |
| `passive_cooling` | 被動冷卻 | 50 | — | 被動冷卻器（50 木、10 木/日、最低 17°C，不能保食物） | power |
| `basic_electricity` ★ | 基礎電力 | 50 | — | 風力發電機、燃木發電機、電線 | power |
| `basic_medicine` ★ | 基礎醫療 | 60 | — | 工業藥品配方 | medical |
| `comms_terminal` ★ | 通訊終端 | 60 | — | 終端（遠端訂單、知識查詢半徑） | comms |
| `stoneworking` | 石工 | 40 | — | 石切台、石磚、石牆強化 | industry |
| `complex_clothing` | 複雜衣物 | 60 | — | 大衣/保暖衣物配方（衣物保暖分級） | industry |

> 開局定位：對照 RW Crashlanded 起始已研究（電力/空調/營養糊/石切/複雜衣物/被動冷卻），
> Nuwa 刻意全部未研究（零起始壓力前置，Hu 定案）。第 1 階就是「把 RW 起始包逐項賺回來」，
> 每項約 1 天，第一週有明確目標序列。

### 第 2 階 — 基礎設施（10 項，成本 100–250）

| ID | 名稱 | 成本 | 前置 | 解鎖 | 碎片 |
|---|---|---|---|---|---|
| `batteries` ★ | 電池 | 100 | basic_electricity | 電池 | power |
| `solar_power` ★ | 太陽能 | 120 | basic_electricity | 太陽能板 | power |
| `air_conditioning` | 空調 | 150 | basic_electricity | **冷氣機**（200W 量級→Nuwa 用電、熱側排熱、目標可設 <0°C）、通風口 | power |
| `electric_heating` | 電暖 | 100 | basic_electricity | 電暖氣升級（目標溫度可設）、自動門 | power |
| `relay_network` ★ | 中繼網路 | 200 | comms_terminal, basic_electricity | 中繼站 | comms |
| `hydroponics` | 水耕 | 200 | basic_agriculture, basic_electricity | 水耕盆（肥力 280% 量級、斷電腐爛） | food |
| `nutrient_processing` | 營養加工 | 150 | food_preservation | 營養糊機（效率高、心情低）、精緻餐配方 | food |
| `defense_systems` | 防禦系統 | 180 | basic_electricity | 砲塔（現直接可建→改科技門檻）、陷阱強化 | defense |
| `machining` | 機械加工 | 250 | stoneworking, basic_electricity | 機械台、零件製作、槍械零件 | industry |
| `animal_husbandry` | 畜牧 | 120 | basic_agriculture | 動物訓練（服從/救援）、繁殖管理 | bio |

> 第一月主線：`basic_electricity → batteries/solar → air_conditioning`（冷凍庫）為最短生存鏈，
> 合計 50+100+120+150 = 420 點 ≈ 專職研究 7 天，與 RW「第一週冷凍庫」對齊。
> 前提：食物腐敗系統先落地（對照缺口 #1），否則 air_conditioning 無存在意義。

### 第 3 階 — 舊世界復原（10 項，成本 300–600）

| ID | 名稱 | 成本 | 前置 | 解鎖 | 碎片 |
|---|---|---|---|---|---|
| `microelectronics` | 微電子 | 500 | machining | 實驗室研究台（研究加速）、感測器、電源開關/優先序 | industry |
| `advanced_medicine` ★ | 進階醫療 | 350 | basic_medicine | 進階藥品配方 | medical |
| `prosthetics` | 義肢工程 | 400 | advanced_medicine, machining | 義肢製作（現安裝有、製作缺）、手術台 | medical |
| `firearms` | 槍械 | 450 | machining | 步槍/手槍製作、彈藥配方 | defense |
| `armor_smithing` | 護甲鍛造 | 400 | machining | 金屬護甲/頭盔 | defense |
| `geothermal` | 地熱 | 600 | microelectronics | 地熱發電機（間歇泉） | power |
| `long_range_comms` | 長程通訊 | 400 | relay_network, microelectronics | 派系外交深化、遠征通訊、軌道信標等值 | comms |
| `crop_genetics` | 作物改良 | 350 | hydroponics | 高產作物、抗病品種 | bio |
| `refrigeration_plus` | 深冷保存 | 300 | air_conditioning | 冷凍櫃（單格冷藏、免整房）、藥品冷藏 | food |
| `vehicle_salvage` | 載具回收 | 500 | machining | 遠征載具（速度/載重）、商隊護衛 | industry |

### 第 4 階 — 自動化與強化（8 項，成本 700–1,200）

| ID | 名稱 | 成本 | 前置 | 解鎖 | 碎片 |
|---|---|---|---|---|---|
| `robotics` | 機器人學 | 900 | microelectronics | 工作機器人（電力/維護、技能上限 12，ADR 既定） | industry |
| `ai_assist` | AI 輔助 | 1,000 | long_range_comms | 終端 AI 方向頻率/品質提升、自動派工優化 | comms |
| `advanced_prosthetics` | 進階義肢 | 900 | prosthetics, microelectronics | 仿生肢體（超越原生） | medical |
| `power_armor` | 動力裝甲 | 1,100 | armor_smithing, microelectronics | 動力裝甲（保暖/防護/負重） | defense |
| `automated_defense` | 自動防禦 | 800 | defense_systems, microelectronics | 迫擊砲、自動砲塔陣列、地雷 | defense |
| `fusion_cells` | 融合電池 | 1,200 | geothermal, microelectronics | 高密度電池（貿易等值升級）、長效儲能 | power |
| `synthetic_food` | 合成食物 | 800 | nutrient_processing, crop_genetics | 合成肉/培養食物（免畜牧） | food |
| `gene_therapy` | 基因療法 | 1,000 | advanced_medicine, crop_genetics | 遺傳特質調整、抗病強化 | bio |

### 第 5 階 — 新文明（6 項，成本 1,500–2,500）

| ID | 名稱 | 成本 | 前置 | 解鎖 | 碎片 |
|---|---|---|---|---|---|
| `uploaded_consciousness` | 上傳意識 | 2,000 | ai_assist, advanced_prosthetics | 備份復活設施（ADR-13 連動）、AI 角色知識保存 | comms |
| `nanofabrication` | 奈米製造 | 2,200 | robotics, fusion_cells | 奈米製造機（任意材料轉換、高耗電） | industry |
| `terraforming` | 地形改造 | 1,800 | synthetic_food, geothermal | 土壤改良全圖、氣候調節塔 | bio |
| `orbital_link` | 軌道連結 | 2,500 | long_range_comms, fusion_cells | 軌道貿易/空投、衛星偵察（地圖揭示） | comms |
| `immortality_protocol` | 長生協議 | 2,500 | gene_therapy, uploaded_consciousness | 老化停止、疾病根除 | medical |
| `new_civilization` | 新文明 | 2,500 | 任三項第 5 階 | 終局里程碑（01A）、新聚落開局加成 | — |

## 4. 第一月節奏（專職研究員 1 人，約 60 點/日）

| 時段 | 合理進度 | 玩家體驗 |
|---|---|---|
| 第 1 週 | basic_electricity → batteries → air_conditioning（420 點）或農業/保存支線 | 冷凍庫或食物保存先行，二選一壓力 |
| 第 2 週 | solar_power、passive_cooling/complex_clothing 補齊 | 電力穩定、溫度舒適 |
| 第 3 週 | machining 或 relay_network 支線 | 零件自製或通訊擴張 |
| 第 4 週 | defense_systems / nutrient_processing，摸到第 3 階入口（microelectronics 500 點需約 8 天） | 第一月末有下一個大目標 |

對照 RW：第一月常見終點微電子（3,000 點）入口。Nuwa 同步：第一月末摸到 microelectronics，
第二月進第 3 階。兼職研究則整體延後約一倍，仍在第 2 階內，不會無事可研。

## 5. 與現行系統的接點（實作時）

- **現行 8 科技全保留**（★），id 不變，存檔相容；新增 34 項進 `tech.json`。
- **砲塔改科技門檻**（defense_systems）：現直接可建，改版需舊存檔已建砲塔不回收、僅新藍圖受限。
- **冷氣機/被動冷卻/通風口**依賴食物腐敗＋逐房溫度（對照缺口 #1），科技只是解鎖門檻。
- **碎片系統**（ADR-15）未實作：Alpha 可先無碎片純點數，碎片作速度修正後補，不擋科技樹落地。
- **研究站分級**：microelectronics 解鎖實驗室台；第 3 階以上科技需實驗室台（軟門檻，非時代鎖）。
- **i18n**：每科技 `tech.<id>` / `tech.<id>.desc` 雙語 key，42 項 ×2。
- **UI**：研究樹橫向卷軸依 5 階分層（Godot_spec 既定），未解鎖節點顯示、未解鎖建築隱藏。

## 6. 實作分期建議

| 期 | 內容 | 前置條件 |
|---|---|---|
| A | 第 1–2 階新增 10 項（food_preservation/passive_cooling/stoneworking/complex_clothing/air_conditioning/electric_heating/hydroponics/nutrient_processing/defense_systems/machining/animal_husbandry 中取已可解鎖者）＋研究速度校準 | 食物腐敗落地後 air_conditioning 才有意義；其餘可先行 |
| B | 第 3 階 10 項＋實驗室台 | machining 產線（零件製作） |
| C | 第 4 階 8 項 | 機器人/義肢系統深化 |
| D | 第 5 階 6 項＋碎片系統 | Beta/1.0，mod 填充空間保留 |

## 7. 待 Hu 拍板

1. 全樹 42 項規模是否合適（RW 100+，Nuwa Alpha 前 2 階 18 項）。
2. 砲塔改科技門檻（defense_systems，180 點）是否接受——第一月防禦延後約 3 天研究。
3. 碎片系統時機：Alpha 純點數先行，或等碎片一起上。
4. 研究速度目標 6 點/小時（專職 60 點/日）是否合適。
