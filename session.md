# session.md — 當前 Session 交接紀錄

> 用途：防止 session 中斷或切換 AI 時遺失脈絡。**開工先看本檔與 [PROGRESS.md](PROGRESS.md)，收工必更新。**

- **最後更新時間**：2026-12-31（`+08:00`）
- **目前進度**：UI Spec v3 + UI Polish **65/65 ✅** ＋ Phase A/B 素材補齊 ＋ 電力狀態限縮 ＋ 獨立指令列／RW 框選／死亡原因顯示 ＋ 全域 i18n 外置與 `set_locale` 同步 ＋ **`wall_*` / `mood.*` / `condition.*` / `action.core:*` / 派系訴求明細漏譯補齊**。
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
- `50f6dba` `refactor(i18n): externalize all UI strings to locales`（`client` 1,504 keys、`core` 547 keys、`0` 硬編碼中文於 `client/**/*.gd`、`set_locale` 雙端同步、修復 `room.*`/`personality.*`/`body_part.*`/core 錯誤翻譯）
- （本次）`fix(i18n): add wall, mood, action & demand locales`（補齊 34 筆缺漏 key 至 **1,538 keys**、清理 `ui.s0127`–`ui.s0129`、派系訴求明細改用 `I18n.demand_name()` 消除 `medical_care 0/3` 與 `rest 0/0`）

---

## 2. 驗證與執行檔狀態

| 項目 | 結果 |
|---|---|
| `cargo test --manifest-path D:\AILab\nuwa\core\Cargo.toml --lib` | **127 passed; 0 failed**（Core 未動） |
| i18n 靜態稽核 | `client/locales`: **1,538 keys**、`core/locales`: **547 keys**；key parity 100%；`en.json` 0 CJK；`BUILDABLE`(30) / `mood.*`(29) / `condition.*` / `action.core:*`(36) / `icon.action.core:*` 全齊；`client/**/*.gd` 0 硬編碼中文 |
| `godot.cmd --headless --check-only`（`main.gd`） | exit 0；0 `SCRIPT ERROR` / `Parse Error` |
| 雙語 smoke test（`NuwaI18n` `zh-Hant` / `en`） | `SMOKE_I18N_PASS`（`wall_wood` / `wall_stone` / `wall_metal` / `mood.cyborg_charged` / `condition.missing_arm` / `action.core:draft` / `demand.medical_care`） |
| `dist/nuwa-core-serve.exe` | 已安裝（`4,449,280` bytes，`2026/12/30 23:57:57`） |
| `dist/nuwa-client.exe` | 已重新匯出（`108,723,424` bytes，`2026/12/31 01:42:43`，exit 0，無鎖定） |

---

## 3. 目前阻塞點

- 無。兩份 release 執行檔皆已更新且無鎖定。

---

## 4. 接手後立即做的下一步（Next Actions）

1. 實機驗收新版 `dist/nuwa-client.exe`：確認建築 → 結構列顯示 `木牆` / `石牆` / `金屬牆`、派系訴求明細不再顯示 raw `medical_care 0/3` / `rest 0/0`、雙語切換正常。
2. 轉入 **P2**：
   - `T-PERF-01`：250×250 規模內顯 1080p 實測 60 FPS
   - `T-CORE-01`：食物等級與飲食喜好

- 2026-12-31 minimap/UI 解析度：minimap 預設 216x242→340x404、標題 11px→content font、+/- 按鈕與滾輪縮放（200-520，存 ui_settings minimap_w）；project.godot 設計基準 1920x1080 + stretch canvas_items/expand（720p x0.67、1080p x1、1440p x1.33、4K x2）。四解析度截圖驗證無 script error，未 push。

- 2026-12-31 文件整理包 T-DOC-01（Muse）：spec v1.7 同步 ADR-28、production-chains/asset matrix 更新、Godot_spec §8.5/8.6；本地刪 docs/nuwa_ui_polish_spec_1230-2.md、docs/nuwa_ui_visual_animation_sync_specification_option_d.md（遠端需 Hu 手動 git rm）。未 push。

- 2026-12-31 T-SURV-01 自主生存一週（Muse，未 push）：perf survival 量測模式；儲水桶液體量 stored_amount 公升（喝0.5/洗1/淋浴5/廁所1L，舊存檔 stored_count 遷移，snapshot stored_amount/tank_level_pct）；河邊缺水 core:drink_raw（生水疾病風險參數）；衛生設施 wash_basin/shower/toilet 藍圖+自動藍圖洗手台+河邊洗滌危急替代；hygiene_decay 0.035->0.008、drink_safety 10->25；serve 補 assign/schedule/crop 通道（Godot 床位指定 UI 已接）；7天 seed42/2026/7/999 全 PASS 無死亡倒地；cargo test --lib 129 全套（修 layers test 後單跑過，全套重跑待確認）。

- 2026-12-31 T-UI-09 Inspector 分頁＋web 觸控（Muse，未 push）：實跑證實 4 分頁存在且可切換，原問題是每頁內容垂直堆疊溢出需捲動（狀態需求/心情修飾、技能只見 4/6 列、裝備攜帶物以下被切）；健康/需求/技能改單行列、心情修飾 2 欄格、醫療下拉併健康列、裝備單行卡、選中分頁朱紅 #C85A44、面板 400×520（spec 360×440 容不下其自身狀態內容，待 Hu 拍板），四頁全可見截圖 your_files/nuwa-inspector-tabs.png；新增 --insp-tab=/--lang= 截圖參數。web 兩檔加 touch（單指平移、雙指 pinch 中點錨定、10px/500ms 點選門檻、長按 500ms 右鍵選單、藍圖/指定模式拖曳模擬滑鼠）＋touch-action:none，harness 加 6 項 touch 斷言兩檔 ALL OK；順修兩檔既有 JS 語法錯誤（ob.(...) 與 &&/?? 混用，node --check 通過）。

- 2026-12-31 T-DEC-01 決策落地（Muse，未 push）：inspector 400×520 改 spec（Godot_spec/ui-spec-progress-matrix）；未實作承諾全排 roadmap 依序（憑證庫→俘虜→Storyteller→成就→遙測→WASM mod→真多地圖，PROGRESS 附理由）；lib.rs 拆 crate 規劃段落（defs/world/sim/ai/sync/core facade）；正式名稱擱置、官方代管 AI 不做寫入 decisions.md；cabin prefab 預接線 5 wire 格耗 scrap_metal×5（heater→lamp→門格），cabin test 驗證建成同電網。

- 2026-12-31 T-CORE-02 開場 3 人選人 core（Muse，未 push，未動 client/web）：`load_characters_selected(json, Option<&[String]>)`（None=前 3、Some=依序、未知/重複/空 Err 且不 mutate；`load_characters` 維持全 8 相容）；Pawn `char_index: Option<u32>`+`char_id: Option<String>`（serde default，舊存檔缺欄位以 id%pool_len 回填、present-null 不回填）；`Sim.character_pool: Vec<CharacterDef>` 入存檔，snapshot full 帶 `character_pool` 8 人（id/char_index/name/species/age/background/origin/card/quote+keys/top_skills 前 4/personality 6 維+summary/traits），Option D diff 僅 locale 切換重送；pawn cold snapshot 帶 char_index/char_id；serve/web/wasm `new_game` 接受 `characters:[id...]`（省略=預設 3，未知 id 回 ok:false 且不換 sim；boot/seed import 預設 3）；perf `survival <seed> [days] [pop]`（pop 人數取前 N 或逗號 ids，省略=3、傳 8 為舊全員，輸出格式不變；一般 perf 維持 8 人基準）。`cargo test --lib` 134/134（+5 新 test）。3 人 survival 7 天：seed42/2026 皆 alive 3/3 無死亡但 SURVIVAL_RESULT FAIL，唯一未過項 downed_pawn_ticks 219/167——probe 窗口尾端 tick 25200 raid grace 到期（1 raider+2 wolves）打倒人，raid 前 mood~70/safety 100；8 人對照 seed42 PASS。raid 是否依人數縮放待 Hu 拍板。wasm32 target 本機未安裝，wasm 區未編譯驗證。

