# 地形接觸面規格檢查表（Contact Transition Spec）

> 這是**規格檢查表**，不是現況表：每種接觸面先有規格與驗收標準，
> 再對照檢查。新增地形／表面必須先在本表登記接觸配對，才准上。
> 規則：**harness 斷言通過 ≠ 視覺通過**；沒有總表圖逐格證據自審，
> 不得標完成；**Hu 真機確認才算完成**。

## 總則（Hu 2027-01-02 拍板）

凡兩種表面相鄰，接觸面必須有過渡呈現，畫在實際接觸邊界上；
不准逐格階梯、直邊截斷、方框。

1. 自然×自然（沙/草/沃土/雪/泥/岩）：曲線收攏＋沿邊界過渡帶，邊界不跟格線。
2. 水×岸：岸線曲線＋濕岸/泡沫過渡、深淺漸層。
3. 山體×地面：碎石裙/崖影即接觸過渡，外輪廓曲線，礦色不越出輪廓。
4. 人工×自然（地板/道路/牆接地面）：人工側維持直邊，接觸處收邊補完，
   地面過渡不侵入室內，牆基齊地板、門檻連通。
5. 人工×人工：直線銜接自動補完（牆角斜接、室內地板滿覆、門）。
6. 物件/角色/動物×地面：底座對齊＋接觸陰影，不漂浮。
7. 例外：區域/藍圖是操作範圍維持方格（不覆蓋物件）；小地圖像素概覽只降噪。

### 通用規格（自然接觸）

| 項目 | 規格 |
|---|---|
| 過渡帶寬 | 0.35–0.6 格（feather→body 兩段 alpha 以上） |
| 邊界 | 不跟格線；形狀由接觸雙方共同決定 |
| 直邊段 | 水平/垂直連續直邊 ≤ 2 格（自動偵測，見檢查方式） |
| 顏色 | 雙向混合（feather 色介於雙方之間），不得單側硬切 |
| 圖案 | 禁止逐格圖案（逐格橢圓/圓點/三角陣列） |
| 覆蓋順序 | 過渡層不得被逐格填色蓋過（T-WEB-111 根因） |

## 機制決策與優缺點評估

Hu 2027-01-02 21:36 拍板：**全面 dual-grid**（推翻混合建議；
河流/水岸、山體/礦、綠洲、沙/草/沃土/雪/泥全部統一，
牆/地板/門人工銜接維持補完並列入複驗）。
理由：Hu 先前提供的 Bilibili 偽 3D 五步案例中 dual-grid
（16 格/5 形狀）做得很好，是傳統遊戲既有機制；
逐地形自製等高線反覆修了近十次仍方框（T-WEB-89/90/95/96/
98/100/105/109），且評估只建議雪地試點、未攤開優缺點。

| 面向 | dual-grid/autotile | 等高線 scalar-field | 逐格填色 |
|---|---|---|---|
| 統一性 | 一套 16 形狀表管全部配對 | 每地形一支 field 函式，參數各異 | 每地形一支 tile 畫法 |
| 可測試性 | 16 case 窮舉，形狀表可單元驗 | 門檻/噪聲連續參數，難窮舉 | 只能看截圖 |
| 新增地形成本 | 優先序＋顏色一列 | 新 field＋圖層＋調參 | 新 tile 畫法＋邊緣特例 |
| 雙端一致性 | 同 kernel/形狀表 web/Godot 2D/shader 三處同公式 | 三處各寫一份模糊+噪聲，易漂移 | 三處各寫一份 |
| 曲線品質 | 圓角 scallop，傳統感；長直岸呈波浪收邊 | 最平滑有機，但直排邊易讀作直切 | 階梯方框（不合格） |
| 素材需求 | 程序生成形狀，零素材 | 零素材 | 零素材（但不合格） |
| 效能 | 預渲染快取一次，逐幀一張圖；只算邊界帶 | 每 field 全圖 polygonise 快取，份數隨地形增加 | 最便宜 |
| 反覆修補成本 | 改形狀表一處全配對生效 | 改一地形不保證其他配對（已發生多次） | 每次截圖修一處 |

