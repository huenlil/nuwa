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
