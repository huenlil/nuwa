# 對比：Nuwa vs RimWorld（以 rim-rs 為代表）vs rimworld-go

> ⚠️ rim-rs 已棄用（Hu 2026-12-28：「ignore rim-rs, it's an abandoned project」），不再作為參考。


- **rim-rs**（BulletTrain222，Rust+Bevy，MIT/Apache 雙授權）：行為相容復刻，
  載入玩家自己的 RimWorld 資料/貼圖。拿它當「RimWorld 本體」的公開代表。
- **rimworld-go**（arxdsilva，Go+Ebitengine，自有授權+商業授權條款）：
  原創資產的 RimWorld-like，已可玩、內容量大。
- **Nuwa**（本專案，Rust core + Godot client）：AI 一級公民、高度客製化。

## 定位對比
| 面向 | RimWorld（rim-rs 代表） | rimworld-go | Nuwa |
|---|---|---|---|
| 目標 | 行為相容原作 | 原創資產的同類遊戲 | AI 控制角色 + 客製化平台 |
| 資料來源 | 玩家 RimWorld 安裝 | 自帶原創內容 | 自帶 Def + mod |
| 角色決策 | think tree + jobs | 傳統 AI | 三層大腦：LLM Intent / Utility / 確定性 sim |
| Mod | 原作 mod（rim-rs 未支援） | 有 mods/ 目錄 | 四層客製化，mod 動作自動進 AI 工具清單 |
| 社交 | 關係/心情（原作） | 未知 | 核心系統：六維不對稱關係、承諾、傳聞 |
| 確定性/replay | 非目標 | 非目標 | 不變量：seed+command log 重演 |
| i18n | 原作語言包 | 未知 | 全架構 string key + locale，翻譯包即 mod |
| 完成度 | 小迴圈可玩，停滯中 | 內容完整、活躍 | MVP 增量中 |

## 對 Nuwa 的啟示
1. rim-rs 的 think tree / jobs / Def 繼承是 Rust 實作參考（MIT/Apache，可讀可學，
   但其 RimWorld 資料相容層與我們「不相容」立場衝突，不採用）。
2. rimworld-go 的建造藍圖+搬運餵料、襲擊隨財富成長、500×500 效能數據，
   是我們建造/搬運缺口的玩法參考（授權非寬鬆，只看設計不看 code）。
3. 兩者都沒有：LLM Intent 邊界、mod→AI 工具自動暴露、承諾/傳聞社交、
   確定性 replay——Nuwa 的差異化成立，且不在它們的路線圖上。