### 機制變更留痕

| 日期 | 變更 |
|---|---|
| 2027-01-02 | Dual-Grid 評估（`docs/pseudo-3d-pipeline-evaluation.md`）：只建議雪/草試點 |
| 2027-01-02 | 雪/草 dual-grid 試點實作（T-ART-08） |
| 2027-01-02 | 試點被 T-WEB-109 等高線取代移除（未在檢查表留痕，Hu 21:35 追問） |
| 2027-01-02 | T-WEB-105/109 等高線部署後綠洲外緣仍方框。根因：沙漠沙地逐格不透明填色在等高線之後繪製，把過渡帶蓋回格線（core 綠洲形狀本身有機，真快照 ASCII 證明） |
| 2027-01-02 | Hu 拍板全面 dual-grid（T-WEB-111）：全部自然接觸統一，移除河流/山體/綠洲/軟邊等高線函式 |
| 2027-01-02 | T-WEB-113 地形渲染雙模式（Hu 22:48「做成兩套。在設定切換可以嗎」）：dual-grid（預設）／邊緣淡化 RW 式（格子地形＋鄰色 alpha 漸層、水體連續深淺場、岩壁層理＋山腳碎石淡化）設定切換，同 core 資料只換客戶端渲染、持久化、即時生效、chunk 快取兩模式分開；web 兩版＋Godot 2D＋2.5D shader 同步。預設維持 dual-grid，待 Hu 看總表決定 |
| 2027-01-03 | T-WEB-114 雙模式真機修正（Hu 00:23 iPad Safari「邊緣淡化的問題一覽無遺」＋00:24「Dual grid 也是不少問題，那些線狀物是啥」）：邊緣淡化根因逐格實填＋矩形漸層條（角落方截、重疊堆方形亮斑、泥/草交替棋盤、岩紋固定列水平條紋）→每地形層改連續場（格心指示、雙線性 smoothstep、value-noise 扭曲、等高線 feather/body/inner），岩紋改 hash 斜紋、跨格色斑；dual-grid 水體 mask 形狀深水矩形/池塘拼圖→水體改連續深淺場（雙模式共用 stampWaterField），陸地邊界頂點絕對座標噪聲扭曲破拼圖形，流線長白刮痕→短而密淡色沿切線短劃；core 河道 meander 波長 140/57→70/30 格、振幅加大、營地緯度錨定保取水、寬度變化加大、深水邊加 wobble（ford 保持精確淺灘）。web 兩版＋Godot 2D＋2.5D shader 同步，預設仍 dual-grid |
| 2027-01-03 | T-WEB-115 綠洲/chunk 色帶（Hu 00:56/00:57 Safari 兩模式截圖）：垂直色帶根因水深場把沙地 code 4 當深度 0.16（>濕岸帶門檻 0.14），含水 chunk 整欄沙地被半透明棕覆蓋、鄰 chunk 無水不覆蓋→chunk 欄色帶（兩模式共用 stampWaterField，Godot 2D/shader 同 bug 一併修）；池塘水平線根因 contour run-merge 分數列高抗鋸齒縫→整數像素 snap；綠洲多葉有機池塘＋土壤環多頻 wobble；沙斑 2 格晶格雲→3 格低 alpha 去重複 |
| 2027-01-02 | T-WEB-112 河流修正（Hu 看總表「河流還要修正」＋RW River Confluence/本地河流參照，學設計不抄素材）：水體 dual-grid 形狀表擴充窄 feather 門檻集（codes 5/6，inner 深色提前），顏色改深藍灰階；core 河道加寬（river 圖水面 8–12 格）、支流匯流/沙洲島/三角洲/源頭/冰川/峽谷做成世界格河流特徵屬性驅動本地與遠征地形生成；新增河岸地形（code 9，肥力 140%、移速 76%）與橋樑（ObjKind 42，跨深水） |

