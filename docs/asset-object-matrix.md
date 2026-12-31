# 物件、可搬移資源、圖像與音效素材對照矩陣（Asset & Object Matrix）

> 本文件依據目前程式庫（[lib.rs](file:///D:/AILab/nuwa/core/src/lib.rs)、[atlas_builder.gd](file:///D:/AILab/nuwa/client/atlas_builder.gd)、[main.gd](file:///D:/AILab/nuwa/client/main.gd)、[world_25d.gd](file:///D:/AILab/nuwa/client/world_25d.gd)、[crops.json](file:///D:/AILab/nuwa/mods/crops/crops.json) 與 `client/assets/`）建立。
>
> **音效政策**：`[DEFERRED / 最後製作]` — 所有 SFX / Ambient / BGM 目前皆為 0 個音訊檔，依規劃統一留到最後階段處理；本表已預先標記每個物件／動作對應的音效 cue ID 與分類，方便未來一次補齊接線。

---

## 0. 總覽摘要

| 類別 | 項目數 | 已有獨立 PNG（`client/assets/`） | 僅程式繪製（2D 向量 / 2.5D 幾何 / 程式貼圖） | 音效素材狀態 |
|---|---:|---:|---:|---|
| **人物角色（Pawns）** | 8 位（×16 狀態） | ✅ 8 / 8（128 PNG） | 0 | ⏳ `[DEFERRED / 最後製作]` |
| **動物（Animals）** | 6 種（×5 狀態） | ✅ 6 / 6（30 PNG） | 0 | ⏳ `[DEFERRED / 最後製作]` |
| **敵對生物（Hostiles）** | 2 種（`wolf` / `raider`） | ✅ 2 / 2（`wolf` 共用動物圖＋`hostile_raider.png`） | 0 | ⏳ `[DEFERRED / 最後製作]` |
| **樹木／灌木（自然物件）** | 6 樹種＋漿果叢 | ✅ 7 / 7（含 `tree_bamboo.png`） | 0 | ⏳ `[DEFERRED / 最後製作]` |
| **礦物節點（Resources）** | 7 種 | ✅ 7 / 7（含 `res_stone.png`） | 0 | ⏳ `[DEFERRED / 最後製作]` |
| **農作物（Crops）** | 3 種 | ✅ 3 / 3（`crop_*_2/3.png` 成熟與成長期＋0/1 階段程式發芽圖） | 0 | ⏳ `[DEFERRED / 最後製作]` |
| **人造建築／家具（`ObjKind`）** | 30 種＋電線（code 1–33，含衛生 28–30、防禦 31–33） | ✅ 21 / 31（20 座建築／家具＋商隊 `obj_caravan.png`） | 10（結構類例外 3：`wall`、`door`、`wire`；`wind_turbine` 3D 葉片；**PNG 缺口 6：衛生 `wash_basin`/`shower`/`toilet`、防禦 `sandbag`/`trap`/`turret` 程式繪製**） | ⏳ `[DEFERRED / 最後製作]` |
| **可搬移資源／地面物品（Items）** | 40 種實作物品鍵 | ✅ 40 / 40（新增 `item_sleeping_bag.png` 並更新去白版 `item_milk.png`） | 0（僅未知物品 fallback 色塊） | ⏳ `[DEFERRED / 最後製作]` |
| **UI / 環境音 / BGM** | — | — | —（僅有 `Ambient` / `BGM` / `UI` bus 音量滑桿） | ⏳ `[DEFERRED / 最後製作]` |

---

## 1. 地圖物件 Matrix（`ObjKind` 1–33 ＋ 電線）

| Code | 物件 ID / 名稱 | 類別 | 實作 | 對應產生的可搬移資源（採集 / 生產 / 拆除退料） | 圖像資源（Client） | 音效 `[DEFERRED / 最後製作]` |
|---:|---|---|:---:|---|---|---|
| 1 | `tree` 樹（oak/pine/birch/cedar/dead/bamboo） | 自然 | ✅ | 砍伐→ `wood`（單樹×3、大樹×6） | ✅ 6 種 PNG（含 `tree_bamboo.png`） | ⏳ `sfx.chop_hit`, `sfx.tree_fall` |
| 17 | `berry_bush` 漿果叢 | 自然 | ✅ | 採集→ `food`（×2，可再生） | ✅ `tree_berry.png` | ⏳ `sfx.gather_bush` |
| 2 | `wall` 牆（wood/stone/metal） | 結構 | ✅ | 拆除退料→ `wood` / `stone_block` / `steel` | ◐ 程式繪製（結構類例外，見 §0） | ⏳ `sfx.build_wall`, `sfx.demolish` |
| 8 | `door` 門 | 結構 | ✅ | 拆除退料→ `plank` | ◐ 程式繪製（含開門動畫，結構類例外） | ⏳ `sfx.door_open`, `sfx.door_close` |
| 3 | `bed` 床 | 家具 | ✅ | 拆除退料→ `plank`（可整件搬移 `move_object`） | ✅ `obj_bed.png` | ⏳ `sfx.build_wood`, `sfx.move_object` |
| 19 | `sleeping_bag` 睡袋 | 家具 | ✅ | 打包→ `sleeping_bag`（可整件搬移 `move_object` / `deploy`） | ✅ `obj_sleeping_bag.png`＋`item_sleeping_bag.png` | ⏳ `sfx.cloth_rustle` |
| 9 | `table` 桌子 | 家具 | ✅ | 拆除退料→ `plank`（可整件搬移 `move_object`） | ✅ `obj_table.png` | ⏳ `sfx.build_wood` |
| 10 | `chair` 椅子 | 家具 | ✅ | 拆除退料→ `plank`（可整件搬移 `move_object`） | ✅ `obj_chair.png` | ⏳ `sfx.build_wood` |
| 26 | `campfire` 營火 | 娛樂 | ✅ | 拆除退料→ `wood`（可整件搬移 `move_object`） | ✅ `obj_campfire.png` | ⏳ `amb.campfire_crackle`, `sfx.relax_fire` |
| 27 | `chess_table` 棋桌 | 娛樂 | ✅ | 拆除退料→ `plank`（可整件搬移 `move_object`） | ✅ `obj_chess_table.png` | ⏳ `sfx.chess_piece` |
| 4 | `workbench` 通用工作台 | 生產 | ✅ | 備援產出所有 `crafting_bench`/`stove` 配方物；拆除→ `plank` | ✅ `obj_workbench.png` | ⏳ `sfx.craft_work` |
| 16 | `crafting_bench` 加工台 | 生產 | ✅ | 產出：`plank`、`saw`、`pot`、`stone_block`、`medicine`、`advanced_medicine`、`standard_battery`、`cloth`、`clothing`、`leather_clothing`、`prosthetic_arm`、`prosthetic_leg`、`neural_implant`、`club`、`bow`、`arrow`；拆除→ `plank` | ✅ `obj_crafting_bench.png` | ⏳ `sfx.craft_saw`, `sfx.craft_done` |
| 15 | `stove` 爐灶 | 生產 | ✅ | 產出：`clean_water`、`preserved_food`、`steel`、`meal`、`cheese`；拆除→ `plank` | ✅ `obj_stove.png` | ⏳ `sfx.stove_cook`, `sfx.water_boil` |
| 14 | `research_bench` 研究台 | 生產 | ✅ | 產出：研究點數（無實體物）；拆除→ `plank` | ✅ `obj_research_bench.png` | ⏳ `sfx.research_tick`, `sfx.tech_unlock` |
| 13 | `water_tank` 水缸 | 生產 | ✅ | 儲存 `raw_water` / `clean_water`（拆除退還存水＋`plank`） | ✅ `obj_water_tank.png` | ⏳ `sfx.water_pour`, `sfx.tank_leak` |
| 18 | `well` 水井 | 生產 | ✅ | 取水→ `raw_water`（×4）；拆除→ `stone_block`×2＋`plank`×1 | ✅ `obj_well.png` | ⏳ `sfx.water_fetch` |
| 25 | `sprinkler` 灑水器 | 生產 | ✅ | 無產物（灌溉作物）；拆除退還半數 `parts` | ✅ `obj_sprinkler.png` | ⏳ `amb.sprinkler_spray` |
| 6 | `terminal` 終端機 | 電力 | ✅ | 無產物（通訊範圍）；拆除→ `parts`×1 | ✅ `obj_terminal.png` | ⏳ `sfx.terminal_beep` |
| 11 | `lamp` 燈 | 電力 | ✅ | 無產物（照明）；拆除→ `plank` | ✅ `obj_lamp.png` | ⏳ `sfx.switch_click` |
| 12 | `heater` 暖爐 | 電力 | ✅ | 無產物（取暖）；拆除→ `plank` | ✅ `obj_heater.png` | ⏳ `amb.heater_hum` |
| 20 | `solar_panel` 太陽能板 | 電力 | ✅ | 無產物（發電）；拆除退還半數 `parts`/`steel` | ✅ `obj_solar_panel.png` | ⏳ `sfx.power_charge` |
| 21 | `wind_turbine` 風力發電機 | 電力 | ✅ | 無產物（發電）；拆除退還半數 `parts`/`steel` | 🟡 保留 3D 旋轉葉片網格 | ⏳ `amb.turbine_whoosh` |
| 22 | `wood_generator` 燃木發電機 | 電力 | ✅ | 耗 `wood` 發電；拆除退還剩餘 `wood`＋半數 `parts`/`steel` | ✅ `obj_wood_generator.png` | ⏳ `amb.generator_run` |
| 23 | `battery` 電池 | 電力 | ✅ | 儲電（供機器人／義體人 `core:charge`）；拆除退還半數 `parts`/`steel` | ✅ `obj_battery.png` | ⏳ `sfx.power_charge`, `sfx.power_outage` |
| 24 | `relay` 中繼站 | 電力 | ✅ | 延伸電網／通訊；拆除退還半數 `parts`/`steel` | ✅ `obj_relay.png` | ⏳ `sfx.relay_ping` |
| — | `wire` 電線（wire 層） | 電力 | ✅ | 拆除退還 `scrap_metal` | ◐ 程式繪製線條（結構類例外） | ⏳ `sfx.wire_place` |
| 28 | `wash_basin` 洗手台 | 衛生 | ✅ | 洗漱耗淨水 1L（液體量）；無設施時自動藍圖 | ✅ `obj_wash_basin.png` 已生成（2027-01-01，web 已打包 obj-sprites.js；client/assets 待 Hu 手動上傳） | ⏳ Phase Z |
| 29 | `shower` 淋浴 | 衛生 | ✅ | 洗漱耗淨水 5L，優先序最高 | ✅ `obj_shower.png` 已生成（2027-01-01，web 已打包 obj-sprites.js；client/assets 待 Hu 手動上傳） | ⏳ Phase Z |
| 30 | `toilet` 廁所 | 衛生 | ✅ | 洗漱耗淨水 1L | ✅ `obj_toilet.png` 已生成（2027-01-01，web 已打包 obj-sprites.js；client/assets 待 Hu 手動上傳） | ⏳ Phase Z |
| 31 | `sandbag` 沙包 | 防禦 | ✅ | 掩體 cover 0.55（參數化）；成本 `stone`×2 | ✅ `obj_sandbag.png` 已生成（2027-01-01，web 已打包 obj-sprites.js；client/assets 待 Hu 手動上傳） | ⏳ Phase Z |
| 32 | `trap` 陷阱 | 防禦 | ✅ | 敵對觸發傷害、重置/一次性參數化；成本 `steel`×1+`plank`×1 | ✅ `obj_trap.png` 已生成（2027-01-01，web 已打包 obj-sprites.js；client/assets 待 Hu 手動上傳） | ⏳ Phase Z |
| 33 | `turret` 砲塔 | 電力/防禦 | ✅ | 供電+箭彈自動射擊；成本 `parts`×3+`steel`×3 | ✅ `obj_turret.png` 已生成（2027-01-01，web 已打包 obj-sprites.js；client/assets 待 Hu 手動上傳） | ⏳ Phase Z |

---

## 2. 礦物節點與農作物 Matrix

| 類型 | ID / 名稱 | 實作 | 對應產生的可搬移資源 | 圖像資源（Client） | 音效 `[DEFERRED / 最後製作]` |
|---|---|:---:|---|---|---|
| 礦物節點 | `stone` 石礦 | ✅ | 開採→ `stone`（×2＋技能加成） | ✅ `res_stone.png` | ⏳ `sfx.mine_stone` |
| 礦物節點 | `iron` 鐵礦 | ✅ | 開採→ `iron_ore`（×1＋加成） | ✅ `res_iron.png` | ⏳ `sfx.mine_metal` |
| 礦物節點 | `gold` 金礦 | ✅ | 開採→ `gold_ore`（×1＋加成） | ✅ `res_gold.png` | ⏳ `sfx.mine_metal` |
| 礦物節點 | `coal` 煤礦 | ✅ | 開採→ `coal`（×1＋加成） | ✅ `res_coal.png` | ⏳ `sfx.mine_stone` |
| 礦物節點 | `scrap` 廢金屬堆 | ✅ | 開採→ `scrap_metal`（×1＋加成） | ✅ `res_scrap.png` | ⏳ `sfx.salvage_metal` |
| 礦物節點 | `wreck` 機械殘骸 | ✅ | 開採→ `parts`（×1＋加成） | ✅ `res_wreck.png` | ⏳ `sfx.salvage_metal` |
| 礦物節點 | `parts` 零件堆 | ✅ | 開採→ `parts`（×1＋加成） | ✅ `res_parts.png` | ⏳ `sfx.salvage_metal` |
| 農作物 | `potato` 馬鈴薯 | ✅ | 收穫→ `potato`（×6） | ✅ `crop_potato_2/3.png`（0/1 階段程式發芽） | ⏳ `sfx.sow`, `sfx.harvest` |
| 農作物 | `rice` 稻米 | ✅ | 收穫→ `rice`（×8） | ✅ `crop_rice_2/3.png`（0/1 階段程式發芽） | ⏳ `sfx.sow`, `sfx.harvest` |
| 農作物 | `herb` 藥草 | ✅ | 收穫→ `herb`（×3） | ✅ `crop_herb_2/3.png`（0/1 階段程式發芽） | ⏳ `sfx.sow`, `sfx.harvest` |

---

## 3. 生物與角色 Matrix

| 類型 | ID / 名稱 | 實作 | 對應產生的可搬移資源 | 圖像資源（Client） | 音效 `[DEFERRED / 最後製作]` |
|---|---|:---:|---|---|---|
| 動物 | `chicken` 雞 | ✅ | 馴養定期產 `egg`；獵殺/屠宰→ `meat`×2 | ✅ `animal_chicken_*.png`（5 狀態） | ⏳ `sfx.animal_chicken` |
| 動物 | `rabbit` 兔 | ✅ | 馴養定期產 `wool`；獵殺/屠宰→ `meat`×2、`leather`×1（馴養另掉 `wool`×1） | ✅ `animal_rabbit_*.png`（5 狀態） | ⏳ `sfx.animal_rabbit` |
| 動物 | `goat` 山羊 | ✅ | 馴養定期產 `milk`；獵殺/屠宰→ `meat`×6、`leather`×2 | ✅ `animal_goat_*.png`（5 狀態） | ⏳ `sfx.animal_goat` |
| 動物 | `fox` 狐狸 | ✅ | 寵物陪伴；獵殺/屠宰→ `meat`×3、`leather`×2 | ✅ `animal_fox_*.png`（5 狀態） | ⏳ `sfx.animal_fox` |
| 動物 | `deer` 鹿 | ✅ | 獵殺/屠宰→ `meat`×8、`leather`×3 | ✅ `animal_deer_*.png`（5 狀態） | ⏳ `sfx.animal_deer` |
| 敵對 | `wolf` 狼 | ✅ | 擊殺掉落→ `meat`、`leather` | ✅ `animal_wolf_*.png`（5 狀態） | ⏳ `sfx.wolf_growl`, `sfx.wolf_bite` |
| 敵對 | `raider` 襲擊者 | ✅ | 擊殺掉落→ `club`、`standard_battery` | ✅ `hostile_raider.png` | ⏳ `sfx.raid_horn`, `sfx.melee_hit` |
| 角色 | `char0`–`char7`（8 位） | ✅ | 卸下裝備掉武器/箭矢；倒地/死亡掉搬運物 | ✅ `char0`–`char7` 全套 **16 狀態 PNG（128 張，2026-12-31 補 eat/attack/downed/sit＋統一仰躺 sleep、移除旋轉）**；web 版同 128 frames 拆 `web/assets-js/char-frames-0..3.js`（T-WEB-01，harness 斷言數量不變） | ⏳ `sfx.footstep`, `sfx.eat`, `sfx.drink`, `sfx.pawn_hit`, `sfx.pawn_downed`, `sfx.chat_blip` |

---

## 4. 可搬移資源（Movable Items）素材檢核（全 40 種實作物品鍵，含 `sleeping_bag`）

> 39 種物品已全數補齊 `128×128` 透明去背 PNG（`client/assets/item_<id>.png`），並已接線至 2D（[main.gd](file:///D:/AILab/nuwa/client/main.gd)）與 2.5D（[world_25d.gd](file:///D:/AILab/nuwa/client/world_25d.gd)）的**地面堆疊**與**小人搬運**顯示；音效統一標記為 `[DEFERRED / 最後製作]`。

| 群組 | 可搬移物品 ID（中文名） | 產生來源 | 圖像 PNG | 音效 `[DEFERRED / 最後製作]` |
|---|---|---|:---:|---|
| **基礎原物料 (9)** | `wood` 木材、`plank` 木板、`stone` 石材、`stone_block` 石磚、`iron_ore` 鐵礦石、`steel` 鋼材、`gold_ore` 金礦石、`coal` 煤礦、`scrap_metal` 廢金屬 | 砍樹、開採、加工台、爐灶 | ✅ 9/9 (`item_<id>.png`) | ⏳ `sfx.item_pick`, `sfx.item_drop` |
| **零件與工具 (5)** | `parts` 零件、`standard_battery` 標準電池、`saw` 鋸子、`pot` 鍋具、`wrench` 扳手 | 開局、開採殘骸、加工台、貿易、襲擊者掉落 | ✅ 5/5 (`item_<id>.png`) | ⏳ `sfx.item_pick_metal`, `sfx.power_charge` |
| **水資源 (2)** | `raw_water` 生水、`clean_water` 淨水 | 河岸／水井取水、爐灶淨水 | ✅ 2/2 (`item_<id>.png`) | ⏳ `sfx.water_fetch`, `sfx.drink` |
| **食物與農畜產 (9)** | `food` 漿果/食物、`preserved_food` 保存食物、`potato` 馬鈴薯、`rice` 稻米、`egg` 蛋、`milk` 牛奶、`meat` 肉、`meal` 熟食、`cheese` 起司 | 漿果叢、農耕、牧畜、打獵、爐灶烹飪 | ✅ 9/9 (`item_<id>.png`) | ⏳ `sfx.eat`, `sfx.item_pick` |
| **紡織與衣物 (5)** | `wool` 羊毛、`leather` 皮革、`cloth` 布料、`clothing` 衣物、`leather_clothing` 皮衣 | 牧畜、打獵、加工台裁縫 | ✅ 5/5 (`item_<id>.png`) | ⏳ `sfx.cloth_rustle`, `sfx.equip_cloth` |
| **醫療與義體 (6)** | `herb` 藥草、`medicine` 藥品、`advanced_medicine` 進階藥品、`prosthetic_arm` 義肢手、`prosthetic_leg` 義肢腿、`neural_implant` 神經植入體 | 農耕、加工台 | ✅ 6/6 (`item_<id>.png`) | ⏳ `sfx.medical_treat`, `sfx.implant_install` |
| **武器與彈藥 (3)** | `club` 棍棒、`bow` 弓、`arrow` 箭矢 | 加工台、襲擊者掉落、卸裝 | ✅ 3/3 (`item_<id>.png`) | ⏳ `sfx.equip_weapon`, `sfx.club_swing`, `sfx.bow_twang`, `sfx.arrow_hit` |

*(註：`i18n_data.gd` 另外預留了槍械／刀劍／`beer` 等未來武器與飲品譯名，目前 core 尚未實作產生來源，不計入 39 項。)*

---

## 5. 素材補齊階段排序

- **Phase A — 補齊世界物件 PNG 缺口（最小批消除程式假圖）**
  - `tree_bamboo.png`、`res_stone.png`、`hostile_raider.png`
  - 3 種農作物（`potato`、`rice`、`herb` 成長階段圖）
- **Phase B — 核心建築／家具與高頻地面物品**
  - 高能見度建築：`bed`、`sleeping_bag`、`campfire`、`chess_table`、`stove`、`crafting_bench`、`research_bench`、`well`、`water_tank`、`solar_panel`、`battery`
  - 高頻地面物品 Atlas（前 12 項）：`wood`、`plank`、`food`、`meat`、`meal`、`raw_water`、`clean_water`、`stone`、`parts`、`leather`、`club`、`bow`
- **Phase Z — `[DEFERRED / 最後製作]` 音效系統**
  - 實作 Godot `AudioStreamPlayer` / `AudioStreamPlayer2D` 池並接入既有 `Ambient` / `BGM` / `UI` bus
  - 補齊 UI 音效（`ui.click`、`ui.window_open`、`ui.blueprint_place`、`ui.alert`）
  - 補齊本表 §1–§4 已標記的動作 SFX 與環境音（`amb.day_birds`、`amb.night_crickets`、`amb.rain`、`amb.wind`、`amb.campfire_crackle`）
  - 補齊 BGM 曲目


---

## 6. 2026-12-31 素材狀態同步（T-DOC-02）

| 項目 | 狀態 | 證據／缺口 |
|---|:---:|---|
| 角色 16 幀 × 8 人 = 128 PNG | ✅ | `client/assets/char*_*.png` 實數 128；新增 eat/attack/downed/sit 各 8 張、sleep 統一仰躺頭北腳南無毯無 Zzz，Godot/web 移除 90° 旋轉；截圖 `nuwa-frames-new.jpg`、`nuwa-sleep-aligned.png`。已知瑕疵：`char0` attack 帶繃帶閉眼；sleep 為正面仰躺非真俯視 |
| web 128 frames 拆檔 | ✅ | `web/assets-js/` 7 檔（char-frames-0..3、animal-frames、frames-sprites、tiles-assets），HTML 2.69MB→266/275KB；harness 兩版 ALL OK、128 frames 斷言 |
| 防禦三件 PNG | 🟡 缺口 | `obj_sandbag.png`/`obj_trap.png`/`obj_turret.png` 未製，雙 client 程式繪製（T-CORE-07，test 140/140）；待生成＋Hu 手動上傳（connector 不能推 binary） |
| 衛生三設施 PNG | 🟡 缺口 | `obj_wash_basin.png`/`obj_shower.png`/`obj_toilet.png` 未製，程式繪製（T-SURV-01）；同上待生成＋手動上傳 |
| `client/assets/` 總量 | ✅ | 實數 496 檔（2026-12-31 本地核對） |