- 2026-12-31 T-UI-10 選人 UI＋T-WEB-01 web base64 拆分（Muse，未 push）：Godot 主選單「新聚落」→選人 overlay（snapshot.character_pool 8 卡：char{char_index}_idle 頭像/top3 技能★/性格+trait/背景+card 首句，預選前 3、勾恰好 3 才可確認、隨機 3、ESC/返回主選單，確認送 new_game{seed,characters} pool 序；pool 未到顯示等待、snapshot 到達自動填卡；--open-char-select 截圖參數，--skip-main-menu 不受影響）；`_pawn_sprite_id(pid,sp,char_index=-1)` 優先 char_index、缺欄 fallback 舊 id 邏輯，main 三處＋world_25d 同步；client locales +10 keys（雙語 1,562）。web 兩版底列「新聚落」→同等 8 卡勾 3/隨機/確認（POST /new_game，pages postJson 加 '/new_game':'new_game' wasm 路由），pawnSprite 用 char_index（id fallback）。web 內嵌 base64 全拆 web/assets-js/ 7 檔（tiles-assets 669,658B、animal-frames 289,698B、frames-sprites 223,368B、char-frames-0..3 280,461/317,491/302,883/345,515B，皆 <800KB），HTML 以相對 script src 載入（index 2,688,215→266,454B 含選人 UI、pages 2,696,429→274,691B），HTML 內 data:image 歸零；web.rs GET /assets-js/* 白名單 include_str serve（未知檔回 "not found" 文字）；pages.yml 加 `cp -r web/assets-js _site/assets-js`（本地已改，完整新檔另交 Hu 手動上傳 your_files/nuwa/pages.yml）。驗證：Godot check-only main/world exit 0、xvfb+opengl3+serve 中文選人截圖 your_files/nuwa-char-select.png 無 script error、--skip-main-menu 直入遊戲截圖確認；cargo build web/serve 通過，實跑 GET / 與 7 支 assets-js 皆 200、POST /new_game 選 elena/awa/old_mao 後 pawn char_index=6/4/2 正確；node --check harness/assets-js/兩版 inline JS；harness 兩版各 99 checks ALL OK（含 8 卡/預選/2 與 4 人不可確認/隨機/pool 序 payload/char_index sprite+fallback/128 frames/無 inline base64）。缺口：wasm32 target 本機未安裝、現有 nuwa_core.wasm 為 T-CORE-02 前舊 binary（無 character_pool），pages harness 以 fed snapshot pool 注入驗 UI 邏輯，wasm new_game/pool 須待 CI（pages.yml 從 source 重編）或 Hu 本機重編驗證；en 版角色 background 為 core locale 既有 slug 值（如 mayor_strongman），非本次引入。

- 2026-12-31 T-CORE-03 raid 依人數縮放（Muse，未 push）：params.combat 新增 raid_scale_reference_population=8、raid_min_wolves=1；raid_composition()=floor(base*alive/8)，wolves 下限 1（3人=1狼0掠奪者、8人=2/1不變、16人=4/2；away 計入、dead 不計、reference=0 停用縮放）；spawn_raid 改用之。test raid_composition_scales_with_population（1/3/4/8/12/16 人+away/dead+spawn+停用），既有 raid loot test 補至 8 人。cargo test --lib 135/135。perf survival 3人7天 seed42/2026 皆 PASS（alive 3/3、downed 0、crisis 0；修前 downed 219/167 FAIL）。

- 2026-12-31 T-CORE-04 修 3 人平穩（Muse，未 push）：safety 模型改版（safety_radius=8 近人恢復、營地半徑 16 內/室內不衰減慢恢復、孤立衰減 0.02->0.008，params.needs 新增 safety_radius/safety_camp_radius/safety_recover_camp/safety_recover_indoor）；生產目標 per-capita（production_target()=clamp(ceil(per_capita*alive),base,base*4)，clean1.5/food2/wood1.5/preserved0.75 每人，全呼叫點改走 helper）；perf survival pop 支援至 32（>8 複製角色量測）。量測 seed42 7天修前->修後：3人 safety min 46.4->57.2、mood crisis 0->0、zero_water 113->113；8人 safety min 58.6->37.2（crisis 仍 0，目標提高工作分散）、zero_water 96->95；16人 zero_water 331、mood crisis 0（修前 perf 不支援 16，文件舊值 ~1000）；1人 safety min 34.2->61.8、mood crisis 6->58（entertainment 崩，單人社交/娛樂問題非本次）。新 test production_targets_scale_per_capita、safety_does_not_decay_in_camp；cargo test --lib 137/137。
- 2026-12-31 T-WEB-02 web 分頁+iPad 全顯示（Muse，未 push，Hu 截圖 a100a6d）：web 兩版 inspector 改分頁 狀態/裝備/技能/AI（同 Godot 定義，window._inspTab 保持、inspTab() 切換、sticky 分頁列）；HUD 修復：viewport meta（原本缺）、#stage 100dvh（iPad Safari 100vh 裁底選單主因）、bottombar safe-area-inset-bottom+左對齊捲動、survivalbar chips flex:none、pawnbar 左置限寬捲動不再壓其他庫存（庫存下移 top:152）、events 限高 17vh、inspector 定位事件列下方 bottom:150 寬 min(360px,38vw)、<=1200px 字級縮。harness 加分頁/viewport 斷言，兩版 ALL OK；node --check 兩版 inline JS 通過。Godot inspector 分頁先前已上線（T-UI-09 截圖），Hu 看到的是 web 版長捲軸。未真機 iPad 驗證。

- 2026-12-31 T-CORE-05 敵對感知（Muse，未 push）：hostile state search/chase；視野 wolf14/raider18（params.combat）+LOS、夜間×0.6、室內目標×0.5、近身感知3格免LOS；未發現沿營地外圍 ring18 八方位 deterministic 搜索 waypoint，不直衝玩家；失去視線600 tick 回搜索（期間往最後目擊點）。snapshot hostiles.state。動物反擊為被獵反應式、無直衝問題。test hostile_perception_search_chase_and_lose_target。
- 2026-12-31 T-CORE-06 天氣/溫度（Muse，未 push）：shelter_needed（雨雪/溫度出舒適帶，衣物保暖 clothing_warmth=6 參數化）；非危機小人雨雪極端溫往室內 relax（relax 目標室內優先）、戶外 discretionary 工作（chop/gather/fetch）暫停、室內生產/研究照常；危機生存仍外出，暴露代價：低於 cold_exposure_temp=0（衣物下移）累積 hypothermia、高於38 heatstroke，0.25 severity/天，舒適恢復0.5/天，機器人豁免；snapshot pawn.shelter_needed（temp 原有）。test weather_shelter_and_temperature_exposure。cargo test --lib 139/139；perf survival 3人7天 seed42/2026 PASS。

- 2026-12-31 T-CORE-07 防禦建設（Muse，未 push）：沙包 ObjKind31（cover_sandbag=0.55 參數化、跨越×1.8、stone×2）、陷阱 32（敵對觸發 trap_damage=35、trap_single_use/reset_ticks=600、小人機率0/動物0.1 參數化、steel+plank）、砲塔 33（電網供電 turret_power_use=8、箭彈自動補彈 capacity40、range14/damage16/cooldown75/hit0.75、無電無彈警告事件、parts×3+steel×3）；藍圖分類 defense（沙包/陷阱）+power（砲塔）；雙 client 程式繪製+資訊卡+i18n，PNG 缺口註記 asset matrix（obj_sandbag/trap/turret.png）；cargo test 140/140，Godot check-only main/world_25d 通過，web JS node --check 通過。

- 2026-12-31 T-WEB-03 web inspector 分頁過濾（Muse，未 push）：根因狀態 panel 內重複衣物/武器/義肢三行（裝備 panel 亦有）；兩版移除狀態頁該三行，徵召中改獨立狀態行保留；harness 新增斷言狀態 segment 不含衣物：/武器：/義肢／植入：且裝備 segment 含三者+作息／指派；node --check harness+兩版 inline JS 通過，real snapshot harness 兩版 ALL OK。

- 2026-12-31 T-WEB-04 web 選單/HUD 全面修復（Muse，未 push，Hu iPad 截圖 be782e8「一堆選單問題/按下去很常沒反應/小地圖被蓋住/設定整併」）：點擊無反應根因=pawnbar/inspector 每幀 innerHTML 重建，touchstart 與 click 之間按鈕被換掉；修 pointerdown 期間凍結 pawnbar/inspector 重建、button touch-action:manipulation+min-height40（bottombar44）、bars z-index30 高於面板20、面板外點地圖關閉不誤觸（capture pointerdown/mousedown/touchstart 攔截）。面板：全部彈出面板 max-height calc(100dvh-124px)+捲動、sticky ✕ 關閉鈕、toggleWin 開新關舊、bottombar 選中態 .on、archmenu/debugwin 限高。設定整併：bottombar 移除 AI/除錯/存檔/教學/種子/選單，只留單一「設定」；settingswin 分頁 選單/AI/存檔/種子/教學/顯示/除錯，嵌入既有面板 DOM（embedded class 取消定位），顯示頁新增介面字級（--uiscale+localStorage），教學頁按鈕開獨立教學面板（auto-open 不受影響），menuLayout 保護 id 改 settings。minimap：minimapRect() my=196（events 下方）、inspector top:356px 讓位、events max-height118px，太陽軌道移入 minimap 頂部，click 同步 minimapRect。驗證：node --check harness+兩版 inline JS；real snapshot harness 兩版 ALL OK（新增 T-WEB-04 四項斷言：設定單入口/面板限高觸控/點擊凍結/minimap 讓位；seed/tutorial 斷言改查 SETTINGS_TABS）。未真機 iPad 驗證。

- 2026-12-31 T-WEB-05：web inspector 縮至 min(300px,32vw)/12px/top346 bottom132（events 同寬），可收合標題列，與面板互斥（開面板收合 inspector、選人/物件展開並關面板）；harness 兩版 ALL OK，未 push。

- 2026-12-31 T-WEB-06（Hu「左側空間要利用」）：web 兩版 inspector 移左欄（top152/bottom132/left10/300px），其他庫存移右欄 minimap 下（top346/bottom132/right10/170px），events/minimap/時鐘右欄、地形資訊左下；harness 定位斷言＋兩版 ALL OK、node --check 通過；未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-07（Hu「地形跟物品應該是在點擊時候pop up」＋「上方人物資訊空間也佔太多了」）：web 兩版移除常駐 #terraininfo hover 欄；地形/物品/物件/藍圖/區域/敵對資訊改 #objpopup 浮動卡（showObjPopup 近點擊定位+viewport clamp、寬 min(320px,92vw)、限高捲動、✕ 鈕），renderObjInfo/renderObjActs/renderHostileInfo 改寫 objinfo/objacts，不再覆寫左欄小人 inspector（分頁維持、loop 獨立刷新 pawn info/acts）；關閉：再點同一目標、Esc（階層 ctx>mode>popup>selection）、✕、選小人、開任何面板（closePanels）、minimap 跳轉、刪區域；點擊物件保留小人選取（popup 優先指派鈕可用）。pawnbar 卡 92×64→76×44、名字 12px/心情條 4px/動作 10px、容器 padding 縮，inspector top 152→122 回收空間。harness：物件/敵對斷言改讀 objinfo/objacts、新增 T-WEB-07 popup 功能測試（開啟/近點擊 414,314/clamp/關閉清空/小人選取保留）＋pawnbar 尺寸斷言；node --check harness+兩版 inline JS；real snapshot harness 兩版 ALL OK。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-08（Hu「你覺得這個應該是直接顯示的喔」）：web 兩版 bottombar 移除常駐「新聚落」按鈕，移入設定面板新增「遊戲」分頁（SETTINGS_TABS 首項 game、#gametab「新聚落（選人重新開始）」＋存檔提醒）；confirmNewGame() 先 confirm 防誤觸（取消不動作），確認後關設定、openCharSelect 進選人。harness 新增 T-WEB-08 斷言（bottombar 無新聚落、遊戲分頁/入口/confirm、openCharSelect 僅 confirmNewGame 呼叫）；node --check harness＋兩版 inline JS；real snapshot harness 兩版 ALL OK。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-09 web UI 全面 review（Muse，未 push，Hu「整個review一次」+截圖「這樣能看到的東西剩多少」+「其他庫存為何要常駐」）：修 embedded 設定面板使 anyPanelOpen 恆真、地圖點擊被永久攔截；Esc 關面板；全部 opener 互斥（arch/systems/missions/expedition/prod/dialogue/charsel/work/research）；inline 88/92vh 與 z-index 覆蓋移除；pointer 凍結擴及開窗重繪。地圖可視最大化：inspector 260px 且收合=完全隱藏（選人才開）、events 260×84 無事件隱藏、其他庫存預設隱藏改 topbar「其他庫存」鈕展開 popup、minimap 140→110、pawn 卡 64×38、survival/bottom bar 精簡、clock 精簡、objpopup 280px 高度上限 320、對話泡泡 11–13px/最多2行/同時4個/重疊上移去堆疊、tutorial 置中底部、ctxmenu 限高 clamp、選人 footer sticky、設定預設分頁 game、底列設定鈕 sticky。HUD 佔比（1180×820 估算）預設常駐 48%→15%（地圖可視 52%→85%）；inspector+events+popup 全開約 61%→43%。harness 新增 T-WEB-09 六項斷言，兩版 ALL OK，node --check 通過。未真機 iPad 驗證。待決：History placeholder 入口、Godot 設定分頁/minimap 尺寸不一致、bottombar 14 鈕分組、events 點擊展開歷史。

- 2026-12-31 T-WEB-10 topbar 精簡（Muse，未 push，含 T-WEB-08/09 未 push 改動）：topbar 只留食物（鮮+保存合計）/飲水/電力/人口 chip＋敵對警示 chip，保存食物/生水/水缸/木材/木板與其他庫存收進「資源 ▾」popup；每個 chip hover title＋點擊/觸控 showChipDetail 細節（食物組成鮮食/保存/熟食/肉/蛋/奶/起司＋人均天數＋警示門檻、飲水淨/生/水缸＋天數、電力儲存/發耗/電網明細、人口/遠征/季節/種子、敵對）。harness 兩版 ALL OK、node --check 通過；未真機 iPad 驗證。

- 2026-12-31 T-WEB-11 topbar 移除世界種子（Muse，未 push，Hu「為啥要顯示世界種子」）：web 兩版人口 chip 細節移除種子行，種子只在設定種子分頁（seedwin/renderSeed 保留）；harness 新增 T-WEB-11 斷言，兩版 ALL OK、node --check harness＋兩版 inline JS 通過；未真機 iPad 驗證。

- 2026-12-31 T-WEB-12 選單/UI 繼續整理（Muse，未 push，含 T-WEB-08~11 未 push 改動；Hu「你還是先把選單跟UI整理」）：History placeholder 改實作面板 #historywin（事件/決策紀錄分頁；目前警示 matalert/ev 移入面板、歷史事件 client 累積去重上限200可點跳轉、決策重用 dbgLog 上限80，明細指引設定除錯分頁；PANEL_IDS 納入互斥/Esc/面板外關閉、底列再點切換關閉）；bottombar 14 鈕分組 建造（建築/藍圖）/管理（工作/作息/指派/動物/野生）/世界（研究/任務/貿易/遠征/歷史/派系）直式組標+分隔線，設定 sticky 右端不變，applyMenuLayout 依 MENU_GROUPS 把按鈕 append 回組容器（選單自訂顯示/順序相容）；events 常駐列表改警示數 badge（⚠ 警示 N，無警示隱藏，點擊開歷史事件分頁；難民接受/拒絕等操作在面板內），pawnbar max-width 放寬至 calc(100vw-170px)；全 HUD 再掃：常駐僅 survivalbar/pawnbar/警示 badge/minimap/時鐘/bottombar，inspector/topbar 預設隱藏、其餘面板互斥；順修指派面板服裝過時文案與地形卡溫度過時註記。harness 新增 T-WEB-12 四項斷言（含功能測試 open/去重/決策分頁/切換關閉），兩版 ALL OK（index 123 checks）、node --check harness+兩版 inline JS 通過；未真機 iPad 驗證。

- 2026-12-31 T-WEB-13 時鐘精簡（Muse，未 push，含 T-WEB-08~12 未 push 改動；Hu「時間季節tick 速度」）：web 兩版 clockbar 常駐只留時段圖示（PHASE_ICON 🌅/☀️/🌇/🌙）＋第 N 天＋速度控制鈕；移除 tick 數字與 HH:MM/季節/天氣溫度常駐文字，改 tickEl.title hover 細節（時段文字＋時刻＋季節第N天＋weatherText 天氣/溫度）。harness：tick rendered 斷言改 clock slim（第N天、無 tick/季/天氣常駐、title 含天氣）、weather 斷言改讀 tickTitle、新增 T-WEB-13 斷言（PHASE_ICON/tickEl.title/無 '　tick '+snap.tick/title 季第N天）；node --check harness＋兩版 inline JS 通過，real snapshot harness 兩版 ALL OK。未真機 iPad 驗證（hover title 觸控不顯示，屬已知限制）。

- 2026-12-31 T-WEB-14/15 時鐘移 topbar＋全 UI 移除 tick（Muse，未 push，含 T-WEB-08~13 未 push 改動；Hu「這些精簡後移到top bar」+「Tick這種玩家根本不該知道的」）：clockbar 改 inline span 移入 survivalbar 右端（margin-left:auto，時段圖示＋第N天＋速度鈕，hover 細節保留），右下常駐移除，inspector/topbar bottom 132→66。新增 fmtDayTime/fmtDur，玩家可見 tick 全改天數/時刻/約X天小時（歷史事件/決策、遠征紀錄/出發返回、貿易 ETA/商隊抵達停留/送達、派系期限、組長分工/到期、難民期限、漿果再生/陷阱重置、技能說明每 tick 文案），debug 除錯分頁保留 t<tick>。harness 新增 T-WEB-14/15 斷言、舊 ETA/分工 tick 斷言改新文案，node --check harness＋兩版 inline JS，real snapshot harness 兩版 ALL OK（126 checks）。未真機 iPad 驗證。

- 2026-12-31 T-DOC-02 matrix 同步（Muse，未 push，Hu 核准）：ui-spec-progress-matrix 新增 §10（Godot minimap 340×404/解析度 720p–4K、inspector 400×520、選人畫面、web T-WEB-02~15 逐項狀態+證據、已知不一致：Godot/web 設定分頁與 minimap 尺寸、T-WEB-08~15 未 push 未真機）；asset-object-matrix 總覽改 30 種 ObjKind（衛生 28–30、防禦 31–33 程式繪製 PNG 缺口 6 件）、角色 16 幀/128 PNG+web 128 frames 拆檔、assets 實數 496；colonist-needs 新增 §7（safety 營地模型參數、人均生產目標、天氣 shelter、失溫/中暑門檻與量測誠實註記）。

- 2026-12-31 T-UI-11 UI 繼續改善（Muse，未 push，含 T-WEB-08~15 未 push 改動；Hu「繼續吧」+「spec 沒有牽扯到的不該顯示」+「為何漿果會有故障率」）：設定分頁 canonical 定義 game/display/audio/controls/ai/save/seed/tutorial/menu/debug 寫入 docs/ui-spec.md，web 補 controls 分頁、Godot 補 game/save/seed（種子移出 gameplay）/tutorial/debug 分頁並重排、舊 id 別名 video→display/gameplay→game；未實作不顯示原則寫入 ui-spec 並套用：音效分頁（Phase Z）web/Godot 皆隱藏、Godot 選單分頁（無功能）隱藏、未解鎖建築（web architect/Godot build bar+architect）與未解鎖配方（web）隱藏不灰掉，研究樹未解鎖節點保留。選人卡英文背景 slug 修復（mods/characters/locales/en.json 8 筆改英文 prose：Iron-fisted Mayor 等）。inspector 疾病雙條截圖驗證：注入 illness condition 至 autosave 副本、serve+Godot xvfb --insp-tab=status 截圖 your_files/nuwa-inspector-disease.png，Progress 44%/Immunity 39% 雙條可見可讀（左欄壓縮），截後還原 autosave。minimap 尺寸策略文件化（Godot 340×404 可縮放桌面/Hu 要求 vs web 110 iPad 常駐預算）。自然物故障率根因：core fault_probability 把可燃（樹/漿果/家具）當故障率；改設備限定（水缸/電力設備/工作站/燈/暖爐/砲塔），web 物件卡故障/使用次數同步設備門檻，Godot 本未顯示；test fire_tank_leak_and_fault_accumulation 加漿果 fault=0 斷言通過。驗證：harness 兩版 ALL OK（含 T-UI-11 canonical 分頁斷言）、node --check、Godot check-only main/world_25d 通過。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-16 popup 分兩區（Muse，未 push；Hu「Pop up視窗把一堆東西顯示在一起，分成兩部分」）：web 兩版 objpopup 上區 .objsel（選定物品/物件/藍圖，朱紅分隔線）、下區 .objenv「地形／環境」（地形+移動成本+肥力、室內外、室外溫度、季節/天氣，虛線分隔）；室內/溫度自物件 extra 移入環境區；harness T-WEB-16 斷言，兩版 ALL OK。未真機 iPad 驗證。

- 2026-12-31 T-WEB-17/18 bottombar 精簡＋AI/debug 只在設定（Muse，未 push，含 T-WEB-08~16 未 push 改動；Hu「底下還是太多」+「Ai debug 應該都在設定裡面」）：web 兩版 bottombar 常駐只留建造/管理/世界/設定 4 鈕，分組鈕 toggleSubmenu 向上展開 .submenu（原 13 功能鈕保留、applyMenuLayout 改 append 至 data-submenu 容器、選單自訂相容），選項目/Esc/closePanels 自動收合，groupbtn .on 朱紅；harness T-WEB-12 斷言改 submenu 版、新增 T-WEB-17。AI/debug：web 確認僅設定分頁入口（harness T-WEB-18 斷言無 data-menu ai/debug）；Godot MENU_DEFS 移除 ai/debug 底列鈕（設定 AI 分頁與除錯分頁開啟鈕既有），_on_menu_button debug 改 _open_settings("debug")，AI 狀態指示碼以 menu_buttons.has("ai") guard 變死碼保留。驗證：node --check harness+兩版 inline JS、real snapshot harness 兩版 ALL OK（130 checks）、Godot check-only main/i18n_data exit 0。未真機 iPad 驗證。

- 2026-12-31 T-WEB-19 指令第一層（Muse，未 push，含 T-WEB-08~18 未 push 改動；Hu「指令是常用的吧」+「使用率高的才該在第一層常駐」）：web 兩版 bottombar 第一層新增 .orderbar 常用指定圖示鈕 9 個（🪓砍樹/🧺採集/⛏️開採/🪣取水/📦搬運/🌱播種/🌾收穫/🧨拆除/✕取消，title 說明、onclick setBpMode('designate:*',this) 拖曳框選發布給全體），分隔線後保留建造/管理/世界/設定分組鈕；setBpMode 清除 .orderbtn sel、新增 syncOrderBtns() 於 loop 同步（Esc/右鍵取消後選中態不殘留）；低頻指定 maintain/extinguish 留建造→指定分類。原則寫入 docs/ui-spec.md「第一層常駐原則」。harness 新增 T-WEB-19 斷言，node --check harness+兩版 inline JS，real snapshot harness 兩版 ALL OK。未真機 iPad 驗證。

- 2026-12-31 T-UI-12 Godot HUD 第一層掃描（Muse，未 push；Hu「為何你的還有倉庫跟字型調整」+「前面說的不要顯示其它物品還是有啊」+「Pot saw」）：移除 top bar 常駐「倉庫總覽」鈕與 A-/A+ 字型鈕（字型滑桿本就在設定顯示分頁，locale hint 同步改文案）；生存資源標籤改可點擊（mouse_filter STOP+手形游標+gui_input）展開倉庫 modal，tooltip 附點擊提示；other_stock_panel 預設 visible=false（鍋具/鋸子/扳手等工具物品只在點擊展開的倉庫出現）；web 資源 popup #topbar 本就 display:none、點「資源 ▾」才展開，harness 新增 T-WEB-20 斷言。順掃：空警示面板不常駐（cards 空 alerts_panel 隱藏，移除 events_empty 卡）、Godot 時鐘移除 Tick（ui.s0525 改第N天（季節）·天氣）。驗證：Godot check-only main.gd exit 0、xvfb+serve 截圖確認 top bar 無倉庫/A±、無其他庫存面板、無 Tick；harness 兩版 ALL OK。未 push。

- 2026-12-31 T-WEB-21 教學卡不常駐（Muse，未 push；Hu「那個教學一直顯示很煩」）：根因 maybeAutoTutorial 只記記憶體 _tutAuto/_tutClosed，每次重載又自動跳。web 兩版改 localStorage nuwa_tutorial_seen：首次自動顯示一次，關閉/跳過即 tutMarkSeen 記住不再自動顯示，之後只在設定教學分頁 openTutorial 開啟。harness 新增 T-WEB-21 斷言，node --check harness+兩版 inline JS，real snapshot harness 兩版 ALL OK。未真機 iPad 驗證。

- 2026-12-31 T-WEB-22 minimap 右上＋提醒接下方（Muse，未 push；Hu 佈局）：web 兩版 minimapRect my 140→44（右上，survivalbar 下），#events 警示 badge top:160px right:10px 接 minimap 下方（原 top44）。harness T-WEB-04/06 my 斷言同步、新增 T-WEB-22，node --check，兩版 ALL OK。未真機 iPad 驗證。

- 2026-12-31 T-WEB-23 HUD 半透明（Muse，未 push；Hu「背景可以透明」）：web 兩版 .hud washi .80+blur4、survivalbar/bottombar charcoal .84、pawnbar .72/卡 .78、alertbadge .88、ctxmenu .88；minimap 框 rgba charcoal .82、底圖 globalAlpha .88。harness T-WEB-23 斷言、node --check、兩版 ALL OK。未真機 iPad 驗證。

- 2026-12-31 T-WEB-24 截圖自審修復（Muse，未 push；Hu 截圖 9cc1510＋「UI的對比又改爛了」）：inspector 260→220px/24vw、top96、max-height calc(100dvh-170px) 不再滿高、需求條 120→84px、收合鈕改朱紅「收合 ✕/▸ 展開」；reason i18n：REASON_ZH/reasonZh（food_shortage 食物不足/water_shortage 淨水不足/wood_shortage 木材不足/research 研究進行中/needs/defiance/own_direction/manual/player_dialogue/socialize，未知 key→聚落需求、中文原樣），套組長分工/分工表/AI 最近紀錄（debug 除外）；觸控文案：IS_TOUCH（pointer:coarse/maxTouchPoints）選人提示改長按版，不顯示右鍵/Shift；對話泡泡避讓：clamp 畫面內、侵入 minimap+警示區（top-right）翻到小人左側、上限避 topbar；minimap my 44→56 不被 topbar 切、警示 badge top 160→176 接下方；標題+版本號移出 topbar 至設定「遊戲」分頁（#ver 保留，VERSION/showVersion 不變）；對比修復：.hud .80→.94、survival/bottom .84→.95、pawnbar .72→.92/卡 .78→.96、alert/ctx .88→.96、inspector .94、minimap 框 .82→.94/底圖 alpha .88→1，透明只留邊緣感、可讀優先。harness 新增 T-WEB-24 斷言、舊 my/top/opacity 斷言同步，real snapshot 兩版 ALL OK（各 136 checks），node --check harness+兩版 inline JS 通過。未真機 iPad 驗證（Hu 自行驗觸控）。

- 2026-12-31 T-WEB-25 WoW 任務清單式提醒＋面板全不透明（Muse，未 push，含 T-WEB-24 未 push 改動；Hu「我說的是wow的任務清單那種」+「其他的沒必要的幹嘛要半透明」）：web 兩版 #events 改 quest tracker——minimap 下方（top:176 right:12、寬 min(250px,34vw)、右對齊）無面板底框/邊框/陰影、背景全透明，警示標題金字（#FFD76A）＋目前警示/事件文字行（matalert 警示行 #FFB59D、事件/敵對/難民行 #FFF8EC/#FFE9A8 連結）全加黑 text-shadow 描邊可讀，上限 6 行＋「…還有 N 項（點警示展開）」，標題點擊開歷史、跳轉連結/難民接受拒絕鈕可點（pointer-events auto），其餘穿透地圖（container pointer-events:none）；trackerlines 納入 pointer 凍結防點擊被重建吃掉。其他面板取消所有半透明：.hud/survivalbar/bottombar/pawnbar/ctxmenu/inspector/minimap 框與 sun track、對話泡泡/名字牌/狀態圖示底全改實色 alpha 1（#F3ECE1/#2E2924/#FBF6EC），移除 backdrop-filter blur，washi-95/92 變數改實色，chip/選中態 tint 改實色等值。harness：T-WEB-23 斷言改全不透明、新增 T-WEB-25 tracker 斷言、T-WEB-22/24 同步；node --check harness＋兩版 inline JS 通過，real snapshot harness 兩版 ALL OK（各 137 checks）。未真機 iPad 驗證（Hu 自行驗觸控）。

- 2026-12-31 T-WEB-26 iPad 藍圖部署修復（Muse，未 push，含 T-WEB-24/25 未 push 改動；Hu「iPad的藍圖不能部署了」+「iPad沒有按鍵，應該提供旋轉icon」+「原本是雙擊可以部署」）：根因雙層攔截——(1) archmenu 選藍圖後保持開啟且在 PANEL_IDS，document capture 面板外點擊攔截（pointerdown/mousedown/touchstart）吃掉地圖 tap 只關面板；(2) 觸控 bpMode 走 mouse 模式只合成 mousedown/mouseup，藍圖/預製/搬移放置寫在 cv.onclick 永不觸發（指定/刪除在 mouseup 發布故正常）。修 web 兩版：放置模式（bpMode/moveMode）地圖 tap 關面板但不 preventDefault/stopPropagation 放行；touchEnd mouse 模式 mouseup 後合成 click 並 suppress 原生 click 350ms（指定/刪除 mouseup 已設 suppressClick，合成 click 被吞不重複發布）；雙點/雙擊同格同模式 500ms 去重（_lastPlace）只部署一次，單點亦可部署；預製（prefab:）放置模式顯示右下 60px ⟳ 旋轉圖示鈕 #rotatebtn（rotatePrefab()，loop 同步顯示，提示文案改點旋轉鈕或 R），單格建築無旋轉不顯示。harness touchTest 新增觸控模擬：藍圖 tap 部署、雙點同格一次、rotatePrefab 後預製 tap 帶 rotation=1、搬移 tap、指定 tap 只發布一次；node --check harness+兩版 inline JS；real snapshot harness 兩版 ALL OK（138 checks）。未真機 iPad 驗證（Hu 自行驗觸控）。

- 2026-12-31 T-WEB-27 web 截圖對比檢查（Muse，未 push，含 T-WEB-24~26 未 push 改動；Hu「你先截圖看看顏色對比符合spec了沒」）：VM Chromium 被 Hatch WebGL 政策擋（playwright 下載亦失敗），無法真瀏覽器截圖；改實際 CSS 色值量測（WCAG 比值）＋樣字色票圖 your_files/nuwa-web-contrast.png（圖上標明非瀏覽器截圖），對照 Godot_spec §4 色票/§9 對比。原 PASS：topbar/bottombar 11.85、surv chip 10.23/warn 5.39/crit 7.23、面板主字 10.68、按鈕 11.63、連結 5.75/warn-ink 5.60/moss-ink 6.33、tracker 金 4.52/白 5.92/連結 5.20（草地 #55663F＋黑描邊）。不符已修（web 兩版）：選中/hover 朱紅底 3.45→朱紅墨 #9E3B28 底 5.56（朱紅留邊框/outline）；ink-soft #6B5D4F（5.42，淺於 spec §9 下限）→#4A4238 8.41；進度條填色改 ink 變體（vs track 原 2.04/1.88/2.31→4.09/3.62/3.71，含需求/耐久/技能/研究/任務/pawn 心情條）；tracker warn #FFB59D 3.68→#FFD2BE 4.53；objenv opacity 疊加 .69（4.40）移除改 ink-soft；深底邊框深木/charcoal 1.70→#9A7A52 3.62（survivalbar/bottombar）。未修註記：disabled .45=2.46（WCAG 豁免＋spec 鐵律 5 鎖定 .55）；tracker 在沙地 #CDB680 上比值 1.2–1.9 靠黑描邊（WoW 式固有，Hu 佈局在 minimap 下多為草地）；spec §4 和紙透明 92–95% 已被 Hu T-WEB-25 全不透明覆寫；鐵律 3 禁彩色 emoji 與現況不符（非對比範圍，未動）。harness 新增 T-WEB-27 斷言，node --check，real snapshot 兩版 ALL OK。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-28 截圖自審2（Muse，未 push，Hu 截圖 c5b7b94＋「人物資訊還是重複裝備，一堆顏色都錯」）：根因 generic button{color:ink} 蓋過深底繼承色，topbar chip（食物/飲水/人口/資源）深底深字只剩圖示、設定鈕 charcoal 底深字像 disabled；以 spec 色票顯式 fg/bg 對校正（chip #F0E8DC/#3A332C、warn/crit、clock/bottombar 按鈕 #FBF6EC/#3B322A、設定鈕同、選中 #9E3B28/#F0E8DC、inspector 和紙 #F3ECE1/墨 #3B322A、insptabs 選中朱紅墨）。裝備重複根因：#acts 在分頁外常駐 render weaponActs/install；改只在裝備分頁顯示（inspTab 切換重繪 acts），狀態分頁不再重複。availableWeapons 移除全目錄 fallback，只列庫存持有（listed 交集庫存），weaponLabel 去英文 slug，equipbtn 緊湊列（裝備 中文名＋庫存 N），無可裝備顯示提示。泡泡：上限 4→3、寬 130→110、候選位置（右/左/上/下）全重疊則跳過不堆疊遮屋。harness 新增 T-WEB-28 斷言並同步舊斷言（slug/泡泡上限/裝備分頁），real snapshot 兩版 ALL OK（各 140 checks），node --check harness＋兩版 inline JS 通過。未真機 iPad 驗證。

- 2026-12-31 T-WEB-29 全 UI 去重審計＋debug 嵌入設定（Muse，未 push，含 T-WEB-28 未 push 改動；Hu「Popup還是顯示重複的資訊」+「到處都有重複」+「Debug 視窗還是獨立的，只是從設定裡面打開」）：debug 真正嵌入設定除錯分頁（移除獨立標題/關閉鈕、移出 PANEL_IDS、embedded class 初始即掛）；設定嵌入面板（AI/存檔/種子/選單）移除重複標題與關閉鈕；種子分享碼只顯示一次（input）。popup：env 區地形/肥力與選定區去重（地形/種植區不重複）、季節天氣只在時鐘 hover、儲物區全體庫存移除（資源清單）、種植區季節/刪除說明去重、終端電力總量/研究台研究點與已解鎖/工作站配方清單/水缸全聚落總量/砲塔供電/灑水器故障與電力/電池總量/中繼半徑/牆耐久數字/燈暖爐耗電 desc/通用數量行/頁尾關閉提示全移除（各有唯一顯示處）；敵對卡指令只在 acts、攻擊鈕不重複名稱；順修水缸卡存水量讀 selObj 誤（改 ob.stored_*）。inspector：狀態頁移除徵召（acts 提示）、遠征長文（acts 警告）、組長分工（派系面板）、speech（泡泡/AI 社交）；AI 頁移除原始回應（目標/理由已列）；裝備頁移除作息/指派（指派面板）與說明行；weaponActs 標題與裝備頁武器行去重；acts 操作提示只留已選人數（操作在設定）；對話狀態只留通訊覆蓋（關係/心情/工作在 inspector）。topbar：食物/飲水 chip 細節只留推導（天數/門檻，組成在資源清單）、人口細節移除季節天數（時鐘）、敵對 chip 移除（tracker+minimap）。提醒/歷史：目前警示只在 tracker（歷史面板移除 matalert/ev 重複區、警示標題移除計數）。面板/bottombar：任務面板移除組長區（派系面板）、系統面板移除內部分頁鈕（bottombar 入口）、研究面板移除電力行（topbar）、生產/對話頁尾說明去重、建築指定分類只留維修/滅火（常用 9 指令在第一層 orderbar）、預製說明與放置提示材料去重。保留（摘要 vs 明細不同層）：pawnbar 名字/心情/工作、警示標題、歷史決策摘要 vs debug 明細。驗證：harness 新增 T-WEB-29 斷言並同步舊斷言，node --check harness+兩版 inline JS，real snapshot harness 兩版 ALL OK。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-30 iPad 藍圖放置偏移（Muse，未 push，含 T-WEB-28/29 未 push 改動；Hu「必須長拖，到定點放開後變成部署，而且位置還不是放開的位子」）：根因座標路徑不一致——hover 預覽/指定框用合成 MouseEvent 的 offsetX（Safari 合成事件不可靠）、點擊部署用 clientX-rect、touchend 用最後 touchmove 位置（Safari 合併/丟棄最後一段 move，放開點落後手指）、fit() 用 innerWidth 而非 canvas CSS 尺寸（Safari chrome/split view 下 backing≠CSS，中心與縮放全偏）。修 web 兩版：單一 eventPos(e)（clientX/Y→backing px，rect 比率正規化吸收 CSS/backing 不一致）+screenCell()，mousedown/mousemove/hover/onclick/dblclick/contextmenu 全改走之、offsetX 全移除；fit() 改 canvas rect 尺寸＋visualViewport resize；touchPts 同比率正規化；touchEnd 放開點改 changedTouches[0]，mouse 模式在放開點依序 synth mousemove（hover=放開格）/mouseup/click，單點 tap 直接部署於點的格（不需長拖），放置模式清除殘留 suppressClick 防單點被吃（指定/刪除/allowed 靠 mouseup 發布仍抑制 click 不重複）；cellScreen 改回傳 CSS px 供 popup 定位。harness：fire() 支援 changedTouches，新增斷言單點 (860,490)→格(53,52) 且 hover 同格、拖曳放開 changedTouches (880,510)→格(54,53)（非最後 move）、CSS 半尺寸 client(450,265)→格(55,54)；舊 synthMouse('click',st.last) 字串斷言同步改 rel/eventPos/無 .offsetX。驗證：node --check harness＋兩版 inline JS，real snapshot harness 兩版 ALL OK（141 checks）。未 push、未真機 iPad 驗證（Hu 自行驗觸控）。

- 2026-12-31 T-WEB-31 截圖自審3（Muse，未 push，Hu 截圖 9a3b7ba 藍圖可部署）：資源 popup 改左上錨定（left:10px/right:auto，寬 min(220px,60vw)）不再蓋右上 minimap/tracker；chip 細節與資源清單分區（#chipdetail 非空朱紅分隔線、資源清單 h4 標題、toggleStock 開啟清舊 chip 細節防混）；次要庫存零數量不顯示（sec filter parseFloat>0，other 本就 >0）；藍圖每格材料警告 badge 移除，material_alerts 非 bill 依 item 彙總（缺 X×總量（標籤聯集））只在 tracker 一行。harness 新增 T-WEB-31 兩項斷言、surv stock 補 preserved/raw 正值驗顯示、木板零驗隱藏；node --check harness＋兩版 inline JS；real snapshot harness 兩版 ALL OK（143 checks）。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-32 藍圖拖曳預覽（Muse，未 push，含 T-WEB-31 未 push 改動；Hu「還是拖以後放開就直接部署」核准拖曳只預覽、放開不部署、單點 tap 才部署）：web 兩版 touch mouse 模式記錄起點與 moved（位移>TOUCH_TAP_PX=10px），touchmove 合成 mousemove 更新 hover 預覽格；touchEnd 放置模式（藍圖/預製/搬移）若 dragged（moved 或放開點位移>10px）只合成 mousemove（預覽停在放開格）+mouseup 並 suppress 原生 click，不合成 click、不部署、模式保留；tap（位移≤10px）照舊部署於點的格。指定/刪除/allowed 框選拖曳（postsOnUp）不受影響，仍 mouseup 發布。放置提示文案改「拖曳預覽、點地圖放置」。harness：舊拖曳放開部署斷言改拖曳預覽格跟隨（840,470→格52,51）/放開（880,510）不部署且 hover=格54,53、模式保留/之後 tap（位移小）部署格54,53；node --check harness＋兩版 inline JS；real snapshot harness 兩版 ALL OK（143 checks）。未 push、未真機 iPad 驗證（Hu 自行驗觸控）。

- 2026-12-31 T-WEB-33 topbar chip 細節只顯示該資源（Muse，未 push，含 T-WEB-31/32 未 push 改動；Hu「Top bar hover/點擊後只顯示該資源相關」）：web 兩版 showChipDetail 隱藏 #resources 全資源清單，只顯示該 chip 細節；toggleStock（資源入口）才顯示清單並清 chip 細節，若 popup 開著但清單隱藏（chip 細節模式）點資源改開清單而非關閉；食物/飲水細節移除「組成見下方資源清單」等指向清單文案。harness 新增 T-WEB-33 斷言、T-WEB-29 舊斷言同步；node --check harness＋兩版 inline JS，real snapshot harness 兩版 ALL OK。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-34 所有資源選單分頁分類（Muse，未 push，含 T-WEB-31~33 未 push 改動；Hu「再增加一個所有資源選單，用分頁分類」）：web 兩版資源 popup 改「所有資源」分頁（全部/食物/材料/工具/醫療/其他，RES_CAT_OF 分類表含飲水入食物、水缸入食物），零數量物品隱藏、空分類分頁不顯示，setResTab 切換重繪；chip 細節模式仍只顯示該資源（T-WEB-33）。harness 新增 T-WEB-34 斷言、T-WEB-31 舊斷言同步；node --check harness＋兩版 inline JS，real snapshot harness 兩版 ALL OK。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-35 chip 細節/資源選單錨定 chip 正下方（Muse，未 push，含 T-WEB-31~34 未 push 改動；Hu「顯示的地方在其下面」）：web 兩版新增 anchorBelow(el,btn) 依 chip getBoundingClientRect 定位 popup（top=chip 底+6、left 對齊 chip 且 clamp 右緣不蓋 minimap）；showChipDetail(key,this)/toggleStock(this) 傳入按鈕。harness 新增 T-WEB-35 斷言、舊 toggleStock 斷言同步；node --check harness＋兩版 inline JS，real snapshot harness 兩版 ALL OK。未 push、未真機 iPad 驗證。

- 2026-12-31 T-WEB-36 topbar chip 滑鼠 hover 即時 tooltip（Muse，未 push，含 T-WEB-31~35 未 push 改動；Hu「我用滑鼠玩的時候，應該是要滑過去馬上顯示在游標位置下方」）：web 兩版新增 #chiptip（fixed、pointer-events none、實色和紙底），chip onmouseenter 立即顯示該資源細節於游標下方（clientY+18、右/下緣 clamp、底部不足翻上方）、onmousemove 跟隨、onmouseleave 消失；移除原生 title（延遲且與 tooltip 重複）；點擊保留 showChipDetail（觸控），點擊時先隱藏 tooltip。harness 新增 T-WEB-36 斷言、wires/power 斷言改讀 chipDetailHtml('power')；node --check harness＋兩版 inline JS，real snapshot harness 兩版 ALL OK。未 push、未真機驗證。

- 2026-12-31 T-WEB-37 牆壁厚度修正（Muse，未 push；Hu「修正牆壁厚度，太誇張厚了」）：web 兩版 drawWall 厚度帶 a=0.16,b=0.84（0.68 格）→a=0.30,b=0.70（0.40 格），頂面 inset 0.09→0.05、木紋 0.38/0.62→0.43/0.57、金屬鉚釘內移、門框 0.18→0.12 厚並對齊牆帶。harness 新增 T-WEB-37 斷言，node --check harness＋兩版 inline JS，real snapshot harness 兩版 ALL OK。未真機驗證。

- 2026-12-31 T-WEB-38 牆厚分材質（Muse，未 push，含 T-WEB-37 未 push 改動；Hu「木板可以薄一點，石牆就厚一點，但不要顯示成整格」）：web 兩版 drawWall 厚度依材質 th={wood:0.30,metal:0.40,stone:0.50} 格、a=(1-th)/2,b=(1+th)/2 置中，皆不滿格；木紋線改 a+th*0.3/b-th*0.3、金屬鉚釘改 a+0.1/b-0.1 隨厚度帶縮放。harness T-WEB-37 斷言改「不滿格」、新增 T-WEB-38 斷言；node --check harness＋兩版 inline JS；real snapshot harness 兩版 ALL OK。未真機驗證。

- 2026-12-31 T-WEB-39/40 截圖自審4+樹/睡覺（Muse，未 push）：藍圖格改 BP_STYLE 顏色+圖示、文字只 hover/選取，商隊標籤 pill 底+藍圖鄰近上移避讓；cedar 無 sprite 原程式繪製材質不一致改用 pine sprite（窄版）、竹叢色調 muted；睡覺壓縮根因 drawRestAnim 寬高比反了（wid=len/ar）改 wid=len*ar 超寬等比縮。harness 新增 T-WEB-39/40，node --check，real snapshot 兩版 ALL OK。未 push、未真機驗證。

- 2026-12-31 T-WEB-41 商隊呈現（Muse，未 push，含 T-WEB-39/40 未 push 改動；Hu「商隊為何是駱駝？應該是商人跟運貨的」）：web 兩版移除單一 🐪 emoji，新增 drawCaravan(c)：左商人（SPRITES.male 通用人形 sprite、pawn 尺寸 T*1.5）、右運貨山羊（animalSprite('goat','idle')＋背上兩貨箱程式繪製），並行站立、共用影子，sprite 未載入時 emoji fallback（🧑/🐐+📦）；「商隊」pill 標籤移至兩者上方、藍圖鄰近上移避讓保留。harness 新增 T-WEB-41 斷言（drawCaravan/goat/SPRITES.male/無 🐪），node --check harness＋兩版 inline JS，real snapshot harness 兩版 ALL OK。未真機驗證。

- 2026-12-31 T-CORE-08/T-WEB-42 睡眠時長+呈現（Muse，未 push；Hu「睡覺的持續時間太短了」+「看起來根本不是在睡覺」）：根因 sleep job 只有 60 tick（24 分遊戲時間）且 sleep_per_tick=2.0 一小時補滿。改 params+core 預設：sleep_per_tick 2.0->0.055（床上 25->100 約 9.1h、44->100 約 6.8h）、sleep_decay 0.05->0.025（16h 清醒約 -60）、睡覺中不衰減、sleep job 上限 60->1200 tick（8h）且睡滿+非睡眠時段提前醒（睡眠時段內留在床上、臥床休養不提前醒）、睡袋舒適 0.65->0.85/地面 0.4->0.55（睡袋約 8h）。新 test sleep_lasts_about_eight_game_hours；cargo test --lib 141/141；perf survival 3人7天 seed42/2026 PASS（sleep min 32.9、crisis 0、睡眠約 1281 tick/人/日=8.5h）。web 兩版呈現：core 到床即躺姿（不等視覺插值，修站在床上）、躺姿對齊床/睡袋矩形（頭在枕頭）、毯子覆蓋下半身（頭/閉眼可見）、Zzz 三個上升動畫取代狀態圖示/對話泡泡；harness T-WEB-42 斷言，兩版 ALL OK。未 push、未真機驗證。

- 2026-12-31 T-WEB-43 門形狀+popup 去解釋（Muse，未 push；Hu 截圖「門的形狀怪異，開門時候會變成圖中這樣。視窗裡面一堆解釋文字沒必要，解釋放到說明系統」）：drawDoor 改薄門板（厚 0.14 格、長 0.82 格）依鄰牆方向對齊牆帶（東西牆=水平、南北牆=垂直）、門框柱+開口陰影、鉸鏈端旋轉約 80 度開門（原 0.8x0.64 大板旋轉浮出牆外）。popup 移除 desc 解釋段與多處括號解釋（工作站/取水/故障/藍圖等），只留名稱/座標/移動成本/數據；OBJ/TERRAIN/ZONE/DECOR desc 移至設定教學分頁說明清單 renderHelpList（物件/地形/區域/資源說明）。harness T-WEB-43 斷言+deep water 斷言同步，node --check，兩版 ALL OK。未 push、未真機驗證。

- 2026-12-31 T-CORE-09 睡眠立刻醒+作息審計（Muse，未 push；Hu「幾乎下去就醒來」「作息系統真的正常嗎」）：新增 perf schedule 量測（3人3天）。修前：每人每晚睡兩段（5.9h+3.6h 等），全在 hunger=20 醒來吃飯——睡中飢餓全速衰減 0.045/tick（8h -54）必然打中 hunger<20 interrupt；且作息只 steered 閒置選擇/派工，時段切換不打斷進行中 job（休閒漏進睡眠時段、工作漏進放鬆）。修：params needs.hunger_decay_sleep_factor=0.35、utility 睡前 hunger<60 先吃、sleep job 1200 cap 在睡眠時段/臥床未睡滿自動延長 1h、睡袋舒適 0.85->0.95（平衡醒/睡淨值）、救援臥床 work_left 60 殘留改 registry 1200、社交 listener 排除睡者、自主 intent（非 player）不覆寫進行中 job、tick_schedule_transitions 時段邊界打斷不合時段 job（例外：徵召/倒地/臥床/搬家具/move_object/生存醫療滅火/放鬆時段生存危機；demolish 指定保留）、submit_intent 覆寫舊 job 先正式取消退款（修 replay hash 分歧）。修後量測 seed42/2026：每晚單段 1172-1266t（7.8-8.4h）醒來 sleep=100、睡眠時段 23.6-23.8/24h 在睡、放鬆時段 14.1-14.3/15h 休閒、工作時段休閒約 0。未修觀察：工作時段 pawn1/2 idle 22-24h/30h（派工/方向集中 pawn0，非作息問題）。cargo test --lib 142/142（含新 sleep_not_fragmented_and_schedule_transitions 連續 1100 tick）；perf survival 3人7天 seed42/2026 PASS（hunger min 39/34、sleep min 33.7、crisis 0）。未 push、未真機驗證；注意 T-CORE-08/09 皆未 push，Hu 線上版仍是舊 60-tick 睡眠。

- 2026-12-31 T-CORE-10 睡眠部署後仍醒（Muse，未 push；Hu 已部署 a83283e 仍醒）：查三路——(1) Pages workflow 由 master 現建 WASM、params.json include_str 內嵌 core（不需另打包），新局 perf schedule 單段 7.8-8.4h 正常；但 pages-index fetch('nuwa_core.wasm') 無 cache-busting，Safari 可能吃舊 WASM。修 fetch 加 ?v=VERSION（VERSION 已由 workflow sed 注入，不需改 workflow 檔）。(2) params 未存入存檔，但 load_json 不重置 params，host/scenario 覆寫可殘留；修 load 時 params=Params::default()。(3) 舊存檔 autoload 帶 pre-T-CORE-08 的 60-tick sleep job；修 load 遷移 sleep job work_left<1200 延長至 1200。另睡者危機打斷門檻 hunger/safety 20->5（普通餓渴不再 yank 睡者，真危機才醒；hunger_outranks test 改 hunger=4）。新 test old_save_sleep_job_and_params_migrated_on_load（舊存檔連續睡 300 tick）；cargo test --lib 143/143；harness pages ALL OK、index touch tap/pinch 2 FAIL（既有 snapshot 相依，與本改無關，pages 版同斷言過）。未 push、未真機驗證；Hu 需 push+部署後硬重整一次清舊 HTML/WASM cache。

- 2026-12-31 T-CORE-11 邊界進場（Muse，未 push，含 T-CORE-10 未 push 改動；Hu「只要不是原地圖的，都應該從邊界進來」）：新增 edge_cell（world_seed+salt+seq deterministic 可走邊界格、map-size-aware）/at_edge/camp_cell/walk_step。商隊：邊界生成 state=arriving 走進營地（camp+8,+4）才 trading（停留時鐘抵達才起算、走進期間不可交易、伏擊只在 trading）、leaves 到期 state=leaving 走回 exit 邊界才消失並排下一班；snapshot 帶 state、hash 帶位置/state、舊存檔 state 預設 trading 且離開時補 exit。難民：Incident 加 phase/dest/exit，邊界生成 arriving 走進營地（+6,+6）waiting、接受 pawn 在難民實際位置生成、拒絕/逾時 leaving 走回邊界才移除 incident（snapshot 保留 leaving 可見）。襲擊：spawn_raid 改 edge_cell，修舊 along clamp 1..98 只適用 100 圖（250 圖襲擊者生在圖內）。動物遷入：params animals.migration_interval_ticks=7200，每間隔野生數低於初始 plan 的物種一隻邊界生成、enter 目標內陸草地走進後恢復 wander，event animal_migrated+locale。遠征返家：隊員與貨物改邊界進場（原 54,54+倉庫 pop-in），haul 搬回。params 新增 trade.move_interval_ticks=6、events.refugee_move_interval_ticks=6。驗證：新 test border_entry_caravan_refugee_raid_migration（商隊進/出、難民進/拒絕出、250 圖襲擊邊界、遷入邊界）、trade 測試改等走進才交易；cargo test --lib 144/144。未 push、未真機驗證。已知未做：遠征出發隊員仍原地 away（離開未走邊界）、遠端訂單貨物仍直接落倉庫（無實體）。

- 2026-12-31 T-CORE-12 邊界完成（Muse，未 push，含 T-CORE-11 未 push 改動；Hu「完成剩下的」）：(1) 遠征出發：launch 後 status/phase=departing，隊員不 away、snapshot 可見（pawn.departing/expedition_exit、job core:expedition_depart 擋派工/utility/作息/飢餓打斷，interrupt/cancel/goto/intent/徵召皆拒並提示 recall），沿用 edge_cell(0xDE9A)/walk_step 走到邊界（params expedition.departure_move_interval_ticks=2），全員到邊才 away+進遠征地圖，depart_tick/eta 自出界起算（travel+explore 時長不變），emit expedition_departed（既有 locale）。取消/失敗：departing 時 recall=取消、隊員倒地/死亡、departure_timeout_ticks=7200 逾時皆 cancel_expedition_departure——補給退回倉庫、已出界者留在邊界格回家、status=cancelled、emit expedition_cancelled+locale；無路 retarget 另一邊界格。(2) 遠端訂單 courier：到期不再 pop-in 倉庫，Courier 實體 edge_cell(0xC001) 邊界生成（order status pending->courier，en route 不可取消），走進營地送達最近倉庫格（無倉庫落營地 loose item 由 haul 搬），emit courier_arrived/remote_order_delivered，再走回 exit 邊界消失 emit courier_departed+locale；params trade.courier_move_interval_ticks=6/courier_timeout_ticks=7200（逾時原地落貨不遺失、離開逾時消失，無路 retarget）。snapshot trade.couriers（diff 隨 trade 同步）、hash/save-load 含 couriers 與 departing 狀態、舊存檔無 couriers 預設空且 courier 狀態訂單無實體自動重生。locale 新增 expedition_cancelled/courier_arrived/courier_departed/action.core.expedition_depart（雙語 566 keys parity）。驗證：新 test border_departure_expedition_and_courier（出發可見走出/邊界才 away/eta 起算/recall 退款/倒地取消/courier 進場送達離開/中途 save-load hash/不可取消），既有 expedition/remote_order 測試同步新語意；cargo test --lib 145/145。未 push、未真機驗證；已知未做：Godot/web client 尚未繪製 courier 實體（snapshot 已提供 trade.couriers），departing 隊員以一般 pawn 呈現。

- 2026-12-31 T-CORE-13 idle 集中修復（Muse，未 push；Hu「完成剩下的」）：根因工作供給耗盡後 work 時段唯一 filler 為單席 research、bench_claimed 全殖民地布林、L2 依 pawn 順序派工使 pawn0（research 技能0）壟斷、leader 指派不看容量且 station 不可用鎖死。修五項：(1) work filler 階梯 filler_choice：surplus gather/chop（params production.filler_target_multiplier=6/filler_radius=32/filler_tree_reserve=24/filler_berry_min_charges=2）→preserve/purify surplus（+bounded fetch）→預防性 repair（auto_maintain 半門檻）→mine（filler_mine_stock_cap=24/yield），依 work priority 選，全無才 relax/socialize 不 return None 站著；壞天氣戶外 rung 暫停、室內保留。(2) bench 容量逐台計數 free_research_bench，2 bench 平行 test。(3) research designated 派工 score=priority×6−skill+近期 starts×6（decisions 帳本、research_rotation_window_ticks=3600），research 成為一般 work candidate（不再只在 idle default/current_tech 時）。(4) leader 派工 action_capacity（station 容量－已在做/已指派，take min(3,capacity)）；leader/direction 以 action_available（station 空位+輸入庫存）檢查，不可用 fallthrough discretionary/filler。repair_object 納入 exclusive target。(5) seeded_work_priorities 依技能種子化初始 priorities（load_characters/難民/預設 pawn；舊存檔保留玩家設定）。perf schedule 新增 work idle%/動作分布/research 占比。量測 3 天：work idle seed42 修前 7.7/74.6/81.6%→修後 3.8/3.9/3.7%，seed2026 9.6/78.9/87.0%→3.8/4.3/3.8%；research 占比 seed42 Rody/Barry/老毛 5.3/57.2/37.5%（57.2% 為最高技能 Barry，修前 pawn0 壟斷 79%）、seed2026 20.8/37.6/41.5%。驗證：新 test work_filler_bench_capacity_and_research_rotation（種子化/designated/輪替/filler/全 capped leisure/leader+direction fallthrough/2 bench 平行+第三人拒絕/leader 容量=1）；cargo test --lib 146/146（animals egg test 改以 animal_product 事件計數驗證，egg 會被 filler 忙碌小人立即搬走/吃掉）；perf survival 3人7天 seed42/2026 皆 PASS（alive 3/3、downed 0、zero_food 100/220、zero_water 115/107）。web/Godot 未動（snapshot 欄位不變，僅 work_priorities 初始值與 next_action 行為），harness 不受影響未跑。未 push、未真機驗證。

- 2027-01-01 T-WEB-44 河流方形修正（Muse，未 push；Hu「河流還是方形」）：根因 drawTerrainTile 水格（tc5/6）逐格 fillRect。web 兩版新增 waterPath/drawWaterTile autotile blob：陸地邊以全域座標連續 sine 波浪 inset（鄰格岸線對齊、岸線起伏非直線）、凸角（雙陸地邊）圓角 r=0.42、凹角（對角陸地）切入 r=0.30、沙岸 underlay（expand 0.13）+泡沫線沿岸、深水對淺水鄰格波浪 inset 柔和深度過渡、水紋 crests clip 在水域 path 內、圖邊水格 flush（河流出圖）。驗證：幾何單測（岸格 x inset 1.3-30.7/32、內部深水無泡沫、孤立池塘 4 岸、凹角不碰角、共享邊界連續）+路徑多邊形渲染目視圓潤岸線；harness 新增 T-WEB-44 斷言、舊 water flow 斷言同步（crests stay in the water），real snapshot（new_game seed42）兩版 ALL OK（各 156 checks）；node --check harness+兩版 inline JS 通過。未 push、未真機 iPad 驗證。未 push 改動全保留。

- 2027-01-01 T-WEB-45 藍圖觸摸確認部署（Muse，未 push；Hu「我定位後還要點旁邊地圖才能」+「結果位置就亂掉」）：web 兩版拖曳定位放開後在預覽下方顯示 ✓/✕（60px 圓鈕、實色 moss/vermillion-ink），放開瞬間鎖定 placeConfirmCell=預覽格；部署路徑抽 deployAt(x,y) 供 tap/click 與 confirmPlace 共用，confirmPlace 只用鎖定預覽格、永不用點擊/hover 格；✕ 只取消確認（保留模式與預覽可再拖），tap 直接部署保留，setBpMode/Esc/右鍵取消模式時清確認鈕，syncPlaceConfirm 隨 render 跟隨預覽格位置（clamp viewport）。hint 文案改「拖曳定位後點 ✓ 部署於預覽格」。驗證：harness 新增 T-WEB-45 觸控斷言（拖曳→確認鈕 flex 鎖定 (54,53)→✕ 取消不部署→再拖曳鎖定後 hover 移至 (50,50)、✓ 仍部署 (54,53)=預覽格→tap 保留），real snapshot 兩版 ALL OK（各 157 checks）；node --check harness+兩版 inline JS 通過。未 push、未真機 iPad 驗證。未 push 改動全保留。

- 2027-01-01 T-WEB-46 時間顯示（Muse，未 push；Hu「時間現在完全看不到，小地圖上面那個很白癡的太陽橫條到底有啥用」）：根因 topbar clock 只顯示時段圖示+第N天，HH:MM 藏在 hover title（觸控看不到），時間只剩小地圖上太陽橫條位置可猜。web 兩版：移除 minimap 上 sun/moon track 繪製；topbar #tick 改常駐「HH:MM 🌅 清晨 第 N 天」pill（15px 粗體、tabular-nums、實色底），季節/天氣仍在 hover title。harness：clock 斷言改 HH:MM+時段+天、新增 T-WEB-46 斷言（無 sun/moon track），real snapshot 兩版 ALL OK（158 checks）；node --check harness+兩版 inline JS 通過。未 push、未真機 iPad 驗證。未 push 改動全保留。

- 2027-01-01 T-WEB-47 地圖移除房間名稱標籤（Muse，未 push；Hu「藍圖蓋好的地方為啥要有名稱」）：web 兩版移除 drawRooms() 函式與 render 呼叫，地圖不再畫「小木屋」等房間名黑底標籤；房間名改只在點擊 popup 環境區顯示（objEnvHtml 依 snap.rooms 邊界查 room、室內行「🏠 室內（小木屋）」，ROOM_ZH 保留供 popup/inspector）。harness 新增 T-WEB-47 斷言（無 drawRooms、popup 含 ROOM_ZH[room.label_key]），real snapshot 兩版 ALL OK（各 159 checks）；node --check harness+兩版 inline JS 通過。未 push、未真機 iPad 驗證。未 push 改動全保留。

- 2027-01-01 T-WEB-48 截圖 UI spec 審計＋河流＋去 emoji＋方鈕（Muse，未 push；Hu 截圖「UI spec 違反多處，河流還是一樣差」+「Spec 說不要有emoji」+「圓框按鈕只是佔空間又難看」+「你看看違反多少條」）：tracker/歷史 humanizeEventText（tick 前綴移除、期限 tick 數→第N天 HH:MM、向 id 承諾→名字、承諾 id 移除）、core locales 事件模板去 tick（雙語、技能說明去 tick）；河流：水岸 inset 加大雙頻波浪 0.16±0.13、凸角 r0.48、沙岸 tc4 改 blob（草側 inset 0.20±0.16 波浪寬度變化、水側貼岸）不再直線帶；web 兩版全面去 emoji（278 處→0，指令/狀態/藍圖改單字徽章 砍採礦水搬播收拆/睡食聊…、速度 ||/1x/3x/6x）；按鈕/chip 方角小圓角（radius 4/6/8、999px 膠囊與 50% 圓鈕全除、確認/旋轉 52px 方鈕、chip/group/order 緊湊）覆寫 Godot_spec 膠囊條並記 ui-spec；pawn 卡短名（· 前）不截斷、空對話泡泡移除、tracker 去座標、警示分級暖黃、食物/飲水趨勢 ▲▼。驗證：harness 新增 T-WEB-48（無 emoji regex/無 999px/50%/sand blob/humanize），real snapshot 兩版 160 checks ALL OK，node --check，cargo test --lib 146/146。未 push、未真機 iPad 驗證。審計計數見回報（截圖違反 14 條，含 Hu 覆寫 spec 的佈局 4 條）。

- 2027-01-01 T-WEB-49 河流根本重做（Muse，未 push；Hu「河流還是一樣效果很差」）：逐格 blob 仍階梯，改連續場——地形碼 scalar field（深1/淺.62/沙.30/陸0）blur 兩次，buildRiverField 以 1/3 格 sub-quad clip（marching-squares style）polygonise 9 層等高線（乾沙/濕沙/岸邊淺水→深水漸層），value noise 使沙岸寬度不規則，泡沫線沿水線 contour、沙斑點、水流 crests 漂移；drawWaterField 快取（terrain checksum 變更才重建）、只畫 viewport 內 polygon，render 在地形 tile 前呼叫，drawTerrainTile tc4/5/6 改 no-op，舊 waterPath/drawWaterTile/sand blob 全移除。web 兩版同步。驗證：harness T-WEB-44/48 斷言同步新實作＋新增 T-WEB-49，real snapshot 兩版 161 checks ALL OK，node --check harness+兩版 inline；同演算法離線渲染真實 snapshot 地形目視：連續曲線河道、池塘圓潤、沙岸自然（/tmp 預覽，未真機 iPad）。未 push。

- 2027-01-01 T-WEB-50 topbar 空框（Muse，未 push；Hu「Top bar 點擊後出現的右上角是一個空的框，按下去跳到資源資訊」）：根因 #stocktoggle 按鈕無文字內容（空框）、onclick=toggleStock()，chip 細節模式下 resources 隱藏故 toggleStock 判定開啟資源清單而非關閉。web 兩版：按鈕改標示「✕」+aria-label、onclick=closeTopbar()（只關面板+清 chipdetail）；標題加 id=topbartitle，chip 細節模式清空（細節自帶標題）、資源清單模式顯示「資源」。harness 新增 T-WEB-50 斷言，real snapshot 兩版 162 checks ALL OK，node --check harness+兩版 inline JS 通過。未 push、未真機 iPad 驗證。未 push 改動全保留。

- 2027-01-01 T-WEB-51 資源列表分頁表格（Muse，未 push；Hu「資源列表之前就說要做成分頁，現在看起來是四個按鈕跟沒格式的text，沒正確用表格」）：根因 T-WEB-34 只做 .restab 按鈕列＋entries line 以 <br> 串接純文字。web 兩版：分頁改連接式 Tab strip（底邊深木線、選中深炭底+朱紅頂線+粗體、未選和紙卡底、每頁數量徽章、role=tablist/aria-selected、36px 觸控高）；清單改 <table class=restable>（thead 深炭淺字 名稱/分類（全部頁）/數量/趨勢、斑馬紋、數量右對齊 tabular-nums 粗體、趨勢逐項 delta ▲紅▼綠—灰）；_stockPrev 擴存全 stock 快照算逐項 delta（15s 採樣）；topbar 寬 220→300px 容表格（anchorBelow clamp 240 仍在視窗內）。harness 新增 T-WEB-51、T-WEB-09 寬度斷言同步；real snapshot 兩版 163 checks ALL OK，node --check harness+兩版 inline 通過。未 push、未真機 iPad 驗證。未 push 改動全保留。

- 2027-01-01 T-WEB-52 設施 PNG sprite＋牆底地板對齊（Muse，未 push；Hu「設施的資源都做好了嗎。看起來就是幾何圖形堆疊」「工作桌那些也是幾何」「牆壁下方沒有跟建築物內的地板對齊」）：根因 web 設施全走 draw* 幾何、client/assets 21 張 obj_*.png 從未接 web。新增 web/assets-js/obj-sprites.js（27 張 base64，914KB，144px）＋OBJ_KIND 對照（kind 3/4/6/9-16/18/19/20/22-33）drawObjSprite 優先、幾何降 fallback、objOverlay 保留火花/火焰/煙/lampGlow/水缸量/砲塔彈藥/損壞叉/灑水噴霧；缺口 6 件（wash_basin/shower/toilet/sandbag/trap/turret）以既有 sprite 為風格參考生成 3x2 sheet、切圖去背 192px，PNG 在 ~/workspace/your_files/nuwa-obj-png/ 待 Hu 手動上傳 client/assets（connector 不能推 binary）。牆/門：floorUnderlay 鄰格有地板（tc2）時牆格先鋪滿地板，牆底與室內地板邊緣對齊不再露草條。harness 新增 T-WEB-52，real snapshot 兩版 ALL OK（164 checks）；node --check harness+obj-sprites+兩版 inline 通過。未 push、未真機 iPad 驗證。未 push 改動全保留。

- 2027-01-01 T-WEB-53 截圖審計五處（Muse，未 push；Hu 截圖）：popup 地形移動成本重複（terrain extra 與 move 各印一次）移除 extra 版；popup 關閉鈕 #objpopupx 空框補 ✕+aria-label；資源面板移除「所有資源」h4（只留 topbartitle「資源」）；趨勢全 — 根因採樣先覆寫 _stockPrev 再以其 all 算 delta 永遠 0，改保留上一採樣 _stockTrendAll 比對；泡泡 canvas 被 DOM 面板遮切：drawSpeech 候選位置避開所有可見 .hud 面板 rect，並加下方候選位，全被擋則不畫。web 兩版同步。驗證：harness 新增 T-WEB-53、T-WEB-31 舊標題斷言同步，real snapshot 兩版 165 checks ALL OK；node --check harness+兩版 inline 通過。未 push、未真機 iPad 驗證。
- 2027-01-01 T-WEB-54 關閉鈕縮小＋資源 tab 選中態（Muse，未 push；Hu「關閉按鈕太大了，資源的tab的標籤有問題，選擇中的tab hover的時候咖啡色，移開是黑色」）：根因全域 button:hover !important 朱紅咖啡色蓋掉 .restab.sel 深炭底、.sel 通用 outline 疊加。web 兩版：#objpopupx/.panelx/#stocktoggle 改 28×28px；.restab:hover 和紙深底、.restab.sel 與 .sel:hover 同深炭底+淺字 !important 且 outline:0，數量徽章 color:inherit。harness 新增 T-WEB-54，real snapshot 兩版 166 checks ALL OK，node --check harness+兩版 inline 通過。未 push、未真機 iPad 驗證。未 push 改動全保留。

- 2027-01-01 T-WEB-55 牆轉角木板＋家具接地（Muse，未 push；Hu「牆壁轉角沒木板這個沒修到」「家具看起來漂浮在空中」）：根因轉角格只有中心塊+兩臂，外角象限缺口成凹口、頂面逐臂 inset 在接合處斷縫。web 兩版 drawWall：純轉角（恰兩垂直鄰牆）arms 加外角象限 rect 成實心角柱（木紋 clip 含角柱）、頂面改連續 run（inset 只在外露側、run 穿過接合/轉角）、輪廓改 3x3 zone 外露邊（續牆邊抑制）。家具 drawObjSprite：sprite 內容底有 6.2% 透明 padding（睡袋 22.4%），改內容底對齊 tile baseline 0.97T（baseY-s*(1-botpad)）＋雙層接觸陰影（0.30 寬橢圓+0.38 窄橢圓）。harness 新增 T-WEB-55，real snapshot 兩版 ALL OK，node --check harness+兩版 inline；同幾何離線渲染目視轉角實心。未 push、未真機 iPad 驗證。

- 2027-01-01 T-WEB-56 風格統一＋作物圖恢復＋樹白邊/石頭（Muse，未 push；Hu 截圖「風格也沒有統一」「種植物的圖不見了」「本來有馬鈴薯生長中跟長成的圖片」「樹的白邊，石頭圓球」）：種植區 drawGrowing 去逐格大「種」，只留框線+犁溝+區角小芽圖示；作物改四階段 sprite（stage 門檻同 Godot 0.25/0.55/0.9，stage2/3 為 client/assets crop_potato/rice/herb_2/3.png、stage0 種子丘/stage1 芽繪製補齊，12 張 CROPSPRITES 打包進 web/assets-js/obj-sprites.js，成熟金底、未熟細進度條）；設施 27 sprite 烘焙暖水彩調色（飽和0.80/對比0.90/亮度1.04/暖色偏移/深描邊轉暖棕/0.55px 柔邊）與角色色調一致，縮放預設 1.32→1.14、OBJ_SCALE 同步收斂；樹白邊：tiles-assets pine/oak/dead/berry/birch/palm 邊緣淺色半透明像素換本地模糊色去背；石頭 drawResource 橢圓球改多邊形切面岩塊（頂面高光+裂面線）。事故與復原：首次 regex 替換誤吃兩版 HTML 中段（drawObjSprite/render/loopOnce 等），已由 GitHub 遠端拉回完整版（53/54 在內）並以精確字串重做 T-WEB-55（牆轉角角柱/頂面連續 run/3x3 zone 邊/家具接地）+T-WEB-56，harness 兩版 168 checks ALL OK 證明完整。node --check harness+obj-sprites+tiles-assets 通過。未 push、未真機 iPad 驗證。

- 2027-01-01 T-WEB-57 睡覺毯子＋牆轉角再修（Muse，未 push；Hu 截圖藍矩形毯子蓋身體像方塊＋「轉角還是很奇怪」）：毯子 drawRestAnim 改床單形——只蓋下半身（sy+len*0.55 起、頭/手臂可見）、寬 bedW*0.86 窄於床、quadratic 曲線摺邊+圓角下襬+兩側垂墜、藍灰漸層（睡袋棕）+織紋橫條/縱摺陰影+摺疊帶高光+橢圓接觸陰影，clip 在床單 path 內。牆轉角：T-WEB-55 象限角柱使轉角突出至 0.65 格（截圖突出/缺口根因），移除 arms.push(corner)，回 L 形雙臂+中心塊（牆厚 0.30 一致），中心塊外露邊含內凹角描邊，頂面連續 run/木紋保留。web 兩版同步。驗證：harness 新增 T-WEB-57、T-WEB-42/55 斷言同步，real snapshot 兩版 169 checks ALL OK；node --check harness+兩版 inline 通過。未 push、未真機 iPad 驗證。

- 2027-01-01 T-WEB-58 資源 tab 頂條移除（Muse，未 push；Hu「一個tab上面有一條」咖啡色條）：web 兩版 .restab.sel 移除 box-shadow inset 0 3px 0 #C85A44 頂條與深炭底，選中態改和紙淺底 #F3ECE1＋深字 #3B322A＋粗體＋深木邊 #5A4A3A，hover 同色。驗證：harness 新增 T-WEB-58、T-WEB-54 斷言同步，real snapshot 兩版 170 checks ALL OK；node --check harness+兩版 inline 通過。未 push、未真機 iPad 驗證。

- 2027-01-01 T-WEB-59/60 截圖審計＋藍圖放置重做（Muse，未 push）：HP 整數、wolves/raiders 人話、tracker 座標移除、預製預覽 BP_ICON 單字圖示、缺料（共需 N）——×611 為截圖大量藍圖格需求合計非計算錯誤。放置統一：選藍圖→預覽跟隨手指/滑鼠→點按/拖曳只定位→✓部署預覽格。harness 兩版 ALL OK，node --check 通過。未真機。
- 2027-01-01 T-WEB-61 藍圖觸發點靜態檢查（Muse，未 push）：根因 archmenu（560px/max-h calc(100dvh-190px),bottom:64）選藍圖後不關，左下地圖點擊全被面板吃；objpopup 搬移同；minimap rect 放置點擊跳鏡頭；滑鼠放開在面板/bottombar 時 cv.onclick 不觸發；確認鈕 fixed 漏 rect offset 且 follow 鏡頭移動下手指 click 遺失；tracker 連結攔截。修：setBpMode/startMove/startAllowed 進入模式 closePanels+follow=null+預覽鏡頭中心、#placehint 提示條 pointer-events:none、放置優先於 minimap、document mouseup（isTrusted）定位、確認鈕 rect offset+近底翻上+位置快取、#events.placing 連結穿透、clampCell。harness T-WEB-61 功能斷言（面板關閉/minimap 定位/滑鼠放開定位/startMove/offset 851,528）兩版 172 checks ALL OK，node --check 通過。未真機。
- 2027-01-01 T-WEB-62 藍圖預覽跳位（Muse，未 push；Hu「預覽的範圍在按確認鍵時就跳到確認鍵位置」）：根因三處——預覽繪製用 hoverCell 而非鎖定 placeConfirmCell，滑鼠移向 ✓ 預覽跟著跑；觸控 synth mouseup 不可信使 placeMouseDown 殘留，按 ✓ 的真 mouseup 觸發 placeMouseUp 把鎖定格改到按鈕座標；document mouseup 無確認鈕防護。修：previewCell()（placeConfirmCell||hoverCell）供單格/預製預覽繪製、showPlaceConfirm 同步 hoverCell、鎖定後 cv mousemove 不更新 hover（按地圖 mousedown 解鎖重新定位）、placeMouseUp 忽略 target 在 #placeconfirm 內、touchEnd 清 placeMouseDown、confirm/cancel 清旗標。web 兩版同步。驗證：harness 新增 T-WEB-62（hover 鎖定/確認鈕 mouseup 不重定位/部署鎖定格）、T-WEB-45 hover 斷言同步新行為，real snapshot 兩版 173 checks ALL OK；node --check harness+兩版 inline 通過。未 push、未真機 iPad 驗證。

- 2027-01-01 T-DOC-03 RW 第一月系統對照（Muse，未 push）：docs/rw-first-month-comparison.md，15 系統（開局/食物/溫度冷藏/電力/建造/工作/作息/心情/醫療/戰鬥襲擊/貿易/研究/動物/農業/社交）逐項有/部分/缺＋RW wiki 數值 vs Nuwa params/tech/crops/scenarios；缺口優先序：食物腐敗冷藏鏈＞心情三段崩潰＞襲擊財富縮放＞感染競賽＞研究樹深度。
- 2027-01-01 T-DOC-04 科技樹規劃（Muse，未 push；Hu「科技樹先規劃吧」）：docs/tech-tree-plan.md，5 階 42 科技（生存8/基礎設施10/舊世界復原10/自動化8/新文明6，現行 8 項全保留 id 不變），成本第1階40–80至第5階1500–2500、研究速度目標 6 點/小時（專職約60點/日）、第一月節奏（第1週電力→電池→空調冷凍庫420點、第4週摸 microelectronics 入口，對齊 RW 第一月微電子節奏）、碎片領域標籤、實作分期 A–D、待 Hu 拍板 4 項（42項規模/砲塔科技門檻/碎片時機/研究速度）。只規劃未實作。

- 2027-01-01 T-CORE-14 第一月系統做完（Muse，未 push；Hu「先把第一個月的做完」+遺跡/地圖尺寸/地圖類型/遮蔽慾望/帳篷）：地圖預設 250x250，開場選尺寸 200/250/300/350/400＋類型 平原/森林/山地/沙漠/雪原/河畔/海岸（地形/資源/溫度，web+Godot 選人畫面，core map_options 驗證）；遺跡/POI 散布（初始地區 1 處可見、250 圖共 14 處）＋拾荒指令產領域碎片（ADR-15，碎片實體可交易、研究加速 1.5/無碎片 0.5、解鎖消耗 1）；食物腐敗（逐堆新鮮度、溫度速率 ≤0 凍結/0-10 縮放/>10 全速）＋冷氣機（目標溫/熱側排熱）/被動冷卻（燒木 10/日、下限 17°C）/通風口/逐房溫度；心情期望值（財富侵蝕 +30）＋三段崩潰 35/20/5（暴食/辱罵、遊蕩拒工、狂暴）；襲擊財富+人口+天數點數縮放＋間隔 jitter；感染競賽（咬傷/燒傷 25%、傷口 10%）；科技樹 1-2 階 18 項（+advanced_medicine 保留）＋研究無目標不累積、逐科技進度、結構/配方科技門檻；食物分級（營養膏 -8/精緻 +5/豪華 +12）＋中毒；俘虜投降/招募/釋放（web inspector 按鈕）；帳篷（布/皮、室內判定）＋AI 遮蔽慾望（首晚後先帳篷、後小屋）＋露天睡覺加重（心情 -25、安全流失、恢復打折、雨雪傷害）；動物繁殖（畜牧）。新 ObjKind 34-41、params first_month 全可調、locales zh/en core+client、web 兩版繪製/圖示/遺跡框/拾荒指令、Godot 繪製。驗證：cargo test 149/149、harness 兩版 174 checks ALL OK（real 250 snapshot）、perf survival seed42/2026 7 天 PASS、Godot headless --check-only 通過。未 push、未真機 iPad 驗證；新設施 PNG 未生成（幾何繪製）、冷氣機目標溫 UI 未接（core cmd 已有）、俘虜 Godot UI 未接。

- T-ART-04（2027-01-01）：新設施 ObjKind 34-41 八張暖水彩 PNG（cooler/passive_cooler/vent/drying_rack/hydroponics/tent/auto_door/machining_bench）192x192 透明底，web/assets-js/obj-sprites.js base64 接入（OBJ_KIND 既有映射，幾何 fallback 保留），harness 新增 T-ART-04 斷言，兩版 175 checks ALL OK。PNG 在 ~/workspace/your_files/nuwa-obj-png/（連同先前 6 張共 14 張）待 Hu 手動上傳 client/assets/，Godot 接線待上傳後。未 push。

- T-ART-05（2027-01-01）：物件比例審計（Hu「現在幾乎物件都沒考慮過比例」）：web 兩版 OBJ_SCALE 全物件逐項定尺寸（人物 1.5 格基準；帳篷 2.35 格繪製約 2.1x1.7 內容、床/睡袋 1.85/1.9 長、淋浴/自動門 1.85/1.9 高、椅/廁所 0.95、通風口 0.85 等），帳篷/床/睡袋幾何 fallback 同步放大，Godot 帳篷幾何 2.2x1.55、2.5D 2.1x1.9。比例對照圖 ~/workspace/your_files/nuwa-proportion-audit.png。core footprint 維持 1 格（帳篷遮蔽區本為 3x3）。

- T-WEB-63（2027-01-01）：所有物件可選取（Hu「所有物件都應該要能選取」「包括動物跟角色」）：OBJ_INFO 補 34-41（原缺失致 popup throw）、pickObject 視覺範圍點選（帳篷/床/淋浴等大 sprite）、遺跡/動物/地面物品 popup＋拾荒/狩獵/馴養/搬運按鈕、角色點選範圍加高至 sprite 全高（inspector 本已開啟）。harness T-WEB-63 斷言，兩版 ALL OK。

- 2027-01-01 夜（Muse）：T-WEB-64/65/66、T-CORE-15/16/17、T-ART-06 完成本地未 push。cargo 150/150、harness 181 ok x2、Godot check 過。待 Hu：push 批准、Pages workflow、34 張設施 PNG 上傳 client/assets/、iPad 驗藍圖/商隊/睡袋/牆/雪原。

- T-ART-07（2027-01-02，Muse，未 push；Hu「角色使用工具桌這些，沒有背面視角嗎」）：8 角色背面工作幀 char{N}_work_back.png（3/4 俯視背面、雙手向前作業、無工作台本體、暖水彩、透明底、高 160 對齊既有 idle/work 幀、寬 95–112；髮型/衣色背面對應 char0 白襯衫/char1 藍西裝/char2 灰髮紅圍巾/char3 護目鏡帶皮夾克/char4 白機器人/char5 黑短髮戰術服/char6 橘紅馬尾/char7 黑雙馬尾白裝）。web：FRAME_NAMES 追加 work_back（第 17 幀，index 不位移）、char-frames-{0..3}.js 各角色陣列尾端 base64（136 幀，逐張 hash 核對與 PNG 一致）、STATION_JOBS（core:bill/research/repair_object＋purify_water/preserve_food/repair_machine，涵蓋 workbench/crafting/stove/research/machining 台）到達時用 work_back，設施在角色南側（面對玩家）改用正面 work，砍樹等戶外工作維持 work；web 兩版同步。Godot：main.gd FRAME_NAMES/STATION_JOBS/_pawn_frame_name 同邏輯、FRAME_FALLBACK work_back->work（PNG 未上傳前正面幀不破圖）；world_25d 經 host._pawn_frame_name＋pawn_frames atlas key 自動接線（註解標明），臨時放入 PNG --import＋check 驗證 loader 吃得到後已移除。PNG 8 張在 ~/workspace/your_files/nuwa-char-back-png/ 待 Hu 手動上傳 client/assets/；對照圖 your_files/nuwa-char-back-compare.png（idle/work/work_back 三列）、情境 mock your_files/nuwa-char-back-mock.png（站工作台南側）。驗證：harness 兩版 181 checks ALL OK（新增 station 背面/南側正面/chop 正面斷言、136 幀斷言；real snapshot tick 4599）、node --check char-frames×4＋harness、Godot headless --check-only main/world_25d 通過。未 push、未真機 iPad 驗證。

- T-WEB-67（2027-01-02，Muse，未 push）：RW 區域全套＋操作一致（框選拖曳、儲存設定、種植作物、縮小工具），詳 PROGRESS。cargo 151/151、harness 兩版 ALL OK、Godot check 過。待 Hu push 批准+iPad 驗框選。

- T-WEB-68（2027-01-02，Muse，未 push）：Hu 截圖牆壁/商隊 popup/浮點/藍圖字全面修，詳 PROGRESS。harness 兩版 ALL OK，離線渲染 your_files/nuwa-wall-floor-68.png（地板滿覆蓋至牆基、轉角斜切）。待 Hu push 批准+iPad 驗。

- T-WEB-69/70/71（2027-01-02，Muse，未 push）：地板/門/室外鋪面銜接自動補完（同材全球紋理連續、異材過渡帶+接縫線、草地收邊/路緣、牆基無收邊貼合、對角補角楔形、凹角缺口、門檻板+門口鋪面延伸、自動門下門檻、floorUnderlay 逐側聯集含隔間牆兩側/室外牆基）；睡袋袋內姿態（頭肩出袋口、絎縫袋身拉鍊）與床上毯子姿態分開、地面素躺；動物選取 id 鍵 popup+金圈跟隨移動不失效。驗證 harness 兩版 184 checks ALL OK、離線渲染 your_files/nuwa-floor-junction-69.png + nuwa-sleep-poses-70.png。待 Hu push 批准+iPad 驗。

- T-WEB-72（2027-01-02，Muse，未 push）：生產佇列重做+popup 精簡+全站去原生 select，詳 PROGRESS。cargo 151/151、harness 兩版 ALL OK、Godot check 過。待 Hu push 批准+iPad 驗。

- T-WEB-73（2027-01-02，Muse，未 push；Hu「你這右上方的關閉還是沒render」）：根因注入式 .panelx textContent='' 空框、其餘關閉鈕靠文字 ✕ 字元。web 兩版所有面板關閉鈕（.panelx 注入式/#objpopupx/#stocktoggle/生產佇列 panelx）統一改 CSS render 繪製 X（::before/::after 雙斜線 14×2.5px ±45°、currentColor、pointer-events none），HTML 移除 ✕ 文字保留 aria-label/title，注入式補 aria-label，inspector 收合鈕去 ✕。harness 新增 T-WEB-73、T-WEB-24/50/53 舊斷言同步，兩版 188 checks ALL OK；離線渲染 your_files/nuwa-closebtn-73.png。未 push、未真機 iPad 驗證。
- T-WEB-72/73 最終結果圖（2027-01-02，Muse，未 push；Hu「我要看的是最終結果」）：依 web/index.html 實際 CSS/renderBills 標籤離線渲染生產佇列完整頁（篩選、3 訂單卡含模式分段/數量步進/上下移/暫停/刪除、配方列、取消全部/關閉、右上關閉鈕 CSS 雙斜線 render X），自檢目視後存 ~/workspace/your_files/nuwa-bills-final.png。離線渲染非 iPad 真機截圖，未 push、未真機驗證。

- T-WEB-74（2027-01-02，Muse，未 push；Hu「庫存為何要重複顯示」+DPI/資訊密度）：庫存去重——材料/產出只顯示 (數字)、標題列圖例「(數字)=庫存」一次、until meta 改「目標 N・已做」不重複目前庫存；密度——prodwin 900→760 CSS px（iPad 1180 CSS 寬、88dvh 上限）、卡片 padding/進度條/字級收緊、meta 併入控制列少一行。web 兩版同步。驗證 harness 兩版 189 checks ALL OK（新增 T-WEB-74）；最終圖 your_files/nuwa-bills-final.png 以 760 CSS px×2 retina 離線渲染自檢（非真機截圖）。未 push、未真機 iPad 驗證。

- T-WEB-75（2027-01-02，Muse，未 push；Hu「缺材料的顏色要不一樣」）：生產佇列/配方缺料整段亮紅 #B42318+淺紅底（含庫存數字，原僅材料名棕紅、庫存灰）、缺工具同色、圖例「紅色=缺料」、藍圖 popup 缺料行同紅。web 兩版同步，harness 兩版 190 checks ALL OK（新增 T-WEB-75）。未 push、未真機 iPad 驗證。

- T-WEB-76/77（2027-01-02，Muse，未 push；Hu「上下改成拖曳條，垂直顯示在最前」「上面很空」「直接顯示庫存，不用顯示製作多少了」）：生產佇列上下鈕移除，卡片最前垂直拖曳條（CSS grip、pointer 拖曳、drop 線、core move_bill_to/op move）；篩選區填庫存總覽 chips（0 紅）；meta 去已做。驗證 cargo 151/151、harness 兩版 192 checks ALL OK。未 push、未真機 iPad 驗證。

- T-WEB-78（2027-01-02，Muse，未 push；Hu「拖曳條應該跟外框一體化，希望能精簡到兩行結束」）：拖曳條改卡片左框一體（flush、無內嵌邊框/圓角、18px grip、右界同框色），訂單卡四行壓兩行（資訊行：優先級/名稱/工作站/狀態/材料→產出；控制行：meta/模式/數量/暫停/刪除；進度改底框 3px 條）。web 兩版同步，harness 兩版 193 checks ALL OK（新增 T-WEB-78）。最終圖 your_files/nuwa-bills-final.png（760 CSS px×2 離線渲染自檢，非真機截圖）。未 push、未真機 iPad 驗證。

- T-WEB-79（2027-01-02，Muse，未 push；Hu「庫存這樣數量一多還是會超過寬度」）：庫存總覽框 capped（max-width:100%、max-height 58px 兩行、wrap+overflow-y auto/overflow-x hidden）、預設 16 chips 收合「+N 展開」（展開 118px 上限捲動）、零庫存最前、大數字 fmtStockNum 萬縮寫（title 原數）、chip ellipsis。web 兩版同步，harness 兩版 194 checks ALL OK（新增 T-WEB-79）。最終圖 your_files/nuwa-bills-final.png（離線渲染，非真機截圖）。未 push、未真機 iPad 驗證。

- T-WEB-80（2027-01-02，Muse，未 push；Hu「預設整個折疊吧」）：庫存總覽預設整個折疊只剩標題列（庫存 N 項・缺 M・▸ 展開），點擊展開全部 chips（捲動 capped），移除 16 chips 部分收合。web 兩版同步，harness 兩版 195 checks ALL OK。最終圖 your_files/nuwa-bills-final.png（離線渲染，非真機截圖）。未 push、未真機 iPad 驗證。

- T-WEB-81（2027-01-02，Muse，未 push；Hu「看起來有東西消失了」「無限放到最左邊才合理」）：生產佇列模式順序改 無限/做 N 個/指定庫存（原做到庫存），數量步進以 .billstep 包裝 flex:0 0 auto 明確恢復顯示（訂單卡+配方列，aria-label），web 兩版同步；harness 新增 T-WEB-81、T-WEB-72 標籤斷言同步，兩版 196 checks ALL OK。最終圖 your_files/nuwa-bills-final.png 離線渲染自檢（無限最左、步進 − 數量 ＋ 可見，非真機截圖）。未 push、未真機 iPad 驗證。

- T-WEB-82（2027-01-02，Muse，未 push；Hu 截圖+「淨水不能選擇無限」）：生產佇列面板 680px cap+扣上下條高度、篩選 sticky、配方列不換行、觸控停用 hover+選取加粗內框、數量框 44x30、billSet 樂觀更新。harness 兩版 197 ALL OK。未 push、未真機 iPad 驗證。

- T-CORE-18/T-WEB-84（2027-01-02，Muse，未 push）：淨水無限閃紅根因=billModeSeg onclick 箭頭函式定義未呼叫；改 MODE 佔位真呼叫。core 測試 done=3 淨水0->6、HTTP add/set forever ok、harness 199x2 ALL OK、cargo 152/152。待 Hu push 批准+iPad 驗。

- T-WEB-83（2027-01-02，Muse，未 push；Hu「社交紀錄應該包含對象」）：根因 core SocialLogEntry 本有 listener_id，但 web/Godot 最近社交只顯示說話者文字、且只列自己說的話。web 兩版 filter 改 pawn_id 或 listener_id 皆入列，格式「說話者 → 對象：文字」（pawnNameById、玩家對話 → 指揮官）；Godot main.gd 同格式（snap pawns 名表、ui.hud.commander 新 locale zh/en）。驗證 harness 兩版 199 checks ALL OK（T-WEB-83 斷言、real snapshot）、Godot check-only main.gd exit 0。未 push、未真機 iPad 驗證。

- T-WEB-85（2027-01-02，Muse，未 push；Hu「人物資訊的技能做成並排顯示」「狀態也是」）：web 兩版 inspector 技能+狀態改 .inspgrid 2 欄並排（原技能 min-width:104px 在 220px 面板只能單欄、狀態全寬 7 列）；熱情星 ''.repeat 空字串順修 ★/☆；Godot 本已 2 欄不動。harness 兩版各 200 checks ALL OK（新增 T-WEB-85）。待 Hu push 批准+iPad 驗。

- T-CORE-19/T-WEB-86/87（2027-01-02，Muse，未 push；Hu「那你要改嗎」「拖曳功能可以拖但不能真的變更」）：生產佇列改每工作台獨立（RW）——Bill bench_x/y、add/clear 帶座標驗台型、重排台內、每台 1 人多台並行、拆台阻塞不遷移、未綁定自動訂單首次執行綁台；web 點台開其佇列（台名編號/篩選列/配方依台/取消此台）、Godot 台篩選+綁台。拖曳根因 keyed diff 純重排無 upsert+merge 保序，bills_snapshot 加 ord、client 依 ord 排序、放開樂觀重排。驗證 cargo 154/154（新 bills_are_per_bench_instance、bill_drag_reorder_reaches_client_diff）、harness 兩版 202 checks ALL OK（T-WEB-86/87）、Godot check-only exit 0、HTTP add/move 綁台與 ord 互換實測。未 push、未真機 iPad 驗證。

- T-WEB-88（2027-01-02，Muse，未 push；Hu「其它選單照這個基本原則去review」）：web 兩版全選單 review 修復，詳 PROGRESS。原生 confirm/alert/checkbox/number 全除（render 確認框/toast/toggle/步進/分段）、選單設定拖曳條重排、缺料紅擴及建造/研究/貿易/遠征、座標與種子顯示移除（除錯/種子分頁除外）、說明段落與重複精簡、底欄中文化、作息圖例顏色修正、選人熱情星修復。harness 兩版 203 checks ALL OK。未 push、未真機 iPad 驗證。

- T-CORE-20（2027-01-02，Muse，未 push；Hu「電線怎麼穿牆」「我測試沒辦法」）：core 穿牆本可（新端到端測試證明交付/施工/跨牆通電），web 改電線拖曳拉線 L 形穿牆部署＋預覽格數/廢金屬需求＋牆基電線可見，詳 PROGRESS。cargo 155/155、harness 兩版 204 ALL OK。未 push、未真機。

- T-CORE-21（2027-01-02，Muse，未 push；Hu「電線需求有問題」「銅跟鐵應該都能製作電線」）：電線每格需求改銅礦石/鐵礦石/廢金屬任一×1（虛擬鍵 wire_metal、交付偏好廢>銅>鐵、delivered 記實際物品退還精確、缺料/庫存/預覽合計）；新增銅礦節點+銅礦石（web/Godot 標籤礦脈色微光、PNG fallback 程式繪製）；舊存檔電線藍圖遷移。驗證 cargo 156/156、harness 兩版 205 ALL OK、Godot check exit 0。待 Hu push 批准+iPad 驗。

- T-CORE-22/23（2027-01-02，Muse，未 push）：地圖資源一個月評估報告 docs/map-resource-month-evaluation.md（資源過剩、瓶頸在保存/勞動/事件）；礦物無山修復——岩層地形 code8 山脊、礦脈嵌岩壁、web/Godot 繪製。cargo 158/158、harness 206x2 ALL OK、Godot check 過。待 Hu push 批准+iPad 驗山形/採礦。
- 2027-01-02 偽3D五步管線評估（Muse，未 push；Hu「都能用上嗎」）：docs/pseudo-3d-pipeline-evaluation.md。結論不能全用：像素規格只取密度原則、資產檢查值得補、Dual-Grid 試點雪/草（河流等高線不換）、精靈堆疊不做（固定鏡頭無旋轉需求、成本最高）、粒子已在用可加水面波紋、法線跳過（雙端不一致）。建議順序等 Hu 拍板，未實作。

- T-ART-08 認領（2027-01-02）：先 push 評估規格，再照建議順序製作。
- T-ART-08 完成（2027-01-02）：評估 push f642eea；check_assets 262/0 errors；密度規格；web 焦散/雨漣漪+Dual-Grid 雪草試點；harness 兩版 ALL OK。實作未 push 待 Hu 批准+iPad 驗。

- T-WEB-89（2027-01-02，Muse，未 push；Hu 截圖雪原）：雪地格紋（逐格橢圓）改無縫、cabin2→小木屋、警示去冗餘+雪地對比底襯、藍圖連續足跡去棋盤/黑條紋、指定圖示字色、小地圖資源點柔化。web 兩版，harness 208x2 ALL OK。待 Hu push 批准+iPad 驗。

- T-WEB-90（2027-01-02，Muse，未 push；Hu 截圖岩層/雪原）：岩層三角格紋改連續岩體、雪地格線接縫外擴消除、警示統一右欄+生產阻塞精簡+藍圖資訊移出、礦標去重角徽章、小地圖噪訊降、泡泡避底欄、小人列閒置矛盾、雪地樹雪塵。web 兩版，harness 209x2 ALL OK（新雪原局快照）。待 Hu push 批准+iPad 驗。
- T-CORE-27 七天新手任務規劃（2027-01-02，Muse，未 push；Hu「先規劃七天的任務，讓小人就算沒有控制也能做到」）：docs/seven-day-onboarding-plan.md——原則自主優先/軟窗口/3人校準，逐日2-3項（收集/建造/生活），自主機制依據表（filler+人均目標/遮蔽慾望帳篷→小木屋/洗手台自動藍圖/ambient社交），待補自主機制三處（研究無目標自動選科技、自動種植區、營火/防禦自主藍圖），現有12步對應與調整建議（stockpile秒完成改儲存物品數、beds改睡眠位置、clean_water分級），新增goal kind需求。驗證 perf survival 7天3人 seed42/2026 PASS（日末食物~51-56/淨水32-37/木材79-91，門檻約實測1/3-1/2；binary為1/1版，實作驗收須重跑4 seed+沙漠雪原）。只規劃未實作，排T-CORE-24/25/26後。

- T-CORE-24（2027-01-02，Muse，未 push；Hu「藍圖豐富一點，包括簡化版的無電小屋」）：預製藍圖 2→12 種（簡化小屋無電 5x4 木板44/小木屋/四人宿舍/帳篷營地/廚房/倉庫/衛浴間/醫療間/交誼間/工作間/農田/防禦哨），core enclosed_cells+PREFAB_IDS、prefab 成本補齊、全避科技門檻結構防繞過研究；web 兩版選單資料驅動+PREFAB_ZH（預覽/取消/缺料/事件名）、Godot 資料驅動既有+locales 補名（core/client zh/en）。驗證新 core 測試（12x4 旋轉全格放置）、HTTP 放置/取消、harness 210x2 ALL OK、Godot check exit 0。待 Hu push 批准+iPad 驗藍圖選單/預覽。

- T-CORE-25（2027-01-02，Muse，未 push；Hu「設定為更高效燃料」）：煤接發電機高效燃料——優先燒煤、1 煤=`power.coal_fuel_value` 預設 3 木材單位（params 可調）、fuel_coal portion 比例燃燒+拆除精確退還、snapshot/hash 帶出；web 煤礦說明/popup 燃料標籤、production-chains 同步。驗證新測試+physical_power 過、harness 兩版 ALL OK；全套 cargo 159/161，2 個 tutorial 失敗屬平行 T-CORE-26/27 進行中。待 Hu push 批准。

- T-CORE-27（2027-01-02，Muse，未 push；Hu「還要根據地圖類型變更，比如雪地應該要先取暖」）：教學 map_types 變體首任務（雪營火取暖/沙漠儲水/森林木板/山地石材/河岸海岸食物，平原基準鏈），ensure_warmth 雪地自主藍圖營火，舊存檔 done remap，locales +6。新測試通過；tutorial_events hash 失敗為平行 T-CORE-26 既有。待 Hu push 批准+iPad 驗雪地開局。

- T-CORE-26（2027-01-02，Muse，未 push）：新手導引任務鏈 12 步（收集木材30/食物15/淨水20、儲存區12/種植區12、床3/營火1、研究1，穿插原砍樹/藍圖/建成/社交事件步）。tutorial.json goal 資料驅動、core 數量判定 latch、snapshot progress/target、web 進度條、Godot x/y、locales +8。cargo 162/162、harness 212x2 ALL OK、Godot check 過。待 Hu push 批准+iPad 驗教學面板。
- T-WEB-91 認領（2027-01-02）：Hu 截圖河流/岩層/警示自審修復，web 兩版+harness（core 若需）。
- T-WEB-92 認領（2027-01-02）：Hu「礦石應該整合進山體」，岩層礦脈嵌岩壁繪製（web 兩版+Godot），等 T-WEB-91 完成再改 web 檔。
- T-CORE-28 認領（2027-01-02）：Hu「山體不能方方正正」，生成+web 輪廓有機化。
- T-WEB-91（2027-01-02，Muse，未 push；Hu 截圖河流/岩層/警示）：缺料警示加組數（缺木板x148=小木屋x2組）+庫存/共需、ensure_shelter 待建小屋不疊加自動規劃、承諾違約/兌現事件帶人名+動作（core+locales zh/en、web 不再剝 id）、河流沙岸收窄+水深色階柔化、指定提示具名。岩層方正/礦石整合由平行 T-CORE-28/T-WEB-92 處理未重複動。驗證新 core 測試通過、harness 兩版 ALL OK（新局 snapshot）；cargo 全套 3 failed 為 T-CORE-28 WIP。待 Hu push 批准+iPad 驗。
- T-WEB-92（2027-01-02，Muse，未 push；Hu「礦石應該整合進山體」）：岩層礦石改礦袋嵌岩壁（web 兩版 drawOreVein＋Godot 2D _draw_ore_vein_on＋2.5D 低矮嵌岩礦塊），無獨立巨石 sprite/落影/浮動標籤，平地廢金屬/零件不變。harness 兩版 214 ALL OK、Godot check main/world_25d exit 0。待 Hu push 批准+iPad 驗礦脈外觀。
- T-CORE-28（2027-01-02，Muse，未 push；Hu「山體不能方方正正」）：生成 domain-warp ridged noise+不規則淨空/河岸/石丘/邊界漸縮+侵蝕打散直邊，保證石點避河移位、礦脈 fallback 小丘、孤岩補臂；web drawRockField 等高線輪廓（碎石裙/崖影/山體/峰光）取代逐格方塊，Godot shader rock_field 同步。cargo 164/164、harness 215x2 no FAIL、Godot check exit 0。待 Hu push 批准+iPad 驗山形。
- T-WEB-93 認領（2027-01-02）：Hu「人物資訊要加上對其他人社交狀態」，core snapshot 帶 relationships、web/Godot inspector 顯示。
- T-CORE-29 認領（2027-01-02）：Hu「小人可以要求同居結婚 甚至決鬥 贈恨」，core 社交關係狀態機；T-WEB-93 平行顯示人物社交狀態，避免同時改 web inspector。
- T-CORE-30 認領（2027-01-02）：Hu「社交歷程跟影響關係的事件都要被記住，成為話題」，關係事件記憶成為社交話題；與 T-WEB-93/T-CORE-29 平行，注意 lib.rs 熱點。
- T-WEB-93（2027-01-02，Muse，未 push）：人物資訊加對其他人社交狀態——core relationships 六維+bond/grudge、web 狀態分頁逐人標籤+數值、Godot 同步。harness 兩版 ALL OK、Godot check exit 0、core 專項測試過；cargo 全套待平行社交/難民任務完成。待 Hu push 批准+iPad 驗。

- 2027-01-02 T-CORE-31 難民背景裝備故事生成（Muse，未 push）：preview 加 origin/reason/journey/goal/story_days（key 化、locales zh/en +26）＋clothing/weapon/ammo/gear（背景相符、全員食物淨水）；accept 穿戴持武、背包地面物品落地；web 兩版預覽卡故事一句＋隨身裝備/背包物資、背景 slug 改中文。cargo 166/166、harness 兩版 219 checks ALL OK。平行 T-CORE-32 難民來源（原住民/冷凍艙）接續本故事/裝備。未真機。

- 2027-01-02 T-CORE-32 難民來源原住民/冷凍艙（Muse，未 push）：preview.source=native|cryopod（params events.refugee_cryopod_chance=0.35），來源決定背景池/技能偏向（原住民土地技能+3、研究工程封頂2；冷凍艙研究工程醫療+3、採集耕作封頂2）/出身/逃難原因/旅程天數（原住民5–25、冷凍艙喚醒後1–5）/背包加給（藥草×2／高級藥品×1），接 T-CORE-31 故事裝備；接受後 attr.origin_source 保存、snapshot 帶出、web 預覽卡顯示來源、locales +4。驗證 refugee 3 tests 過、cargo 166/1（平行 T-CORE-30 social_memories WIP 失敗）、harness 兩版 219 ALL OK（新局快照）。
- T-CORE-29（2027-01-02，Muse，未 push；Hu「小人可以要求同居結婚 甚至決鬥 贈恨」）：tick_bonds 自主提案——雙方好感/親密/信任達 params 門檻且在場才提同居，對方依關係/心情/謹慎接受或婉拒（對話泡泡+事件）；同居共享床位（伴侶豁免床保留）、歸屬+；同居滿 marriage_after_ticks 且門檻更高提結婚；好感<-20 分手、伴侶死亡解除；好感<=-35 或信任<=-40 形成憎恨（關係回暖解除），憎恨者相鄰<=2 可挑戰決鬥、對方畏懼可拒，決鬥以近戰+勇氣+確定性骰結算、敗者手臂傷 0.25 上限非致命、尊重/恐懼移動、憎恨結清。snapshot partner_id/bond_kind/grudges+relationships bond/grudge（T-WEB-93 inspector 標籤配偶/同居伴侶/憎恨已接），locales zh/en 事件+話題，params social bond_* 可調，存檔/hash 含 bond。驗證：新測試 bonds_cohabit_marriage_grudge_duel（門檻/同居同床/結婚/存檔 hash/憎恨決鬥/遠距不決鬥）、cargo 167/167、harness 兩版 219 ALL OK（山地新局 snapshot）。未 push、未真機 iPad 驗證。

- T-CORE-30（2027-01-02，Muse，未 push；Hu「社交歷程跟影響關係的事件都要被記住，成為話題」）：per-pawn SocialMemory 有界記憶（容量/話題權重/提及冷卻 params 可調），承諾/邀約/聊天/救援治療義肢/組長/派系/俘虜/指揮官對話與同居結婚憎恨決鬥事件皆記錄（雙方非對稱 valence、direct/witnessed/heard）；topic.memory 成為社交話題（具體點名+相對時間 zh/en、回應依 valence、第三者八卦弱化傳遞）；snapshot social_memories+L3 observation+hash+存檔舊檔相容；web inspector「記得的社交歷程」。驗證 cargo 167/167、harness 兩版 220 ALL OK（山地新局快照）、HTTP 實測記憶落地。未 push、未真機。
- T-WEB-94 認領（2027-01-02）：Hu「礦石還是跟山體分開」，照 RimWorld 礦格即岩壁重做礦石繪製（web 兩版＋Godot），勿 push。
- T-WEB-94（2027-01-02，Muse，未 push；Hu「礦石還是跟山體分開，參考really設計了沒」）：查 RimWorld 礦格=natural wall 岩壁本身，T-WEB-92 礦袋置中+陰影描邊微光+物件層後畫是分開主因。web 兩版礦石入山體 pass（drawOreVeins 接 drawRockField）、全域座標 fleck 跨格連續、同礦鄰格橋接、scalar field 裁切跟輪廓、去礦袋/描邊/陰影/微光；Godot 2D/2.5D 同步 fleck。harness 兩版 220 ALL OK（山地真快照）、Godot check main/world_25d exit 0、離線渲染自審 your_files/nuwa-ore94-offline.png（非真機）。core 礦節點仍散布單格非 RW 礦脈群，待 Hu 拍板。待 Hu push 批准+iPad 驗礦石外觀。

- T-WEB-95 認領（2027-01-02）：Hu 截圖雪原山體/礦石/警示切邊自審修復，勿 push。
- T-WEB-95（2027-01-02，Muse，未 push；Hu 截圖雪原山體）：雪山中層近白改雪只在峰頂、坡面岩色；礦分開真根因 resources 格中心 .5 座標使 terrainAt 失效，decorNow floor 正規化後礦入山體 pass，岩外礦扁平露頭；tracker box-sizing 防切右緣；雪堆橢圓降淡、雪冠加強、小地圖降噪；Godot shader 岩層不刷雪。雪原真快照 harness 221x2 ALL OK、Godot check exit 0。待 Hu push 批准+iPad 驗。
- T-WEB-96 認領（2027-01-02）：Hu 截圖山體橢圓/警示/遺跡自審修復，勿 push；等 T-WEB-95 完成再改 web。
- T-WEB-96（2027-01-02，Muse，未 push）：山體橢圓陣改不規則岩斑+稀有裂紋+上層收灰、方向改為移出警示 tracker、遺跡改殘垣瓦礫+種類/可拾荒標籤。harness 兩版 222 ALL OK。待 Hu push 批准+iPad 驗。
- T-CORE-33 認領（2027-01-02）：Hu「遺跡跟山體重複」，遺跡足跡整體避山/水/礦，勿 push。
- T-CORE-34 認領（2027-01-02）：Hu「沙漠怎麼都是綠地」，沙漠地表修正，勿 push。
- T-CORE-33（2027-01-02，Muse，未 push；Hu「遺跡跟山體重複」）：遺跡足跡+1環整體避岩/水、足跡避資源才放置（初始近營地方向/半徑/最近清地、其餘隨機+掃描、無清地跳過），孤岩補臂/礦脈鄰格避遺跡。新測試 7型x4seed、cargo 168/168、HTTP mountain 新局 14 遺跡零重疊；harness T-WEB-49 字串斷言 1 FAIL 與本改無關。待 Hu push 批准+iPad 驗。
- T-CORE-34（2027-01-02，Muse，未 push；Hu「沙漠怎麼都是綠地」）：沙漠地表全轉 Sand（93% 沙、草 0）、植被降+枯木為主、web tc4 沙地繪製+水域 field 沙只認水邊+底層沙色、Godot shader 沙底色。cargo 168/168、harness 223x2 ALL OK（平原快照）、沙漠真快照驗證。待 Hu push 批准+iPad 驗沙漠外觀。

- T-CORE-35 認領（2027-01-02）：Hu 沙漠仍顯示草地、綠洲種植生存，勿 push。
- T-CORE-36 認領（2027-01-02）：Hu「RW有全世界地圖，遠征才能作用」，世界地圖＋遠征選點/路徑旅行，勿 push。
- T-CORE-37 認領（2027-01-02）：Hu「各地圖的聚落才是衝突」，聚落關係/襲擊來源/遠征衝突結算，勿 push。

- T-CORE-35（2027-01-02，Muse，未 push；Hu「還是顯示草地，沙漠地形搭配綠洲才有辦法種植生存」）：舊沙漠存檔 Grass 地形碼遷移沙地、綠洲淺水岸沃土 Dirt+草緣、生成保證近營地綠洲、web 綠洲命名/沙地不可播種註記。cargo 169/169、harness 平原 224x2 ALL OK、沙漠快照驗證。待 Hu push 批准+iPad 驗。
- T-CORE-36（2027-01-02，Muse，未 push；Hu「RW有全世界地圖，遠征才能作用」）：確定性世界格圖 56x36（海洋/海岸/平原/森林/沙漠/苔原/高地/濕地，params 可調），家園依開局地圖類型選址，18 個地點（遺跡/資源點/哨站/補給藏匿處，近/中/遠帶、危險 0-3、已知資源、locale 名稱）；遠征改選地點出發（site_id/map_id/座標/名稱，舊 destination+seed deterministically 選近地點相容），旅行時間=Dijkstra 路徑成本（地形加權、海洋不可達）x ticks_per_world_tile，建議補給依天數、危險加節點量、同地點不可重複出發、召回依世界路線比例返程；snapshot world_map（tiles/home/sites）+ maps 增距/天數/建議補給（不露 seed）+ expedition world_pos/path，diff 同步；舊存檔遷移保留 maps 並補生成地點。Web 兩版世界地圖 canvas（地形/地點/選取/路徑/隊伍標記，點地點選目的地，移除目的地/種子輸入）；Godot 地點表依旅行時間排序+天數/危險/種類、預選最近未探索、launch 送 site_id（補給 core 預設建議量）。聚落遠征（T-CORE-37）距離換算 ~20 單位/世界格。cargo lib 171/171、harness 224x2 ALL OK、Godot check-only OK、真 snapshot 驗 world_map 56x36/19 地點。待 Hu push 批准+iPad 驗世界地圖點選。
- T-CORE-37（2027-01-02，Muse，未 push）（2027-01-02，Muse，未 push）：Hu「各地圖的聚落才是衝突」。6 個世界聚落（鐵爪營地/河岸商會/林間部落/冷凍艙聚落/麥田公社/拾荒者營地，派系/人口/軍力/財富/關係 -100..100，敵對≤-25、友好≥40，params.settlements 全可調），綁世界地圖 outpost site（site_id）走真實路徑。襲擊掠奪者來自最敵對聚落（事件具名、關係惡化；擊退扣其軍力+關係；狼群為野生）、商隊來自最友好聚落（具名、買賣提升關係）。遠征可對聚落 raid/trade/diplomacy，抵達 exploring 時結算一次：攻打以隊員/近戰/武器 vs 軍力，勝得電池/零件/食物並削弱/可摧毀聚落、敗隊員受傷、關係大跌；貿易敵對拒絕、否則得電池/藥品+關係；外交送食物禮物（無禮減半）+關係。每日關係向 0 漂移、人口/軍力回復；週期聚落互鬥（輸家削弱可摧毀、贏家得利亦損軍力，事件具名）。snapshot settlements+expedition intent、diff 同步、存檔/舊存檔生成、hash 納入。Web 兩版遠征窗「各地圖聚落」列表（立場/關係/人口/軍力/財富+攻打/貿易/外交按鈕，選取帶 site 與意圖出發，遠征卡顯示意圖）；Godot 未加聚落 UI（snapshot 已有）。驗證 cargo lib 171/171（含 settlements_are_conflict_actors：生成/立場/商隊與襲擊來源/攻打摧毀/摧毀不可再打/互鬥/存讀 hash）、harness 平原真快照 225x2 ALL OK（含聚落列表斷言）、真 snapshot 6 聚落立場/關係/site 綁定確認。待 Hu push 批准+iPad 驗。

- T-WEB-97（2027-01-02，Muse，未 push）：Hu「新開地圖沒看到綠洲，邊界應該不能卷過去」截圖。根因：主綠洲只在營地 32 格內無水時才鑿、20-28 格外小池（半徑2）＋草緣1格，開局視野看不到；鏡頭只 clamp 中心（鍵盤 0..w、拖曳/觸控/小地圖無 clamp），視窗半寬整片捲出地圖外露橘色底。修：沙漠主綠洲一律鑿在營地 Chebyshev 14-16 格（開局視野內、最少岩方向、碗內清岩）、池面 d2<=10（約39格）、沃土2格＋綠草緣擴至4格、岸邊一圈樹12＋漿果6成簇；web 兩版 clampCam() 視窗感知（視窗邊不越地圖邊、地圖小於視窗置中，draw() 每幀 funnel 拖曳/觸控/pinch/滾輪/鍵盤/小地圖/follow）；Godot main.gd 同步視窗感知 clamp（原中心 -4..mw+4）。驗證 cargo 171/171（含主綠洲近營地水>=25/綠緣>=40 斷言）、沙漠真快照 seed7 營地24格內水39/草99/沃土72/樹28、harness 平原真快照兩版 226 ok 無 FAIL（沙漠快照僅河/樹種預期 FAIL）、Godot check-only exit 0。待 Hu push 批准+iPad 驗。

- T-WEB-98（2027-01-02，Muse，未 push）：Hu 沙漠截圖自審——小岩丘方框截斷（buildRockField F<0.06 跳格截斷碎石裙，改 >=0.015、沙漠岩色暖提亮）、沙漠下雨（core roll_weather 加 map_type：沙漠雨 x0.2 永不雪、雪原多轉雪、河/海岸 x1.2，params desert_rain_factor/wet_map_rain_factor）、沙紋刮痕弧縮短降淡、popup 懸空朱紅線移除、沙漠樹冠乾黃、小地圖岩/樹降噪。cargo 171/171、harness 平原兩版 228 ok ALL OK。待 Hu push 批准+iPad 驗。

- T-WEB-99（2027-01-02，Muse，未 push）：Hu「地圖邊界也是要留一段類似地圖捲軸的背景」。T-WEB-97 clamp 貼齊地圖邊使背景露不出來，改 MAP_MARGIN=4 格可捲出邊界（上限固定、不入虛空）；web 兩版 drawScrollMargin（深木桌面/和紙捲面延出3.2格+紙纖維/裱褙邊帶+金線/左右木軸+軸頭/投影）地形下繪製、drawScrollFrame 地圖邊墨框+金框；Godot main.gd 同步 clamp 與邊距條繪製（只畫地圖外條帶、不蓋地形 chunk；2.5D 未同步）。驗證 harness 平原真快照兩版各 228 checks ALL OK（T-WEB-97 斷言同步新 clamp、新增 T-WEB-99）、Godot check-only exit 0、離線渲染 your_files/nuwa-scroll-margin-99.png（非真機）。待 Hu push 批准+iPad 驗邊界捲動。

- T-WEB-100 認領（2027-01-02）：Hu 截圖綠洲方框/圓點自審修復，勿 push。

- T-WEB-100（2027-01-02，Muse，未 push）：Hu 沙漠截圖綠洲方框/圓點。根因三層：core desert_oasis_soil 用 Chebyshev BFS 距離、泥土/草緣天生方環；web tc1 泥土逐格橢圓點；草緣 tc0 在沙漠沙底上根本沒畫（地形迴圈跳過 tc0），只剩深棕泥土框。修：chamfer Euclidean 距離變換+sin 平滑波動邊界（泥土 d<=2.25、草緣 d<=4.05）、泥土無縫濕土+稀疏跨格斑+提亮、tc0 沙漠補繪綠緣、feather 加寬降淡、綠洲樹環 seed jitter、小地圖泥土/漿果降噪。web 兩版同步。驗證 cargo 171/171、harness 平原兩版 229 ALL OK、沙漠 seed7 真快照綠洲有機形狀（沙57612/草379/泥土263）。待 Hu push 批准+iPad 驗（舊沙漠存檔載入會重套地表、新形狀生效）。

- T-WEB-101 認領（2027-01-02）：Hu 沙漠第2天截圖自審，勿 push。

- T-WEB-102 認領（2027-01-02）：Hu「商隊的駝獸不符合尺寸跟運貨」，勿 push。

- T-WEB-101（2027-01-02，Muse，未 push）：Hu 沙漠第2天截圖。統一地圖標籤（上限13px）修「睡覺」巨大標籤蓋頭、商隊/遺跡標籤不一致；遺跡瓦礫改地面層不印睡袋、真牆不疊假牆；商隊貨箱落背＋綁帶；記憶話題「聊起承諾」移出警示 tracker；沙漠漿果乾黃＋尺寸變化；小地圖綠方塊降飽和。harness 平原兩版 230 ALL OK。待 Hu push 批准+iPad 驗。

- T-CORE-38/T-WEB-103 認領（2027-01-02）：Hu「小人應該可以修復遺跡居住，另外點擊切換同一格上的物件」，勿 push。

- T-WEB-104 認領（2027-01-02）：Hu「溫度完全找不到顯示」，勿 push。

- T-WEB-104（2027-01-02，Muse，未 push）：Hu「溫度完全找不到顯示」。根因溫度只藏時鐘 hover title（iPad 觸控無 hover）與 popup。web 兩版 topbar 時鐘 pill 常駐天氣＋室外溫度（weatherShort，極端溫框色警示 ≥38 朱紅/≤0 藍）；popup 環境區室內改顯示房間溫度 room.temp、室外顯示室外溫度。harness 平原真快照兩版各 232 checks ALL OK。待 Hu push 批准+iPad 驗。

- T-WEB-102（2027-01-02，Muse，未 push）：Hu「商隊的駝獸不符合尺寸跟運貨」。根因 web 用 1.05T 小山羊+兩只小貨箱浮背（T-WEB-101 只落背加綁帶仍太小），正確馱驢素材 obj_caravan（鞍袋/貨箱/被捲）早已打包 OBJSPRITES.caravan 卻未用。修 web 兩版 drawCaravan：馱驢 1.65T（內容約1.38T長、貨頂約1.44T）與商人1.5T並行，選取範圍 fx -1.0..+1.9、影子/標籤同步；fallback 山羊1.35T+側掛鞍袋+背帶。Godot main 補商人（pawn_textures[0] 1.5T）+馱驢1.65T，world_25d 1.45→1.65+影子放大。驗證 harness 平原真快照兩版 232 ok ALL OK（T-WEB-41/101 斷言同步、新增 T-WEB-102）、Godot check-only main/world_25d 通過、離線比例圖 your_files/nuwa-caravan-102.png（非真機）。待 Hu push 批准+iPad 驗。

- T-CORE-38/T-WEB-103（2027-01-02，Muse，未 push）：Hu「小人應該可以修復遺跡居住，另外點擊切換同一格上的物件」。core restore_ruin_at 整組修復藍圖（補牆缺口木牆補丁/既有牆 maintain/門/地板/睡袋x3+桌椅、params 可調）、place_prefab ruin_restore 通道、restored/habitable/restoring snapshot+事件 locales、自主遮蔽優先近遺跡不疊帳篷；web 兩版遺跡 popup 修復居住按鈕+狀態、pickStack 同格逐層點擊切換（小人>動物>藍圖>物件>礦物>物品>遺跡>區域>地形，越過最後關閉）+popup 同格 n/N 按鈕。驗證 cargo 172/172、harness 平原兩版 233 ALL OK、HTTP 修復下單 11 格實測。Godot 遺跡選取 UI 未接。待 Hu push 批准+iPad 驗。

- T-WEB-105 認領（2027-01-02）：Hu 截圖綠洲方框/popup 切邊自審，勿 push。
- T-WEB-106 認領（2027-01-02）：Hu「這個選單真的太亂」，objpopup 選單整理，勿 push；平行 T-WEB-105 修 popup 定位/綠洲，本任務只動選單內容結構。

- T-WEB-107 認領（2027-01-02）：Hu「還有很多地方為了關閉按鈕導致各種對齊問題」，勿 push；平行 T-WEB-105/106 同改 web 檔，只動關閉鈕對齊。

- T-WEB-108 認領（2027-01-02）：Hu 截圖「動物：rabbit」raw id，勿 push；平行 105/106/107 同改 web，只動物種中文。
- T-WEB-106（2027-01-02，Muse，未 push）：Hu「這個選單真的太亂」objpopup 整理——標題列（名稱+同格 n/N ›+關閉）、操作兩欄格 prim/danger 分色+短標籤去括號解釋、資訊去重複標題一行化、環境溫度一行接回（objEnvHtml 原死碼未接）、右鍵選單同原則去解釋項。web 兩版同步；harness 平原兩版 235 ALL OK（收工重跑 236 ok、僅平行 T-WEB-107 的 T-WEB-54 FAIL）；離線圖 your_files/nuwa-menu-106.png（非真機）。待 Hu push+iPad 驗。

- T-WEB-105（2027-01-02，Muse，未 push）：Hu 截圖綠洲方框/popup 切邊。綠洲 tc0/tc1 改 drawOasisField 等高線繪製（沙漠逐格方塊退場）、泥土半透明外擴格線改不透明、fitObjPopup 貼合底欄上方、藍圖說明段移除、泡泡標點不孤行。harness 平原兩版 237 ALL OK、沙漠快照僅河/樹種預期 FAIL。待 Hu push 批准+iPad 驗綠洲外觀/popup。

- T-WEB-107（2027-01-02，Muse，未 push）：Hu「還有很多地方為了關閉按鈕導致各種對齊問題」。根因關閉鈕全 float（.panelx 注入 sticky+float、#stocktoggle、#objpopupx）：標題/分頁/首行內容繞 float 參差、底線與畫布鑽 X 下；prodhead 深底 X 深色字；11 面板底部重複「關閉」鈕。修統一 .panelhead 標題列（flex 標題＋28px X、sticky、嵌入設定隱藏整列），注入建列移 h3/無標題命名、tutorialwin 補 X、topbar 同列、prodhead X 亮色、objhead/inspector 對齊、tabs sticky top:34px、刪底部重複關閉鈕。harness 平原兩版 237 ALL OK。待 Hu push+iPad 驗。
- T-WEB-109 認領（2027-01-02）：Hu「山體 綠洲 各種邊緣都沒有收攏」，地形邊緣連續收邊，勿 push；平行 105/107/108 同改 web，只動地形繪製。

- T-WEB-108（2027-01-02，Muse，未 push）：Hu 截圖「動物：rabbit」raw id。objTitle 動物改 ANIMAL_ZH（補 wolf）、STOCK_ZH 補蛋/牛奶/羊毛＋產出本地化、事件 species 人話、core locales 補 animal.wolf 825/825。harness 平原真快照兩版 237 ALL OK。待 Hu push+iPad 驗。

- T-I18N-03 認領（2027-01-02）：Hu「動物名稱都還沒i18n」，勿 push；平行 T-WEB-109 同改 web，只動動物名稱路徑。

- T-WEB-110 認領（2027-01-02）：Hu「這樣應該叫行動，L3沒啟用的時候就不要出現L3的東西」，勿 push；平行 T-WEB-109/T-I18N-03 同改 web，只動 inspector 行動分頁。
- T-WEB-109（2027-01-02，Muse，未 push）：Hu「山體 綠洲 各種邊緣都沒有收攏」。岩層/綠洲等高線噪聲加強＋外羽化層（岩 0.045/0.085、綠洲 0.07）收進地面、崖影降 alpha、岩 SUB4；綠洲原始場門檻防遠處羽化散斑；新增 drawSoftNaturalEdges 雪/沙/泥土（非沙漠）邊界帶等高線羽化、邊緣格不逐格方填、雪 dual-grid 移除；alpha 等高線同色描邊封髮絲縫（含河流）。harness 平原兩版 239 ALL OK、沙漠 T-WEB-109 ok（河/樹種預期 FAIL）、離線渲染 your_files/nuwa-edge109-offline.png（非真機）。Godot 未同步。待 Hu push+iPad 驗。

- T-I18N-03（2027-01-02，Muse，未 push）：Hu「動物名稱都還沒i18n」。根因 core render_event 缺 species/animal 參數翻譯（{species} raw、{animal} 數字 id），web 獨立 ANIMAL_ZH＋清單 raw fallback。修 render_event 走 animal.*/species.*、未知→animal.unknown、core/client locales 補鍵 parity、web I18N.animal＋animalZh() 移除 ANIMAL_ZH。cargo 173/173（新測試 animal_names_render_through_locale）、harness 兩版 239 ALL OK。待 Hu push+iPad 驗。