## 逐配對規格檢查表

檢查方式統一：`web/contact-sheet.mjs`（真快照跑實際 web 繪製函式
錄製 draw ops）＋ `tools/contact_sheet.py`（光柵化一張總表圖＋
自動直邊偵測：軸向色階直段 >2 格標未通過，人工接觸預期直邊）。
總表圖：`workspace/your_files/nuwa-contact-sheet-111.png`
（離線渲染，非真機截圖）。快照：seed 7、250×250、各 map_type
（core web server `/new_game` + `/snapshot`）。

| 接觸配對 | 規格 | 機制 | 驗收標準 | 總表直段（格） | 通過 | Hu 真機確認 |
|---|---|---|---|---|---|---|
| 沙/草（綠洲緣） | 過渡帶+曲線 | dual-grid | 直段≤2、無方框 | 1.0 | ✓ | ☐ |
| 沃土/草（綠洲） | 同上 | dual-grid | 同上 | 1.0 | ✓ | ☐ |
| 沃土/沙（綠洲） | 同上 | dual-grid | 同上 | 1.0 | ✓ | ☐ |
| 淺水/沃土（綠洲岸） | 岸線曲線+濕岸 | dual-grid | 同上 | 1.0 | ✓ | ☐ |
| 岩/沙（沙漠山丘） | 碎石裙過渡、外輪廓曲線 | dual-grid | 同上、無方切口 | 1.8 | ✓ | ☐ |
| 草/岩（山體） | 同上 | dual-grid | 同上 | 0.5 | ✓ | ☐ |
| 泥/草 | 過渡帶+曲線 | dual-grid | 直段≤2 | 0.3 | ✓ | ☐ |
| 沙/草（平原沙斑） | 同上 | dual-grid | 同上 | 0.6 | ✓ | ☐ |
| 沙/淺水（河岸） | 岸線曲線+濕岸/泡沫 | dual-grid | 同上 | 0.6 | ✓ | ☐ |
| 草/淺水（河岸） | 同上 | dual-grid | 同上 | 0.6 | ✓ | ☐ |
| 淺水/深水（河道） | 深淺漸層 | dual-grid | 同上 | 0.6 | ✓ | ☐ |
| 泥/沙 | 過渡帶+曲線 | dual-grid | 同上 | 0.5 | ✓ | ☐ |
| 泥/岩 | 碎石裙過渡 | dual-grid | 同上 | 0.4 | ✓ | ☐ |
| 岩/雪（雪原山體） | 碎石裙+雪帽內層 | dual-grid | 同上 | 1.0 | ✓ | ☐ |
| 淺水/雪（雪岸） | 岸線曲線+雪岸 | dual-grid | 同上 | 1.0 | ✓ | ☐ |
| 泥/淺水 | 岸線曲線 | dual-grid | 同上 | 0.6 | ✓ | ☐ |
| 岩/淺水 | 碎石裙入水 | dual-grid | 同上 | 0.7 | ✓ | ☐ |
| 地板/草 | 人工直邊+收邊條 | 人工銜接 | 直邊、收邊補完、過渡不侵入 | 6.0（預期） | ✓ | ☐ |
| 地板/沙 | 同上 | 人工銜接 | 同上 | 6.0（預期） | ✓ | ☐ |
| 地板/雪 | 同上 | 人工銜接 | 同上 | 6.0（預期） | ✓ | ☐ |
| 道路/自然 | 人工直邊+路緣 | 人工銜接 | 同上（合成路帶於真快照） | 9.9（預期） | ✓ | ☐ |
| 牆/地板/門 | 牆基齊地板、門檻連通、牆角斜接 | 人工銜接（參照） | 無缺口/溢出 | 3.6（預期） | ✓ | ☐ |

