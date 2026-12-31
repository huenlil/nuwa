# 殖民者需求、物種差異與優先順序矩陣（Colonist Needs & Priority Matrix）

> 本文件依據 **RimWorld** 的 ThinkTree 優先級、Hostility Response、Recreation 與種族需求原則校準，作為 Nuwa 核心（[lib.rs](file:///D:/AILab/nuwa/core/src/lib.rs)）與 AI 決策層（L2/L3）的單一檢驗標準。後續每次修改需求、物種、AI 提示詞或戰鬥反應時，應同步更新並以對應單元測試驗證。

---

## 1. RimWorld 設計對照與校準原則

| 系統 | RimWorld 原則 | Nuwa 校準做法 |
|---|---|---|
| **ThinkTree 優先級** | 倒地／精神崩潰／徵召 ＞ 威脅反應（反擊或逃跑）＞ 緊急生存（飢餓／缺水／極度疲勞）＞ 醫務臥床 ＞ 玩家／方向指派 ＞ 社交／衛生／娛樂 ＞ 工作 | 實作為 **P0–P7 嚴格階梯**（見 §3），人類遵守 `飢餓 > 飲水 > 睡眠 > 其它任務`。 |
| **Hostility Response** | 非徵召小人遇敵依設定／特質決定 **Attack / Flee / Ignore**；非暴力者（Incapable of Violence）必逃跑；重傷傾向撤退；除非崩潰或被控否則絕不呆站原地。 | 依性格（`bravery`/`caution`）、特質（`pacifist`/`bloodlust`/`nervous`）、武器與彈藥、戰鬥技能、傷勢嚴重度計算分數決定 `fight` 或 `flee`；僅精神崩潰（`mood < 10.0`）才會僵直（`freeze`）。 |
| **Recreation 多樣性與衰減** | 娛樂有多種來源（棋桌／營火／對話／美食／寵物），睡覺與娛樂期間不扣值，避免小人一直喊無聊。 | 降低衰減（`0.045 → 0.015`）、閾值 `22`、基礎回復 `50`；睡覺／放鬆暫停衰減；新增 **營火（`campfire`）** 與 **棋桌（`chess_table`）**，共用不互搶；聊天／好餐／寵物同步回復娛樂。 |
| **食物等級（Phase 2 預留）** | 生食（Raw）/ 簡易餐（Simple）/ 精緻餐（Fine）/ 奢華餐（Lavish）提供不同心情加成；義體人吃電池僅應急且心情差。 | 目前先固定：**義體人（`Uploaded`）優先吃食物，充電（`core:charge`）扣 `-10` 心情（1800 ticks），吃回真食物立刻清除**；食物等級偏好表預計於 Phase 2 導入（見 §6）。 |
| **知識邊界（L3 Observation）** | AI 只能依據小人親自觀察到的資訊決策，不得偷看全域庫存。 | `observation()` 嚴格只讀 `p.known_stock`，並補充 `needs_scale`、`mood_breakdown`、`known_edible_stock`、`urgent_status` 與物種規則。 |

---

## 2. 物種 × 需求矩陣（Species × Needs Matrix）

| 維度 | 人類 `Human` | 義體人 `Uploaded`（如：賽博少校） | 機器人／仿生人 `Robot` / `Android`（如：阿媧、碧雅） |
|---|---|---|---|
| **能量欄位（`pawn.hunger`）** | 飽食度（0=餓死，100=吃飽） | 飽食度（0=餓死，100=吃飽） | **電量**（0=沒電停機，100=滿電） |
| **能量衰減** | `hunger_decay` (`0.045`/tick) | `hunger_decay` (`0.045`/tick) | `hunger_decay * 0.7`（`core:charge` 期間不扣） |
| **主要能量來源** | 食物（`core:eat`） | **偏好食物**（`core:eat`） | **僅限電力**（`core:charge`） |
| **可使用 `core:charge`？** | 否（手動呼叫回傳 `Err`） | **是**（手動／缺糧備援） | **是**（主要生存方式） |
| **充電對心情影響** | N/A | **`-10.0`（`mood.cyborg_charged`，1800 ticks）；吃真食物清除** | 無懲罰（且回復 `sleep +40`、`safety +25`） |
| **飲水需求（`needs_drink`）** | 需要（`safety < 35.0` 優於睡眠） | 需要（`safety < 35.0` 優於睡眠） | **不需要**（`false`） |
| **睡眠需求（`sleep`）** | 需要（依作息表與夜間閾值） | 需要（依作息表與夜間閾值） | **不需要**（`sleep_threshold_for = 0.0` 且不衰減） |
| **能量歸零後果** | 死亡（`pawn_starved`） | 死亡（`pawn_starved`） | **不死亡**，維持 `alive = true` 低電量停機狀態 |
| **心情環境豁免** | 無 | 無（但有充電負面想法） | 免疫 `no_dedicated_bed`、`water_shortage`/`low`、`food_shortage`/`low`、`resource_crisis`；改受 `power_outage`（`-10`）與 `low_power`（`-12`）影響 |
| **Client UI 標籤** | 「飢餓」＋隱藏充電鍵 | 「飢餓」＋顯示充電鍵 | **「電量」**＋顯示充電鍵（隱藏對人類無關的食物/水警示） |
| **L3 `observation` 語意** | 明確標記 `hunger = 飽食度` | 標記偏好食物、充電會扣心情 | 標記 `hunger = 電量`，只警示低電量與停電 |

> **備註**：`Species::Robot` 透過 `#[serde(alias = "Android")]` 相容 `"Robot"` 與 `"Android"`；既有測試 `assign_bed_policies_allowed_area` 會對 `pawns[2]` 顯式呼叫 `submit_intent("core:eat")`，因此 `submit_intent` 保留手動呼叫容許度，但自主 L2／L3 決策嚴格讓 `Robot` 只走電力。

---

## 3. 行為優先順序總表（Priority Ladder Matrix P0–P7）

| 順位 | 狀態／觸發條件 | 人類 `Human` | 義體人 `Uploaded` | 機器人／仿生人 `Robot`/`Android` | 中斷進行中任務？ |
|---|---|---|---|---|---|
| **P0** | 倒地（`pawn_downed`） | 無法行動，等待救援 | 無法行動，等待救援 | 無法行動，等待救援 | 是（自動釋放工作） |
| **P0** | 徵召（`drafted`） | 僅聽玩家指令／自動射擊 | 僅聽玩家指令／自動射擊 | 僅聽玩家指令／自動射擊 | 是 |
| **P0** | 精神崩潰（`mood < 10.0`） | 遇襲僵直（`freeze`），其餘停擺 | 遇襲僵直（`freeze`），其餘停擺 | 遇襲僵直（`freeze`），其餘停擺 | 是 |
| **P1** | 遇敵威脅（未徵召，距離 ≤ 6 或被鎖定 ≤ 8） | 依 §4 決策 `fight` / `flee` | 依 §4 決策 `fight` / `flee` | 依 §4 決策 `fight` / `flee` | **是**（絕不呆站原地） |
| **P2** | **飢餓／低電量**（`hunger < 35`） | 有糧→`core:eat`；無糧→`harvest`/`gather`/`hunt`（`hunger < 20` 可穿透停用群組） | 有糧→`core:eat`；無糧且有電→`core:charge`；無糧無電→覓食 | 有電→`core:charge`（不吃食物、不覓食） | **`hunger < 20` 強制中斷非生存工作** |
| **P3** | **飲水**（`safety < 35`） | 有淨水→`drink_water`；有原水≥2→`purify_water`；缺原水→`fetch_water`（可穿透停用群組） | 同人類 | 略過 | **`safety < 20` 且有淨水強制中斷** |
| **P4** | **睡眠／臥床醫療** | `sleep < sleep_threshold` 或 `needs_bed_rest` → `core:sleep` | 同人類 | 僅 `needs_bed_rest`（重傷） | 否（排在飢餓／飲水之後） |
| **P5** | L3 方向／組長分工 | 依 `direction_drives` 執行方向鏈 | 同人類 | 同人類（但缺電會被覆蓋） | 否 |
| **P6** | 社交／清潔／娛樂／溫和補水 | `belonging < floor`→聊天；`hygiene < 30`→洗漱；`entertainment < floor`→放鬆；`mood < 35 && safety < 90`→補水 | 同人類 | 略過溫和補水，其餘照常 | 否 |
| **P7** | 一般工作／休閒輪替／晚間預補 | 依工作優先度分配，或研究／社交／放鬆；`hunger < 60` 預先吃 | 同人類 | `hunger < 60` 預先充電 | 否 |

---

## 4. 遇襲反應決策矩陣（Combat Hostility Response Matrix）

非徵召且存活未倒地的小人，在 `tick_combat()` 敵方行動結束後，只要身邊有敵對目標（距離 `<= 6`，或 `target_pawn_id == pid` 且距離 `<= 8`），必執行 `decide_combat_response(p)`：

### 計算規則
1. **精神崩潰**：`mood < 10.0` → **`freeze`**（唯一允許留在原地的狀態）。
2. **和平主義者**：具備特質 `pacifist` → 必 **`flee`**。
3. **重傷撤退**：最大傷勢 `severity >= 0.55` → 必 **`flee`**。
4. **綜合戰意分數（`score >= 15.0` → `fight`；否則 `flee`）**：
   - 性格基底：`bravery * 0.45 - caution * 0.20`
   - 特質修正：`bloodlust` `+30.0`、`nervous` `-20.0`
   - 武器加成：`bow`（且 `ammo > 0`）`+28.0`；`club` `+20.0`；徒手／空弓 `-18.0`
   - 戰鬥技能：`(有箭弓用 shooting，否則 max(melee, shooting)) * 2.5`
   - 傷勢懲罰：`-severity * 35.0`

### 預設角色情境對照（驗算參考）

| 角色 | 關鍵特質與能力 | 徒手／無傷 | 持棍／弓（有箭） | 重傷（≥ 0.55） | 崩潰（mood < 10） |
|---|---|---|---|---|---|
| **羅迪·桑托斯** | `bloodlust`、`bravery 80`、`caution -60`、射11/近9 | `fight`（高戰意） | `fight` | `flee` | `freeze` |
| **碧雅（B-2 型）** | `bravery 80`、`caution 65`、近18/射12 | `fight`（高戰技） | `fight` | `flee` | `freeze` |
| **賽博少校** | `bravery 85`、`caution 55`、射16/近15 | `fight` | `fight` | `flee` | `freeze` |
| **巴瑞·歐卡佛** | `bravery 45`、`caution 75`、低戰技 | `flee` | `flee`／視技能邊界 | `flee` | `freeze` |
| **艾蓮娜·沃斯** | `pacifist` | `flee` | `flee` | `flee` | `freeze` |
| **阿媧** | `bravery 30`、`caution 60`、非戰鬥員 | `flee` | `flee`／視武器技能 | `flee` | `freeze` |

### 逃跑移動規則
- 清除 `attack_target` 並中斷一般工作（保留 `job_queue`）。
- 檢查四鄰可通行格 `(nx, ny)`，選擇**最大化與敵人曼哈頓距離**之格子（同距離時優先靠近營地儲物區，避免卡在牆角），確保不會主動走近敵人。
- 避免洗版：同一小人 30 ticks 內只發送一次 `combat_flee` 事件。

---

## 5. 自動化測試檢驗對照表（Verification Matrix）

| 檢驗項目 | 對應單元測試（[lib.rs](file:///D:/AILab/nuwa/core/src/lib.rs)） |
|---|---|
| 狩獵方向自動做弓／箭／裝備並打獵 | `hunt_direction_crafts_bow_equips_and_hunts_wild_animal` |
| 無鋸子時退回製作木棒並打獵 | `hunt_direction_without_saw_crafts_club_and_hunts` |
| 指定 `animal_id` 獵殺不被 `step()` 清掉 | `submit_intent_hunt_targets_specific_animal` |
| 飢餓時禁止放鬆並改為覓食、L3 整體狀態完整 | `starving_pawn_never_relaxes_and_forages_instead` |
| 營火／棋桌娛樂加成、睡覺不扣娛樂、聊天補娛樂 | `recreation_facilities_and_balanced_entertainment` |
| 飢餓優先於睡眠、嚴重飢餓中斷進行中工作、穿透停用群組 | `hunger_outranks_sleep_and_interrupts_running_job` |
| `飢餓 > 飲水 > 睡眠 > 其它任務` 嚴格順位 | `survival_priority_order_hunger_drink_sleep_other` |
| 睡眠低心情但不缺水時不會誤搶喝水 | `draft_medical_policy_health_and_gear` |
| `Robot`/`Android` 只吃電、不喝水／不睡覺／不餓死 | `robot_uses_power_only_and_never_eats_or_starves` |
| `Uploaded` 義體人偏好食物、充電扣心情、人類禁充電 | `cyborg_prefers_food_and_charging_lowers_mood` |
| 遇襲依性格／技能反擊或逃跑、崩潰才僵直原地 | `combat_response_fights_or_flees_by_personality_and_skill` |
| 狼突襲站立殖民者留下流血傷口 | `combat_damage_body_part_bleeding_and_downed` |
| 確定性 replay 雜湊一致 | `replay_reproduces_hash` |

---

## 6. 後續路線（Phase 2 預留）

- **食物等級與喜好系統**：
  - `Raw`（漿果／生肉／生薯）→ 基礎飽食度、無娛樂或微量 `-` 心情
  - `Simple Meal`（簡易熟食）→ 標準飽食度、`+` 微量心情
  - `Fine Meal`（精緻餐）→ 高飽食度、明顯心情與娛樂加成
  - `Lavish Meal`（奢華餐）→ 最高心情加成
  - 屆時可搭配特質（如 `gourmand` 饕客）與 `Uploaded` 義體人的食物／充電偏好曲線（永遠：`好食物 > 普通食物 > 生食 > 緊急充電（扣心情）`）。


---

## 7. 2026-12-31 需求模型增補（T-DOC-02 同步）

### 7.1 Safety 營地模型（T-CORE-04，Hu 核准）

| 規則 | 參數（`mods/core-params/params.json` `needs`） | 狀態／證據 |
|---|---|---|
| 近人恢復半徑 4→8（與社交半徑分離） | `safety_radius=8`、`safety_recover_near=0.03` | ✅ test `safety_does_not_decay_in_camp`；perf survival 量測 |
| 營地內（距儲物區 ≤16）或室內不衰減、慢恢復 | `safety_camp_radius=16`、`safety_recover_camp=0.01`、`safety_recover_indoor=0.02` | ✅ 3 人 safety min 46.4→57.2（seed42 7 天） |
| 真孤立遠離營地才衰減，速率降低 | `safety_decay_isolated=0.008`（原 0.02） | ✅ 正常分工不崩；遠征/孤立仍有意義 |
| 誠實註記 | — | 🟡 8 人 safety min 58.6→37.2（生產目標提高、工作更分散，mood crisis 仍 0）；1 人 mood crisis 6→58 為 entertainment 崩（單人社交/娛樂），非 safety 範圍 |

### 7.2 生產目標 per-capita（T-CORE-04）

| 規則 | 參數 | 狀態／證據 |
|---|---|---|
| `production_target() = clamp(ceil(per_capita × 存活人數), base, base×4)`，全呼叫點走 helper | `clean_water_per_capita=1.5`、`food_per_capita=2.0`、`wood_per_capita=1.5`、`preserved_food_per_capita=0.75` | ✅ test `production_targets_scale_per_capita`；3 人維持 base（clean 6/food 9 不囤積）、16 人 clean 24/food 32 |
| 誠實註記 | — | 🟡 3 人淨水歸零 tick 未降（113，生產鏈節奏問題）；16 人 zero_water 331 tick |

### 7.3 天氣 shelter 與溫度暴露（T-CORE-06，Hu 指示）

| 規則 | 參數 | 狀態／證據 |
|---|---|---|
| `shelter_needed`：雨/雪/溫度出舒適帶時，非危機小人往室內 relax（室內優先於戶外娛樂設施），戶外 discretionary 工作（chop/gather/fetch）暫停，室內生產/研究照常；危機生存仍外出 | snapshot `pawn.shelter_needed`、`pawn.temp` | ✅ test `weather_shelter_and_temperature_exposure`；perf survival 3 人兩 seed PASS |
| 失溫：低於門檻累積 hypothermia，衣物下移門檻 | `cold_exposure_temp=0`、`clothing_warmth=6`、`heater_warmth=6`（需供電） | ✅ −20°C 無衣物累積、−3°C 有衣物不受影響（test） |
| 中暑：高於門檻累積 heatstroke | `heat_exposure_temp=38` | ✅ 0.25 severity/天，舒適環境恢復 0.5/天，機器人豁免 |
| 既有模型確認 | 室內緩衝 buffer 0.55、雨雪移動/心情代價 | ✅ 與 §2 物種矩陣相容（機器人免暴露） |

### 7.4 相關量測基準

- `cargo test --lib`：T-CORE-04 後 137/137、T-CORE-06 後 139/139、T-CORE-07 後 140/140。
- `perf survival` 3 人 7 天 seed 42/2026：raid 縮放（T-CORE-03）後 PASS（alive 3/3、downed 0、mood crisis 0）。
- 生存需求人均基準（`docs/survival-needs-by-population.md`）：食物約 2.9 份/人/日、淨水約 1.5L/人/日（含衛生）。