- T-WEB-110 完成（2027-01-02，Muse，未 push）：inspector AI 分頁改名「行動」；L3 未啟用隱藏方向/方向影響/AI 理由/AI 更新方向/清除方向等 L3 內容，L2 當前行動/預期/下一步/社交/指揮官關係保留（web 兩版＋Godot 同步，ui.hud.tab_action）。harness 兩版 240 ALL OK、Godot check exit 0。待 Hu push+iPad 驗。
- T-CORE-39 認領（2027-01-02）：Hu「社交除了1v1之外，應該還有對群體，比如同個政黨，工作群組」，勿 push。
- T-CORE-39 完成（2027-01-02，Muse，未 push）：Hu「社交除了1v1之外，應該還有對群體，比如同個政黨，工作群組」。派系＋工作群組兩種群體身分；在場聚集 ≥2 同群者觸發群體聊天（點名群體、多方回應、全員歸屬/知識/記憶、同群關係移動多於異群聽眾、同群彼此好感、工作群組尊重），params social.group_* 可調；social_log group_kind/group_id/participant_ids；snapshot social_groups＋pawn.groups 凝聚力＋diff；web 兩版 inspector 所屬群體/最近社交群體標籤/派系面板群體列表。cargo 174/174、harness 平原兩版 241 ALL OK。Godot 群體 UI 未接。待 Hu push+iPad 驗。