接觸配對盤點（真快照七種 map_type 鄰接計數，seed 7）：
草/岩 15754、泥/草 14215、草/沙 7818、岩/雪 4286、岩/沙 3774、
深/淺 3556、草/淺 3366、沙/淺 2693、地板/草 1633、淺/雪 916、
泥/岩 346、地板/沙 342、地板/雪 332、泥/淺 220、泥/沙 171、
岩/淺 28、泥/地板 17。道路為玩家建造（新局無路），以合成路帶驗。
雪/沙、雪/泥、深/岩等配對在七種地圖未實際出現；
機制上由優先序分層自動覆蓋，出現時先補本表列再驗收。

## 河流規格（T-WEB-112，Hu 參照 RW 河流大改）

尺度參照：河面寬闊佔畫面主體（river 圖水面 8–12 格、一般圖
5–8 格，對照人物 1.5 格），深水中心深藍灰、淺水邊緣較淺形成
自然深淺帶，岸線不規則有沙洲/島嶼/支流匯流，岸邊地形
（沙/泥/草/雪/河岸）過渡不描白邊，水面細微紋理＋沿河道
切線流線。學設計不抄素材，維持 washi 風格與 dual-grid。

| 項目 | 規格 |
|---|---|
| 河寬 | river 圖深水 5–8 格＋淺水帶每側 1–2 格；一般圖深水 3–5 格 |
| 深淺 | 深水/淺水/河岸三層分明但漸層；深水 inner 形狀在河心可見 |
| 岸寬 | 濕岸過渡帶 0.35–0.6 格（水體窄 feather 門檻集），不描白邊 |
| 彎道 | 長波 meander，彎折連續；寬度平滑變化，不跳格 |
| 流向 | 流線/泡沫沿河道切線，hash 稀疏，非逐格圖案陣列 |
| 河岸地形 | code 9：肥力 140% 可耕種、移速 76%（成本 1.32） |
| 橋樑 | ObjKind 42：只准建於淺/深水，建成跨深水可走，拆除恢復 |
| 淺灘 | ford 漸變淺水帶可渡，間隔約 28 行＋營地旁一處 |

### 規格範例（Hu 2027-01-02 22:04 確認「這兩張做為範例」）

學設計不抄素材/實作，維持 washi 風格與 dual-grid 機制。
驗收真截圖逐項對照下表，不符合列未通過。

1. 世界/匯流尺度（RW River Confluence）：
   `workspace/user/files/3FFA8390-6B35-4C87-90F6-106BFFF4E23F-photo-B3B5F60D-92A3-461E-8AF9-89180B7D7092.jpg`
   - ☑ 河面寬闊佔畫面主體（river 圖深1723+淺2324格，真截圖 river-wide）
   - ☑ 深水中心深藍灰、淺水邊緣較淺，深淺帶自然
   - ☑ 岸線不規則，有沙洲/島嶼/支流匯流（confluence home、沙洲格）
   - ☑ 岸邊地形（沙/泥/草/雪）過渡不描白邊（河岸 code9 橄欖棕帶）
   - ☑ 水面細微紋理（沿切線流線＋岸邊泡沫，hash 稀疏）
   - ☐ 未通過：近距岸線仍見 dual-grid 階梯（coast 三角洲水道偏直 canal 感）；
     綠洲/雪原池塘仍偏方（橢圓生成被 mask 量化成菱形/方環），待形狀表再擴充
2. 殖民地本地尺度（RW 河流穿殖民地）：
   `workspace/user/files/553DADC9-3ABE-478C-B139-EF1F98BBB05B-photo-7C08BCC0-A981-4B3E-85CE-DD81ADC75E68.jpg`
   - ☑ 河流寬約 8–12 格，深水中心、淺邊（river 圖）
   - ☑ 河岸地形 Riverbank：移速 76%、肥力 140%（code 9，core 測試＋popup）
   - ◐ 橋樑跨河連接兩岸建築（core ObjKind 42＋web/Godot 繪製已實作，
     真截圖未實際建造驗證，待 Hu/iPad 或 E2E 建造情境）
   - ◐ 河岸可耕種利用（肥力 140% 已接種植，貼岸種植區未截圖驗證）

