# 實作參考：rim-rs（可讀 code，MIT/Apache）與 rimworld-go（只看設計）

> ⚠️ rim-rs 已棄用（Hu 2026-12-28：「ignore rim-rs, it's an abandoned project」），不再作為參考。


## rim-rs 架構要點（77k 行 Rust，4 crate）
- **crate 分層**：assets（找安裝）→ defs（XML→繼承→DefDatabase→typed views）
  → sim（無引擎、60 tick/s、headless 可測）→ app（Bevy，只管渲染/輸入）。
  只有 app 知道引擎；sim 可換前端、可編行動版。→ Nuwa 已同構（core/client），
  之後 core 應再拆 defs 與 sim。
- **Generic Def 先行、typed 後補**：Def 全保留為節點樹，只為 sim 用到的欄位建
  typed struct；加欄位 = 多讀一個子節點。→ Nuwa 的 JSON Def 可採同法，避免
  每加欄位就改 struct。
- **DefId<T> handle**：sim 存型別化索引而非字串。→ Nuwa 目前用字串 id，
  效能與型別安全都該換（Alpha 前）。
- **資料驅動行為**：可走性/移動成本來自 TerrainDef.pathCost、移速來自種族
  MoveSpeed，無硬編地形規則。→ Nuwa 地形表應進 Def（規格已寫，實作待搬）。
- **權威位置 vs 視覺位置**：pawn 權威座標是格子，visual_position() 由步進
  進度插值。→ Nuwa client 目前跳格移動，插值照此做。
- **Command in, ticks forward**：UI 只發 Command，sim 驗證與規劃；固定步進
  與幀率解耦。→ 與 Nuwa Intent 邊界同構，可互相印證。
- **模組清單即系統清單**：path / think（ThinkTreeDef 直譯器）/ job / needs /
  reservation（預約）/ region（區域劃分，房間與尋路加速）/ haul / storage /
  mood / health / bills（生產訂單）/ work（工作優先序）。Nuwa 缺 region 與
  bills，建造/房間階段要補。
- **differential tests**：拿原作行為當 oracle 做差異測試（health/farm/door）。
  Nuwa 的等價物：replay hash + 決策反查紀錄當行為基準。

## rimworld-go（設計參考，授權非寬鬆，不讀 code）
- 完整殖民迴圈：襲擊隨財富成長、500×500 地圖、61 物種、身體部位傷病。
- 對 Nuwa 的價值在玩法完整度清單（藍圖餵料、房間、襲擊節奏），不在實作。

## 採用清單（依序）
1. 地形表進 Def（pathCost 資料驅動）
2. DefId handle 取代字串 id
3. client 視覺插值
4. region 區域劃分（房間/溫度/尋路）
5. bills 生產訂單（工作台佇列）
