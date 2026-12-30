# AGENTS.md — 多 AI 協作與接手規範

本文件適用於所有參與 `D:\AILab\nuwa` 的 AI 協作者（Antigravity、Claude、Codex、Muse 等）。**任何新 session 開始時，請先讀完本檔、[PROGRESS.md](PROGRESS.md) 與 [session.md](session.md)。**

---

## 1. 開工必讀順序（Start-of-Session Checklist）

1. **[PROGRESS.md](PROGRESS.md)**：總進度看板、優先順序 TODO、目前認領狀態與檔案範圍。
2. **[session.md](session.md)**：上一個 session 留下的確切 `HEAD`、未 commit 的 WIP、阻塞點與下一步動作。
3. **依任務類型讀取對應追蹤矩陣**：
   - UI／光影／版面：[docs/ui-spec-progress-matrix.md](docs/ui-spec-progress-matrix.md) → 權威規格 [docs/Godot_spec.md](docs/Godot_spec.md)
   - 美術／素材／音效：[docs/asset-object-matrix.md](docs/asset-object-matrix.md)
   - 殖民者需求／AI 優先級：[docs/colonist-needs-priority-matrix.md](docs/colonist-needs-priority-matrix.md)
   - 架構／核心規則：[docs/spec.md](docs/spec.md)、[docs/decisions.md](docs/decisions.md)

---

## 2. 多 AI 協作與防撞車規則

- **先認領再修改**：編輯任何程式碼前，先在 [PROGRESS.md](PROGRESS.md) 將該任務標為 `[~]`，填入 `owner: <agent>` 與預計修改檔案清單（特別是熱點檔案 `core/src/lib.rs`、`client/main.gd`、`client/world_25d.gd`），避免平行 AI 互相覆蓋。
- **Commit 分組規則**：
  - 同組功能（例如同一組 UI 修正）可一起 commit；非同組功能不可混在同一個 commit。
  - 純規格／設計文件整併（如 `docs/Godot_spec.md`、`docs/spec.md`、`AGENTS.md`）獨立 commit；但完成功能／修正後順帶更新的進度追蹤（`PROGRESS.md`、`session.md`、`docs/*-matrix.md` 狀態勾選）直接與該功能 commit 一起，不額外拆出零碎的 sync commit。
- **禁止未經要求 push**：只在本地 commit（除非使用者明確要求 push）。
- **語言偏好**：回覆使用者一律使用**台灣繁體中文**（除非使用者指定其他語言）。
- **範圍保護**：
  - 未經要求不要修改 `web/`。
  - **音效統一延後至 Phase Z（`[DEFERRED / 最後製作]`）**，除非使用者明確指示開工。
  - **絕對不要強制關閉使用者執行中的 `nuwa-client.exe` 或 `nuwa-core-serve.exe`**；若覆蓋／匯出遇到檔案鎖定，直接回報並保留 staged 檔案。

---

## 3. 驗證門檻（標記 `[x]` 前必跑）

- **Rust 核心測試**：
  ```powershell
  cargo test --manifest-path D:\AILab\nuwa\core\Cargo.toml --lib
  ```
- **GDScript 語法檢查**（所有改動到的 `.gd`）：
  ```powershell
  godot.cmd --headless --path D:\AILab\nuwa\client --check-only --script res://main.gd
  godot.cmd --headless --path D:\AILab\nuwa\client --check-only --script res://world_25d.gd
  godot.cmd --headless --path D:\AILab\nuwa\client --check-only --script res://atlas_builder.gd
  ```
- **Release 建置／匯出**（注意：Windows 上若 `dist/*.exe` 被執行中的遊戲鎖住，先通知使用者關閉）：
  ```powershell
  cargo build --manifest-path D:\AILab\nuwa\core\Cargo.toml --release --bin serve
  Copy-Item -Force D:\AILab\nuwa\core\target\release\serve.exe D:\AILab\nuwa\dist\nuwa-core-serve.exe
  godot.cmd --headless --path D:\AILab\nuwa\client --export-release "Windows Desktop" "D:/AILab/nuwa/dist/nuwa-client.exe"
  ```
- **Windows Git 權限參數**：所有 `git` 指令建議帶 `-c safe.directory=D:/AILab/nuwa`。

---

## 4. 收工規則（End-of-Session Rule）

每次結束工作或離開前，**必須更新 [PROGRESS.md](PROGRESS.md)（狀態／`owner`）與 [session.md](session.md)（最新 `HEAD`、未 commit 檔案清單、測試／匯出結果、阻塞點與下一步）**，確保 session 中斷或換另一個 AI 接手都能無縫繼續。