### 世界格河流特徵（屬性驅動本地/遠征地形生成）

世界河流網路 deterministic 生成（源頭順坡至海岸/海洋，支流
匯合），特徵登記在世界格與 site（`river_feature`），snapshot
`world_map.rivers`＋`maps[].river_feature` 顯示，expedition
選點可見，遠征 40×40 地形依特徵生成。參數 data-driven
（params expedition.river_*），i18n `river.feature.*`。

| 特徵 | 世界格條件 | 本地/遠征地形 |
|---|---|---|
| 河流 river | 河流網路普通格 | 寬河＋淺水帶＋河岸 |
| 河流交匯處 confluence | 兩河匯合 | 支流匯入、匯流處加寬、沙洲 |
| 河流三角洲 delta | 大河入海/湖口 | 分汊水道＋沙洲/泥灘 |
| 河流源頭 source | 發源格 | 北端源頭窄→下游漸寬、泉池 |
| 河中島 island | 普通河流格隨機 | 河中沙/草島，淺水環繞 |
| 冰川 glacier | 寒冷山地特殊源頭 | 雪岸源頭、冰雪融水河 |
| 峽谷 canyon | 河流穿不可穿越山脈 | 岩壁夾窄河、淺灘渡口 |

編輯器節點/世界格需求 UI/世界物件鄰近條件：Nuwa 無地形
編輯器對應，本批不做（登記於此，不默默縮小範圍）。

### T-WEB-112 驗證證據（2027-01-02 本地未 push）

- cargo test --lib 183/183（含 world_rivers_features_and_sites、
  河岸/橋樑/寬河剖面新測試；與平行任務同批）。
- harness 真快照（seed 7）兩版：plains/river/snow ALL OK（244 ok），
  desert 僅預期 FAIL 2（河水/樹種，沙漠無河）。
- 離線總表 your_files/nuwa-contact-sheet-112.png：自然配對
  22/22 直段 ≤0.96 格（≤2 通過），人工直邊預期。
- 真截圖（Chromium 非 Safari，iPad viewport）
  your_files/nuwa-river-real-112.png：river-wide/close、coast-delta、
  snow-glacier、desert-oasis、mountain-canyon、plains-river、
  worldmap-rivers（世界河流 42 格、特徵標記可見但線條偏淡）。
- E2E 四圖 ALL OK，fps 54–61（software renderer），pageerror=0。
- Godot main/world_25d check-only exit 0；Godot dual-grid/河岸/橋
  畫面未真機驗證。
- 未通過/未驗：池塘偏方、近距岸線階梯、三角洲水道偏直、
  橋樑實際建造畫面、河岸貼岸種植、Hu iPad Safari 確認欄全空。

## 實作對照

- Web（兩版）：`stampDualGrid` + `dualShapes`（16 mask ×
  feather/mid/body/inner 門檻，kernel 預生成）+ 優先序表
  `DUAL_LAYERS`（沙漠：沙底→草→沃土→淺→深→岩；
  一般：草底→泥→沙→雪→淺→深→岩）；全圖預渲染快取
  （terrain hash），逐幀一張 drawImage；礦 fleck 以同一
  kernel 裁切（`dualFieldAt`），礦色不越出山體輪廓。
- Godot 2D：`_dual_stamp`（chunk 記錄時蓋章，同形狀表/優先序），
  取代 edge-strip/corner-fan；泡沫/濕岸/道路臂保留為裝飾。
- Godot 2.5D：`terrain_25d.gdshader` dual 分層（同 kernel/
  門檻/優先序，`desert_map` uniform）；舊 water_field_map
  uniform 仍上傳但 fragment 不再使用（待清理，不影響畫面）。
