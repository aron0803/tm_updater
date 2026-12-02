# Specification: Rust Native Backend (`tm_updater` GUI & CLI)

## 1. 概述與目標 (Overview & Goals)

將 `tm_updater` 的執行檔後端（GUI 啟動器 `updater_gui.exe` 與 CLI `updater.exe`）以 Rust 原生編譯實作，徹底解決 Nuitka `--onefile` 遭企業防毒軟體（Trend Micro Apex One / Windows Defender）誤判隔離的問題。

- **單一原生執行檔**：以 `cargo build --release` 產出真正靜態連結的單一 `.exe`（無自解壓 Dropper 行為、無 Python Packer 特徵碼）。
- **零改動前端**：完整沿用 `src/updater/gui/frontend/` 的 Vue 3 靜態資源（透過 `include_dir` 內嵌於執行檔），並在 WebView2 初始化階段注入 `window.pywebview` 相容橋接層。
- **100% 離線與行為對齊**：與現有 `updater.toml`、`updater_state.toml`、目標資料夾解析、`.whl` PEP 440 版本比對、`pip` 子行程呼叫規格完全一致。

---

## 2. 專案目錄與模組規劃 (Crate Structure)

於專案根目錄建立 `rust/` Cargo workspace / crate（不影響既有 `src/updater/` Python 套件與測試）：

```text
rust/
├── Cargo.toml
├── build.rs                # 嵌入 Windows 版本資源 / 檢查 frontend/dist 存在
└── src/
    ├── lib.rs              # 共用核心模組匯出
    ├── config.rs           # updater.toml 解析 (UTF-8 BOM / UTF-16 / cp950 相容)
    ├── target.rs           # 目標專案、.venv、packages 來源解析優先鏈
    ├── core.rs             # .whl 掃描、PEP 440 版本排序、pip list/install/uninstall
    ├── launcher.rs         # 更新後啟動目標執行檔
    ├── state.rs            # updater_state.toml 讀寫與舊版 JSON 遷移
    ├── bridge.rs           # WebView2 window.pywebview.api <-> Rust IPC 橋接
    ├── bin/
    │   ├── updater_gui.rs  # GUI 主程式 (tao + wry + rfd + #![windows_subsystem = "windows"])
    │   └── updater.rs      # CLI 主程式 (clap)
```

---

## 3. 前端橋接契約 (JS <-> Rust Bridge Contract)

Rust 透過 `wry::WebViewBuilder::with_initialization_script` 注入相容層，實作 `window.pywebview.api.<method>(...args)` 並於頁面載入完成後觸發 `pywebviewready` 事件：

### 3.1 前端呼叫後端 (`window.pywebview.api.*`)
必須完整支援以下 15 個方法，回傳 JSON 格式與既有 Python `Api` 一致：
1. `get_target() -> TargetPayload`
2. `set_target(project_path: string) -> ActionResult`
3. `clear_target() -> ActionResult`
4. `choose_target_folder() -> FolderActionResult`
5. `set_source(source_path: string) -> ActionResult`
6. `clear_source() -> ActionResult`
7. `choose_source_folder() -> FolderActionResult`
8. `get_config() -> ConfigPayload`
9. `get_packages() -> PackageStatusPayload[]`
10. `get_versions(package_name: string) -> string[]`
11. `check_for_updates() -> null`（非同步背景執行，完成後呼叫 `window.onScanComplete`）
12. `run_update() -> null`（非同步背景執行，完成後呼叫 `window.onUpdateComplete`）
13. `install_versioned_package(package_name: string, version: string) -> ActionResult`（非同步背景執行，完成後呼叫 `window.onVersionedInstallComplete`）
14. `uninstall_package(package_name: string) -> ActionResult`（非同步背景執行，完成後呼叫 `window.onUninstallComplete`）
15. `launch_app() -> ActionResult`

### 3.2 後端推送事件至前端 (`window.*`)
1. `window.addLogLine({ timestamp, level, message })`
2. `window.updatePackages(packages)`
3. `window.onScanComplete(hasUpdates, autoUpdateDisabled)`
4. `window.onUpdateComplete(result)`
5. `window.onVersionedInstallComplete(result)`
6. `window.onUninstallComplete(result)`

---

## 4. 核心邏輯與邊界條件 (Core Logic & Edge Cases)

1. **設定檔編碼相容 (`config.rs`)**：
   - 支援 UTF-8、UTF-8 with BOM、UTF-16 LE/BE、Big5/CP950（使用 `encoding_rs` 解碼），解析失敗時回傳 `parse_error` 並退回內建預設值（`source = "packages"`，絕不預設連網）。
2. **來源與目標解析 (`target.rs`)**：
   - 來源優先序：`GUI 選擇 (updater_state.toml)` > `CLI --source` > `目標專案 updater.toml` > `exe 上層目錄同層資料夾` > `內建 "packages"`。
   - 目標優先序：`GUI 選擇` > `CLI --project` > `exe 所在目錄 / 向上搜尋標記檔`。
3. **套件掃描與 PEP 440 版本比對 (`core.rs`)**：
   - 掃描來源目錄所有 `.whl`，依標準 wheel 檔名規則 `<dist>-<ver>(-<build>)?-<py>-<abi>-<plat>.whl` 解析套件名稱（正規化 `-`/`_`/`.` 為 `-` 小寫）與版本。
   - 使用 `pep440_rs::Version` 進行精確版本排序（最新優先）與比對。
4. **背景 pip 子行程執行 (`core.rs`)**：
   - 使用 `std::process::Command` 呼叫目標 `.venv\Scripts\python.exe -m pip ...`，Windows 下強制設定 `CREATE_NO_WINDOW (0x08000000)`。
   - 查詢：`pip list --format=json`（30s 逾時）。
   - 離線安裝：`pip install --no-index --find-links <source> <pkg>==<ver>`（120s 逾時）。
   - 解除安裝：`pip uninstall -y --no-input <pkg>`（120s 逾時）。
   - 任何背景更新/安裝/卸載操作由互斥鎖保護，避免並行衝突。
5. **資料夾選擇對話框**：
   - 使用 `rfd::FileDialog::new().pick_folder()` 開啟原生 Windows 選取視窗。

---

## 5. 建置與測試驗證 (Build & Verification)

1. **自動化測試 (`cargo test`)**：
   - `config.rs`：BOM / Big5 / 損壞 TOML / 預設值測試。
   - `target.rs`：來源與目標優先鏈、UNC 路徑、狀態遷移測試。
   - `core.rs`：`.whl` 檔名解析、PEP 440 排序、`check_updates` 狀態機（`up_to_date`、`update_available`、`not_installed`、`version_specified`）。
2. **發行建置 (`scripts/build_rust.bat`)**：
   - 先於 `src/updater/gui/frontend` 執行 `npm run build`。
   - 執行 `cargo build --release --manifest-path rust/Cargo.toml`。
   - 產出單一執行檔至 `dist/updater_gui.exe` 與 `dist/updater.exe`。