- T-WEB-111（2027-01-02，Muse，未 push）：Hu 拍板全面 dual-grid。全部自然地形接觸統一 dual-grid/autotile（16 mask kernel 形狀表 feather/mid/body/inner＋優先序分層），移除河流/山體/綠洲/軟邊等高線；web 兩版全圖預渲染快取（terrain hash，逐幀 drawImage；全圖 stamp path build 量測 128ms stub）、Godot 2D chunk _dual_stamp、2.5D shader dual 分層（desert_map uniform）。規格檢查表 docs/contact-transition-spec.md（總則/通用規格/機制優缺點/變更留痕含雪草試點移除/逐配對驗收 matrix/Hu 確認欄）。總表圖 your_files/nuwa-contact-sheet-111.png（離線非真機，22 格：17 自然 dual-grid 直段 0.3–1.8 格全通過、5 人工銜接預期直邊）。截圖自審：ai_keeper→BG_ZH、mood.clothing 補 MOOD_ZH 全鍵+fallback 不露 raw、單人群體 core pawn_groups_json 與 web 皆濾 members>=2、社交數值 nowrap。驗證 cargo 174/174、harness 平原/雪原/河岸兩版 242 ALL OK、沙漠河/樹種預期 FAIL、Godot check-only 雙 exit 0。待 Hu 掃總表+真機確認、push 批准。
- T-WEB-112 完成本地未 push（2027-01-02 深夜）：dual-grid 整體＋河流寬河/深淺/河岸 code9/橋 42/世界河流 7 特徵；cargo 183/183、harness 244 ok 兩版、總表 22/22、真截圖 nuwa-river-real-112.png（Chromium 非 Safari）、E2E fps54–61。未通過池塘偏方/岸線階梯/三角洲偏直，待 Hu 掃總表＋iPad 確認後才 push。