- 人工銜接不變：地板/道路 paveJunction、牆/門 floorUnderlay
  + drawWall/drawDoor，列入總表複驗。

## 驗收流程（每次改地形繪製必跑）

1. 重建 core web server，取七種 map_type 真快照（seed 7）。
2. `node web/contact-sheet.mjs > /tmp/contact-ops.json`
3. `python3 tools/contact_sheet.py /tmp/contact-ops.json <總表圖路徑>`
4. 自審總表圖逐格（不是只看偵測數字），更新本表直段/通過欄。
5. harness 真快照兩版（平原/沙漠/雪原/河岸至少）。
6. Hu 掃總表圖＋真機確認欄打勾，才算完成。

## Safari 相容（Hu 2027-01-02 21:50）

iPad Safari 是目標平台（Hu 實際使用，Safari 為第二高使用度瀏覽器）；
不要求完美適配，但不得以 Safari 差異為由排除或降級。
Chromium 真截圖只是版面近似，Hu 真機為最終確認。
檢查項：touch 事件（拖曳/框選/pinch/long-press）、dvh/safe-area、
WebKit Canvas（ellipse/alpha 合成/大 canvas 上限——dual-grid 已改
25×25 chunk 快取避開大 canvas）、字體度量差異（標籤截斷/換行）。
WebKit 引擎下載受 policy 限制，自動化管線在此以 Chromium 跑，
Safari 差異靠真機確認欄把關。

## 自動化驗收管線（Hu 2027-01-02 21:51）

每批呈現前自動跑，不靠逐項手動測試：
1. `node web/harness.mjs <真快照> web/index.html`（邏輯斷言，
   保留但不取代視覺）。
2. Playwright E2E：`~/workspace/tools/pw/nuwa-e2e.mjs [port] [outDir]`
   （前置 core web serve；情境：各地圖類型開局、點擊選取、面板
   入口、pageerror=0、canvas 非空白、fps；真截圖 baseline 視覺
   回歸，差異門檻 2%）。
3. 接觸面總表：真截圖裁切組圖（`nuwa-contact-real-111.png`）
   ＋離線配對總表（`nuwa-contact-sheet-111.png`，直邊偵測）。
4. 效能 probe：`~/workspace/tools/pw/nuwa-probe.mjs`
   （stamp 時間/fps；250×250 不得逐幀全圖重算——chunk 快取）。


## 渲染模式（T-WEB-113）

| 模式 | 機制 | 設定 | 預設 |
|---|---|---|---|
| dual-grid | 16 mask 形狀表＋優先序分層＋邊界頂點噪聲扭曲；水體連續深淺場（T-WEB-114） | web 設定→顯示→地形渲染；Godot 設定→顯示→地形渲染 `terrain_mode` | ✓ 預設，待 Hu 決定 |
| 邊緣淡化（RW 式） | 每地形層連續場等高線（T-WEB-114，取代逐格填色＋矩形漸層條）、水體連續深淺場、岩面 hash 斜紋 | 同上 | |

同 core 地形資料、只換客戶端渲染；切換即時生效不重開圖；
web localStorage `nuwa_terrain_mode`、Godot settings.json
`terrain_mode` 持久化；chunk 快取兩模式各自保留。
逐配對驗收表機制欄以 dual-grid 為準；邊緣淡化模式以
同地圖同位置並排真截圖總表驗收
（your_files/nuwa-terrain-modes-114.png，Chromium 非 Safari：
平原/河流/沙漠綠洲/雪原同圖雙模式，fps dual 55–59、
edge 58–59 software renderer；harness 246 ALL OK 兩版、
cargo 183/183）。未通過：綠洲池塘形狀仍偏塊狀（生成形狀）、
Godot 兩模式畫面未真機驗。Hu 真機確認欄仍待勾。