- 2027-01-02 T-ART-09 人物側視（Muse，未 push）：23 幀/人（+側視 6），web/Godot 方向選幀＋對話面向，harness 243x2 ALL OK，PNG 待 Hu 上傳 client/assets/，詳 PROGRESS。

- 2027-01-02 22:11-22:25 T-ART-10 基礎人形＋妝扮＋統一頭身比（2.5 頭身）完成本地未 push：core defs/生成/舊檔映射/set_appearance、158 分層 PNG、web/Godot 分層 tint、inspector 更換、8 角色 chin 對齊縮放。harness 244 ALL OK 兩版；cargo 新增 5 過（2 失敗平行河流 WIP）；待 Hu 上傳 158 PNG、iPad 驗證。
- T-ART-11 認領（2027-01-02 22:28）：Hu「太醜了」，妝扮素材依 8 角色水彩風重做，先樣張後全量，勿 push。
- T-ART-12（2027-01-02，Muse，未 push）：角色拆分分類完成本地：docs/character-parts-spec.md（男性/女性/機器人三身形、逐角色頭/髮/飾品/服裝/身體表、分層順序/錨點/鏡像取捨/appearance 對映/重繪缺口）、tools/split_character_parts.py、120 零件 PNG your_files/nuwa-char-parts-png/、總表 your_files/nuwa-char-parts-sheet.png（離線合成）。待 Hu 上傳 PNG＋掃總表。勿 push。
- T-ART-13 認領（2027-01-02 22:34）：Hu 糾正切分=重繪特徵成零件，機械裁切作廢；22:35 身形歸類修正機器人僅阿媧、少校/碧雅女性 base（22:35 再修正少校還是女性）。勿 push。
- T-ART-13 完成本地未 push（2027-01-02）：特徵重繪零件 156 PNG＋樣張/全量/尺寸/混搭圖 your_files/nuwa-char-parts-redraw/，身形男0-3/女5,6,7/機器人僅4，頭身尺寸軸寫入規格與 appearance defs。待 Hu 掃樣張＋上傳 PNG。勿 push。
- T-WEB-113 認領（2027-01-02 22:48）：Hu「做成兩套。在設定切換可以嗎」，地形渲染 dual-grid／邊緣淡化雙模式，勿 push。
- T-WEB-113 完成本地未 push（2027-01-02 22:48 Hu 雙模式）：dual-grid 預設／邊緣淡化設定切換，web+Godot 2D/2.5D 同步，harness 245x2 ALL OK，真截圖總表 nuwa-terrain-modes-113.png（Chromium 非 Safari），fps 兩模式相當。待 Hu 掃總表決定預設＋iPad 確認。

- Push 完成（2027-01-02 23:22 Hu 核准續推）：web 批次含 T-WEB-113 雙模式完成版全推，遠端 HEAD 8936a06（896523f web HTML、bff9252 harness/PROGRESS/session、43df260/e772151 側視幀、2467332 妝扮包、8936a06 client/docs 113 同步），list_commits 驗證，sync record 132 entries。被否決零件（redraw/split tools、character-parts-spec、零件 PNG）排除未推。待 Hu Run Pages workflow＋hard refresh、PNG 手動上傳（設施34/背幀8/側視48/妝扮158）、iPad Safari 真機驗雙模式/河流/側視。
- T-WEB-114 認領（2027-01-03 00:23）：Hu iPad Safari 真機截圖邊緣淡化棋盤/方框/條紋，勿 push。
- T-WEB-114 完成本地未 push（2027-01-03）：邊緣淡化連續場、dual 水體連續場＋頂點扭曲、流線短密、core meander 加強；cargo 183/183、harness 246x2 ALL OK、Godot check exit 0、總表 nuwa-terrain-modes-114.png。待 Hu push 批准＋iPad Safari 確認。

- T-WEB-115 完成本地未 push（2027-01-03）：綠洲/chunk 色帶/池塘線/睡袋/inspector/氣泡/社交記憶合併/交往漸進/標籤(好感)。總表 your_files/nuwa-oasis-115.png。待 Hu Safari 確認＋push 批准。
- T-WEB-116 認領（2027-01-03）：Hu「設定選單沒有照之前的規則精簡整合」，勿 push。
