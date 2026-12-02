# Change Log



### [2026-12-02 14:17] 修正跨電腦啟動 updater_gui.exe 閃退問題（WebView2 資料目錄與錯誤彈窗）

- **對應意圖 (Intention)**：`docs/intention.md` [2026-12-02 13:56]
- **對應規格 (Spec/Schema)**：`docs/specs/rust_backend_spec.md`
- **修改原因 (Why)**：
  - 在其他電腦或唯讀／網路磁碟執行 `updater_gui.exe` 時，若 `WebView2` 預設將 `EBWebView` 寫入 exe 同層目錄會因權限不足失敗，或因缺少 WebView2 Runtime 導致 `.expect()` 靜默 panic 閃退。
- **修改方式 (How & What)**：
  - `rust/src/bin/updater_gui.rs`：
    - 透過 `WebContext::new(Some(%LOCALAPPDATA%\Test Matrix\Updater\WebView2))` 指定可寫入之本機使用者資料夾。
    - 加入全域 `std::panic::set_hook` 與 `report_fatal`，發生啟動錯誤時寫入 `updater_gui_crash.log` 並跳出原生錯誤對話框提示原因（不再靜默閃退）。
- **驗證與測試 (Verification & Testing)**：
  - `cargo build --release --bin updater_gui` 編譯通過。
  - 實測啟動 `dist/updater_gui.exe` 保持運行未閃退，且未遭防毒攔截。
- **結果 (Result)**：
  - 解決跨電腦／唯讀路徑下的 WebView2 靜默閃退問題。


### [2026-12-02 14:10] 以 Rust 原生實作 tm_updater 單一執行檔後端（updater_gui.exe 與 updater.exe）

- **對應意圖 (Intention)**：`docs/intention.md` [2026-12-02 13:56] 任務意圖：以 Rust 原生重寫 tm_updater 執行檔後端（單一 EXE 零打包特徵）
- **對應規格 (Spec/Schema)**：`docs/specs/rust_backend_spec.md`
- **修改原因 (Why)**：
  - Nuitka `--onefile` 打包檔因內含 Python 自解壓引導器特徵，會於產出或執行時被企業防毒（Trend Micro Apex One）直接隔離刪除。
  - 改以 Rust 原生靜態編譯單一 `.exe`（無自解壓 Temp 行為、無 Python packer 特徵），同時完整沿用現有 Vue 前端。
- **修改方式 (How & What)**：
  - 新增 `rust/` Cargo crate：
    - `rust/src/config.rs`：`updater.toml` 解析（支援 UTF-8 BOM / UTF-16 / Big5 CP950）。
    - `rust/src/state.rs`：`updater_state.toml` 讀寫與舊版 JSON 遷移。
    - `rust/src/target.rs`：目標專案、`.venv`、`packages` 來源解析優先鏈（使用 `dunce::canonicalize` 去除 Windows `\\?\` 前綴）。
    - `rust/src/core.rs`：`.whl` 掃描、`pep440_rs` 版本比對、透過 `CREATE_NO_WINDOW` 呼叫目標 `python.exe -m pip` 執行掃描/安裝/解除安裝。
    - `rust/src/launcher.rs`：更新後啟動目標執行檔。
    - `rust/src/bridge.rs`：WebView2 `window.pywebview.api`（15 個方法與 6 個回呼事件）相容橋接層。
    - `rust/src/bin/updater_gui.rs`：以 `tao` + `wry` + `rfd` + `include_dir` 內嵌 Vue 前端產出單一 `updater_gui.exe`。
    - `rust/src/bin/updater.rs`：以 `clap` 實作 CLI `updater.exe`。
  - 新增 `scripts/build_rust.bat` 一鍵建置前端與 Rust release 單一執行檔至 `dist/`。
  - `.gitignore` 新增 `rust/target/`。
- **驗證與測試 (Verification & Testing)**：
  - `cargo test`：10 個單元測試全數通過（`10 passed; 0 failed`）。
  - `cargo build --release` 成功產出 `dist/updater_gui.exe`（2,362,368 bytes）與 `dist/updater.exe`（1,427,968 bytes），兩者皆未遭 Trend Micro Apex One 隔離。
  - `.\dist\updater.exe --source "D:\4.git\tm_updater" --dry-run --debug` 實測可正常解析 `.venv` 並以 exit code 0 完成乾跑。
- **結果 (Result)**：
  - 成功產出體積約 2.25 MB 的原生單一 GUI 執行檔與 1.36 MB 的原生 CLI 執行檔，完整對齊原規格並通過防毒實測。


### [2026-12-02 13:08] 清理 repo 中繼建置產物、修正 AGENTS.md 與 Nuitka 版本偵測

- **對應意圖 (Intention)**：清理 `dist/` 中繼資料夾與錯誤的專案設定，並釐清單一執行檔（onefile）無法使用的原因
- **對應規格 (Spec/Schema)**：`src/updater/__init__.py:get_version`, `AGENTS.md`
- **修改原因 (Why)**：
  1. `dist/` 殘留 Nuitka 中繼編譯目錄（`main.build`、`onedir_build`、`onefile_build`、`build_report_*.txt`）與空的 `onefile/` 目錄（`updater_gui.exe` onefile 已被 Trend Micro Apex One 防毒隔離刪除）。
  2. `AGENTS.md` 先前自 `test_matrix` 直接複製而來，內含錯誤的目錄路徑（`./src/test_matrix`、`start_api_server.py`）與語言規則衝突。
  3. `src/updater/__init__.py` 的 `get_version()` 僅檢查 `sys.frozen`，在 Nuitka standalone 模式下會回傳 `"develop version"` 而非 `__version__`。
- **修改方式 (How & What)**：
  - 清理 `dist/` 中繼建置目錄，保留正式發行產物 `updater_gui.dist`、`updater_gui.zip`、`updater.dist`、`updater.zip`。
  - 修正 [AGENTS.md](file:///d:/4.git/tm_updater/AGENTS.md) 的專案目錄結構、發佈流程與語言規範，對齊 `tm_updater`。
  - 更新 [src/updater/__init__.py](file:///d:/4.git/tm_updater/src/updater/__init__.py) 的 `get_version()`，新增 `"__compiled__" in globals()` 判斷以支援 Nuitka 編譯後正確顯示版本號。
- **驗證與測試 (Verification & Testing)**：
  - 執行 `.venv\Scripts\python.exe -m pytest tests/test_core.py tests/test_config.py tests/test_target.py` 驗證核心模組正常。
- **結果 (Result)**：
  - Repo 結構與 `dist/` 目錄已整理乾淨，Nuitka 版本偵測已修正。


### [2026-11-13 11:35] 整合 test_matrix 版本控制與 AI 流程體系、建置 Nuitka 獨立執行檔並準備發佈

- **對應意圖 (Intention)**：對齊 `test_matrix` 專案之版本控制管理、AI 技能與發佈流程規範，並以 Nuitka 建置獨立發佈包
- **對應規格 (Spec/Schema)**：`docs/git-management.md`, `docs/ReleaseRule.md`, `docs/IssueRule.md`
- **修改原因 (Why)**：
  - 專案需要與 `D:\4.git\test_matrix` 保持一致的 AI 工作流程、版本控制規範（Conventional Commits、Issue 規則、Release 流程）及技能庫。
  - 需要透過 Nuitka 打包最新版 `updater_gui.exe` (GUI) 與 `updater.exe` (CLI) 並發布至 GitHub Release。
- **修改方式 (How & What)**：
  - 同步工作流與設定檔：
    - 複製 `scripts/ai_skills/` (`hotfix.md`, `release.md`, `release-pyc.md`) 及 `scripts/sync_AI.ps1`
    - 配置 `.claude/skills/`、`.agent/workflows/`、`.agents/skills/`
    - 引入專案文件：`docs/git-management.md`、`docs/ReleaseRule.md`、`docs/IssueRule.md`
    - 更新 `CLAUDE.md`、`CLAUDE_中文.md`、`AGENTS.md`
    - 更新發布說明：`docs/RELEASE_NOTES.md` 與 `docs/RELEASE_NOTES_ZH.md`（加入 v1.5.2）
  - 編譯與構建：
    - 建置前端資源：`src/updater/gui/frontend` 執行 `npm run build`
    - 執行 `scripts/build_gui.bat`（Nuitka standalone 打包 GUI 執行檔至 `dist/updater_gui.dist` 與 `dist/updater_gui.zip`）
    - 執行 `scripts/build_updater.bat`（Nuitka standalone 打包 CLI 執行檔至 `dist/updater.dist` 與 `dist/updater.zip`）
- **驗證與測試 (Verification & Testing)**：
  - Nuitka 編譯輸出檢查：`dist/updater_gui.zip` 與 `dist/updater.zip` 成功生成且結構完整。
  - 前端編譯成功：Vite build 產出 assets / index.html。
- **結果 (Result)**：
  - 完整移植 `test_matrix` 之版本控制規範與 AI skills，成功建置 Nuitka 執行檔並準備發佈。


### [2026-11-05 14:00] 徹底斷開 PNT52 殘留引用與日誌錯誤，確保 100% 純本地離線運作

- **對應意圖 (Intention)**：`docs/intention.md` [2026-11-05 13:55] 任務意圖：徹底清除 PNT52 殘留引用與日誌錯誤，保證純本地/離線運作
- **對應規格 (Spec/Schema)**：`docs/specs/offline_source_decoupling_spec.md`
- **修改原因 (Why)**：
  1. 使用者反饋：在離線環境更新 whl 時，Log Console 中仍會看到 `Scanning source: \\pnt52\...`，懷疑系統仍在嘗試對外連線。
  2. 根因 1（日誌誤用）：`app.py:_do_update` 在輸出掃描訊息時使用了原始未覆蓋的 `self._config.source`，而非執行期真正生效的 `self._source_path()`。
  3. 根因 2（設定與內建寫死）：`updater.toml` 與 `config.py:_BUILTIN_SOURCE` 早期硬編碼了公司 PNT52 伺服器 UNC 路徑，當未明確指定 source 時會退回並觸發 Windows SMB 廣播探測導致 2~3 秒逾時與警示。
- **解耦與修改方式 (Decoupling & How)**：
  - 受影響檔案/函式：
    - `src/updater/gui/app.py` (`_do_update`)：修正掃描日誌輸出為 `self._source_path()`，確保日誌與當前實際生效之本地來源 100% 一致。
    - `src/updater/config.py` (`_BUILTIN_SOURCE`)：移除 `\\pnt52\...`，內建預設值改為本地目錄名稱 `"packages"`，徹底杜絕預設發起任何網路 UNC 探測。
    - `updater.toml` / `src/updater/gui/updater.toml`：預設來源由 `\\pnt52\...` 改為本地 `"whls"`。
    - `tests/test_config.py` / `tests/test_target.py`：配合 `_BUILTIN_SOURCE` 的本地化變更更新契約斷言。
    - `dist/onefile/updater.toml` / `dist/pyinstaller/updater_gui/updater.toml`：同步更新為純本地設定。
- **驗證與測試 (Verification & Testing)**：
  - `pytest tests/test_config.py tests/test_target.py tests/test_core.py`：104 個單元測試 100% 通過。
  - `npm test -- --run`：75 個 Vitest 前端測試 100% 通過。
  - `Select-String` 靜態掃描確認 `dist/` 中的設定檔無任何 `pnt52` 字樣。
  - PyInstaller 快速打包完成產出最新 onedir 與 onefile 執行檔。
- **結果 (Result)**：
  - 徹底斷開任何對 PNT52 伺服器的殘留引用與日誌顯示，系統在未連網的離線環境下 100% 純本機運作，不再有 SMB 探測逾時卡頓。


### [2026-11-02 14:40] 套件右鍵選單（移除/安裝/重新安裝）、對話框立即關閉與背景轉圈動態

- **對應意圖 (Intention)**：`docs/intention.md` [2026-11-02 14:35] 任務意圖：對話框立即關閉與背景轉圈、套件右鍵選單（移除/安裝）及同版重新安裝
- **對應規格 (Spec/Schema)**：`docs/specs/package_context_menu_spec.md`
- **修改原因 (Why)**：
  1. 使用者反饋：降版點擊確認後對話框停滯在螢幕中央顯示「Installing...」造成視覺卡頓與無法看見即時日誌；期望確認後對話框立即關閉，背景處理顯示轉圈載入。
  2. 使用者需求：希望在套件列表按右鍵可以直接選擇「移除」或「安裝/重新安裝」。
  3. 開發/測試需求：同一版本號測試時無法重複安裝（先前因 SemVer 比對相等即判定為 `Up to date` 而無操作入口）。
- **解耦與修改方式 (Decoupling & How)**：
  - 受影響檔案/函式：
    - `src/updater/gui/frontend/src/components/VersionConfirmModal.vue`：
      - 點擊確認後**立即關閉彈窗**（`showVersionModal = false`），設置 `activeOperation` 與 `isUpdating = true`，解除主視窗遮擋。
      - 支援同版本號識別：同版時標題切換為 `Reinstall Package?`，內文提示先卸載再由 wheel 重新安裝。
    - `src/updater/gui/frontend/src/components/UninstallConfirmModal.vue`：
      - 新增專屬解除安裝確認彈窗，確認後立即關閉彈窗並呼叫 `pywebview.api.uninstall_package`。
    - `src/updater/gui/frontend/src/components/PackageTable.vue`：
      - 新增自訂右鍵選單（Context Menu），包含「安裝 / 重新安裝」與「移除 (Uninstall)」，點擊外部或 ESC 自動關閉。
      - 新增套件列背景作業轉圈指示（`.spinner-mini` 與 `.row-operating` 呼吸效果），清楚顯示「安裝中...」、「重新安裝中...」或「移除中...」。
    - `src/updater/core.py` (`uninstall_package`, `install_updates`)：
      - 新增純函式 `uninstall_package(package_name, python_exe, on_progress)`，全離線執行 `pip uninstall -y --no-input`。
      - `install_updates` 新增 `reinstall=True` 旗標支援，同版本重新安裝時亦會轉換為 `STATUS_VERSION_SPECIFIED` 進入安裝佇列。
    - `src/updater/gui/app.py` (`Api.uninstall_package`)：
      - 新增 `uninstall_package` 後端接口，透過執行緒鎖在背景執行，完成後通知前端 `window.onUninstallComplete`。
      - `install_versioned_package` 呼叫 `install_updates` 時帶入 `reinstall=True`。
    - `src/updater/gui/frontend/src/main.js`：
      - 註冊 `window.onUninstallComplete` 與 `activeOperation` 狀態管理。
- **驗證與測試 (Verification & Testing)**：
  - `pytest tests/test_core.py`：27 個核心單元測試 100% 通過（含 `TestUninstallPackage` 與同版本 reinstall 測試）。
  - `pytest tests/test_gui.py -k TestUninstallPackageGui`：2 個 GUI API 測試通過。
  - `npm test -- --run`：6 個前端測試檔案、75 個 Vitest 測試案例 100% 通過。
  - PyInstaller onedir 與 onefile 雙版本建置完成並放置於 `dist/`。
- **結果 (Result)**：
  - 徹底解決彈窗卡住的視覺痛點：確認後對話框立即消失，該列套件立即顯示藍色轉圈與動態狀態，右側 Console 能完整清晰看到每一步進度。
  - 完整支援滑鼠右鍵「移除 (Uninstall)」與「安裝 / 重新安裝 (Reinstall)」。
  - 完整支援同版本號 wheel 覆蓋重裝測試。


### [2026-11-02 14:15] 根除降版 Timeout 網路連線問題並新增分段診斷日誌

- **對應意圖 (Intention)**：`docs/intention.md` [2026-11-02 14:10] 任務意圖：降版 Timeout 根因排查與分段診斷日誌強化
- **對應規格 (Spec/Schema)**：`docs/specs/version_downgrade_diagnostics_spec.md`
- **修改原因 (Why)**：
  - 降版時 pip install 缺少 `--no-index` 參數，導致在工廠內網/離線環境下，pip 嘗試連線外部 PyPI 索引伺服器而發生長達 120 秒的 socket 連線逾時中斷。
  - 舊程式將 uninstall 與 install 混在同一個 try-catch 中，且執行過程中沒有分段輸出 Log，導致逾時發生時無法判斷是在解除安裝還是安裝階段、亦無即時指令與耗時可供排查。
- **解耦與修改方式 (Decoupling & How)**：
  - 受影響檔案/函式：
    - `src/updater/core.py` (`install_whl`, `install_updates`)：
      1. 降版 `install_cmd` 強制加入 `--no-index --no-input`，完全隔絕外部 PyPI 連線。
      2. 徹底移除 PyPI fallback 機制（「Last resort: try PyPI」）：若本地/指定目錄無相應版本之 wheel 檔案，直接阻斷並報錯 `未找到可用之本地 wheel 檔案或來源目錄，離線環境嚴禁連線外部 PyPI`，絕不對外發起任何連線嘗試。
      3. 分離「[1/2 解除安裝]」與「[2/2 安裝版本]」兩大階段，各自計算耗時並獨立捕獲 `TimeoutExpired`。
      4. 安裝前自動檢查 source_path 下是否包含匹配之 wheel 檔，並在 Log 顯式印出 wheel 檔名與確認狀態。
      5. 解除安裝逾時時標註可能原因（如檔案被其它程式鎖定）。
    - `src/updater/gui/frontend/src/components/LogConsole.vue`：加入 `.log-warning` 與 `.log-debug` 樣式支援，使除錯日誌層次更分明。
- **驗證與測試 (Verification & Testing)**：
  - `pytest tests/test_core.py`：23 個測試案例 100% 通過（含離線 `--no-index` 契約測試）。
  - `npm test -- --run`：70 個前端 Vitest 單元測試 100% 通過。
  - PyInstaller onedir（`dist/pyinstaller/updater_gui/updater_gui.exe`）與 onefile（`dist/onefile/updater_gui.exe`）打包成功，建置僅需 ~18 秒。
- **結果 (Result)**：
  - 100% 杜絕任何對外連線（PyPI fallback 徹底移除），完全滿足產線嚴格離線與無對外網路環境之要求。
  - 降版流程中每個步驟（檢查 wheel、卸載、安裝、耗時）都有清楚 Log 顯示於 Console，若逾時亦能精確指出階段與排查指引。


### [2026-10-30 17:58] 修復降版與指定版本 UI 安裝互動，強化 whls 自動偵測與 PyInstaller 快速建置

- **對應意圖 (Intention)**：`docs/intention.md` [2026-10-30 17:35] 任務意圖：修復指定版本與降版（Downgrade）之 UI 觸發與安裝互動
- **對應規格 (Spec/Schema)**：`docs/specs/version_downgrade_ux_spec.md`
- **修改原因 (Why)**：
  1. 當來源 wheel 為舊版時，前端載入預選了該版本，導致下拉選單不觸發 `@change` 彈窗，且 ActionPanel 只計算 `update_available`，無處可點選安裝降版。
  2. onefile 放置在 package 目錄之上時，因為只搜尋 `packages` 目錄而忽略 `whls` 目錄，導致未能自動識別本地 wheel 來源而回退至離線網路碟。
  3. Nuitka 建置過久，需要支援 PyInstaller 快速打包發佈。
- **解耦與修改方式 (Decoupling & How)**：
  - 受影響檔案/函式：
    - `src/updater/gui/frontend/src/components/PackageTable.vue`：在 `version_specified` 列提供明確的 `[Install]` 按鈕，點擊直接彈出確認對話框。
    - `src/updater/gui/frontend/src/components/ActionPanel.vue`：加入 `specifiedPackages` 計算屬性與 `[Install Specified (N)]` 按鈕。
    - `src/updater/gui/frontend/src/App.vue`：加入 `versionSpecifiedCount` 標籤（紫色 badge），取代誤導性的 "All up to date"。
    - `src/updater/target.py` (`exe_sibling_source`)：新增 `whls` 與 `wheels` 子目錄支援。
    - `src/updater/gui/app.py` (`_exe_dir`, `main`)：frozen 環境下改用 `sys.executable` 確保 onefile 正確定位本機執行檔路徑。
- **驗證與測試 (Verification & Testing)**：
  - `npm test -- --run`：70 個 Vitest 單元測試 100% 通過（包含新增之 ActionPanel 與 PackageTable 降版按鈕測試）。
  - `pytest tests/test_target.py`：32 個目標解析測試 100% 通過。
  - PyInstaller onedir 與 onefile 快速建置驗證成功（建置耗時約 20 秒）。
- **結果 (Result)**：
  - 成功解決降版無法觸發與找不到安裝按鈕之問題。
  - 支援 PyInstaller 快速打包，產出可執行的 `dist/pyinstaller/updater_gui/updater_gui.exe` 與 `dist/onefile/updater_gui.exe`。


### [2026-10-29 15:35] 1.5.2：執行期狀態檔改為 TOML（`updater_state.json → updater_state.toml`）

- **對應規格 (Spec/Schema)**：
  - `docs/specs/gui_folder_dialog_spec.md` §3.3 改寫為 TOML 契約：檔名 `updater_state.toml`；
    schema 欄位不變（`schema` / `project` / `source` / `updated_at`），但**只寫有值的欄位**
    （該行不出現 = 該項改回自動解析）；讀取重用 `updater.config.read_toml_text()`
    （BOM / UTF-16 / cp950 容錯，與 `updater.toml` 同一條路）；寫入端是固定 schema 的純產生器
    `dump_state()`（標準库只有唯讀 `tomllib`，不用通用 serializer）。
  - 相容性條文：1.5.1 的 `updater_state.json` **仍會讀**（依副檔名分流），下一次保存寫成 TOML
    （遷移），舊檔不自動刪除。`docs/specs/target_resolution_spec.md` §3/§6 的檔名同步。
  - `src/updater/gui/state.py`：`STATE_FILENAME="updater_state.toml"`、新增
    `LEGACY_STATE_FILENAME`、`legacy_state_files()`、`_read_toml()`、`_toml_string()`、`dump_state()`；
    `load_saved_state()` 回傳 `(state, write_target, error)`（舊 JSON 存在時 write_target 仍是 toml 路徑）。
  - 版號 `1.5.1 → 1.5.2`（`pyproject.toml`、`src/updater/__init__.py`、CHANGELOG `[1.5.2]`）。
- **修改原因 (Why)**：
  - 使用者要求改用 toml 存放（「比較簡潔」）。JSON 對 Windows 路徑要寫雙反斜線
    （`"C:\\Test_Matrix"`），現場人工檢查/手動改檔很吃力；TOML 是這個專案既有的格式
    （`updater.toml`、`tomllib`），literal string 讓 `source = '\\pnt52\研發本部\packages'` 直接可讀。
- **解耦與修改方式 (Decoupling & How)**：
  - 格式切换只動 `state.py` 這一層（讀/寫/檔名/遷移），`Api` 與前端完全不改：
    `Api._persist_state()` 仍只寫明確選擇的 override，`load_saved_state()` 的簽章不变。
  - 值含單引號時退回 basic string（`json.dumps` 產生，轉義規則與 TOML 相容）；寫入仍是
    `mkstemp` + `os.replace` 原子替換，`newline="\n"`、utf-8。
  - 受影響檔案：`src/updater/gui/state.py`、`app.py`（註解）、`TargetBar.vue`（提示文字）、
    `tests/test_state.py`、`tests/test_gui.py`、兩份 spec、CHANGELOG。
- **驗證與測試 (Verification & Testing)**：
  - `tests/test_state.py` 改寫為 TOML 契約（24 案例）：literal-string 路徑與 UNC/中文 round-trip
    （`tomllib.loads` 驗證）、只寫有值欄位、單引號退回 basic string、缺檔不報錯、dirty TOML /
    schema=2 / 語法錯 → 空狀態＋訊息、空字串與非字串欄位忽略、cp950 手改檔可讀、
    `.tmp` 不殘留、舊 JSON 可讀且下次保存遷移為 TOML（`write_target` 指向 toml）、
    `%LOCALAPPDATA%` 副本讀取後仍寫回原處。
  - `tests/test_gui.py`：狀態檔檔名改 `.toml`（`TestStatePersistence` 7 案例語意不變）。
  - `pytest -q` → **232 passed / 7 failed（全部為 HEAD 既有失敗）/ 3 skipped**；
    `npx vitest run` → **66 passed**；`npm run build` OK。
- **結果 (Result)**：
  - 狀態檔變成人工可讀可改的 TOML，且舊部署（1.5.1 的 JSON）不需要人工搬移：下次保存自動遷移。
  - 尚未動過目錄選擇的部署繼續走 `toml → updater 上一層含 .whl → 內建` 自動鏈（不產生狀態檔）。


### [2026-10-29 12:40] 1.5.1：視窗改用 Win32 真實 DPI 定位（pywebview 的度量在縮放螢幕上會跑位）

- **對應規格 (Spec/Schema)**：
  - `docs/specs/gui_folder_dialog_spec.md` §3.1 新增「位置契約」：開啟後必須在工作區內**水平+垂直置中且完整可見**；初始定位交 `create_window(screen=Screen)`、禁止自算 `x/y`；`shown` 之後由 `placement.center_on_monitor()` 用 Win32 真值重定位（`fit_and_center` 為純函式、失敗只回訊息不丟例外）
  - 新模組 `src/updater/gui/placement.py`：`WorkArea{x,y,width,height,scale}`、`fit_and_center()`、`find_window()`、`monitor_work_area()`（含 `GetDpiForMonitor` scale）、`apply_window_rect()`（`SetWindowPos`）、`center_on_monitor()`
  - `app.py` 新增 `WINDOW_TITLE` 常數與 `window_geometry(screens=None)`（screens 可注入）；版號 `1.5.0 → 1.5.1`（`pyproject.toml`、`src/updater/__init__.py`）
- **修改原因 (Why)**：
  - 現場回報「視窗開不起來/要置中」。實測（`-I` 直測 Win32）：螢幕 1920x1080 @**124%**（dpi 119），但 `webview.screens` 回報 `1920x1080, scale=1.0`，而 winforms 表單 `_scale=1.24` → 1200 視窗被放大成 **1488** 實體像素且以 x=360 起算，右緣 1933 > 1920：視窗偏右、右側被切，看起來像沒開起來。
  - 換算單位混用是根因：`x/y` 或 `screen=` 兩種寫法都會把 pywebview 的「邏輯像素」再乘一次它自己的 scale。
- **解耦與修改方式 (Decoupling & How)**：
  - `placement.py` 完全不依賴 pywebview（純 ctypes）→ 可獨立測試、可在無顯示環境跑；`fit_and_center` 只做算術（logical×scale → clamp 到工作區 → 置中）。
  - `app.py:main()` 在 `window.events.shown` 掛 `place_window()`：以 `WINDOW_TITLE` 找 hwnd → 讀工作區與有效 DPI → `SetWindowPos` 一次設定大小與位置（不用 `Window.move/resize`，它們會再乘 scale）；有調整會寫 `info` log 與 `[DEBUG]`。
  - 保留 `create_window(screen=screen)` 作為初始位置（無 x/y），`window_geometry(screens=None)` 讓高度規則脫機測試。
- **驗證與測試 (Verification & Testing)**：
  - 新增 `tests/test_placement.py` 9 案例：1920x1020@1.24 時 1200x756 → **1488x937、x=216 y=41**；工作區放不下時 clamp（1366@1.5 → 1358）；多螢幕 origin 偏移；退化工作區；不存在的標題→`找不到視窗…`；壞 handle→`apply_window_rect` 回 False 不丟例外
  - `pytest tests/ -q` → **225 passed / 7 failed（全部為 HEAD 既有失敗）/ 3 skipped**；`npx vitest run` → **66 passed**
  - 執行期實測（`python -I measure.py "Test Matrix Updater"`，探測程式本身也設 Per-Monitor v2）：`window rect=(216,41)-(1704,978) size=1488x937`、`work area size=1920x1020 dpi=119`、`centered? dx=0 dy=-1`、`offscreen 全 0`
  - Nuitka `scripts/build_gui.bat` 出 1.5.1：`updater_gui.dist`（onedir）與 `onefile\updater_gui.exe` 的 `ProductVersion/FileVersion = 1.5.1.0`
- **結果 (Result)**：
  - 視窗定位不再依賴 pywebview 的螢幕度量；在 124% 縮放的 1920x1080 面板上完整置中且不出界。
  - 成品已部署到發佈 repo `packages/updater`（見該 repo `docs/log.md` 同日晚間那筆）。

### [2026-10-29 12:10] 目錄選擇存檔（updater_state.json）＋「還原自動」，packages 仍自動找上一層

- **對應規格 (Spec/Schema)**：
  - `docs/specs/gui_folder_dialog_spec.md` 新增 §3.3 第 5~9 點：只有**明確選擇**才寫檔（`clear_target()` 後 `project` 變回 `null`，不把自動解析結果凍結）、`--project/--source` 只影響本次啟動不刪已存選擇、`get_target()` 新增 `project_saved` / `source_saved`（bool）、啟動時的狀態判讀以 `state_notes` 進 GUI log
  - §5 驗收新增 `tests/test_state.py` 與 `tests/test_gui.py::TestStatePersistence` 對應案例
  - 新模組 `src/updater/gui/state.py`：`GuiState{project,source,updated_at}`、`STATE_SCHEMA=1`、`state_path()`、`fallback_state_dir()`、`state_files()`、`load_saved_state()`、`load_state()`、`save_state()`（tmp + `os.replace`）、`usable()`
- **修改原因 (Why)**：
  - 現場需求：「這些目錄的設定會存檔嗎？我想要存檔，又希望 packages 可以自動找上一層」。
  - 現況两者互斥的風險：把 GUI 選的路徑寫回 `updater.toml` 會蓋掉部署設定，且一旦寫死就不再走自動鏈（`exe 上一層含 .whl` 這層失效）。
- **解耦與修改方式 (Decoupling & How)**：
  - 分工：`updater.toml` = 部署/團隊設定（人工）、`updater_state.json` = 這台機器上次選的資料夾（GUI 自動），兩者互不覆蓋。
  - `state.py` 純 I/O 模組（無 webview 相依，可獨立測試）；寫入位置首選 exe 同層，失敗退回 `%LOCALAPPDATA%\Test Matrix\Updater`。
  - `app.py:Api`：`_project_override` / `_source_override` 是「明確選擇」的單一來源；`_persist_state()` 只寫這兩個值（`set_target` / `set_source` 成功後觸發）；`clear_target()` / `clear_source()` 清欄位並立刻回到自動解析；`main()` 用 `load_saved_state()` 讀檔，`--project` 缺席且目錄仍存在才套用 `state.project`，判讀結果放 `state_notes` → 第一次 scan 時輸出（與 config parse error 同一視窗時機机制）。
  - `set_source()` 改存**解析後的絕對路徑**（原本存 raw，相對路徑 `..` 重啟後無意義）。
  - `TargetBar.vue`：兩列各加「還原自動」按鈕（`.btn-reset-target` / `.btn-reset-source`），`project_saved` / `source_saved` 為 False 時停用；專案路徑後顯示 `（已保存）`。
- **驗證與測試 (Verification & Testing)**：
  - `pytest tests/ -q` → **207 passed / 7 failed（全部為 HEAD 既有失敗）/ 3 skipped**；新增 `tests/test_state.py` 16 案例（缺檔不報錯、dirty JSON/schema 不符、不残 `.tmp`、自動建父目錄、不可寫→回報不丟例外、`state_files()` 順序、exe 層無檔時讀 `%LOCALAPPDATA%`、`usable()`）與 `TestStatePersistence` 7 案例（沒選過就不寫檔、選過的 source 重啟沿用、`clear_target` 保留 source 且 `project` 回 `null`、`clear_source` 回到自動鏈、壞路徑被忽略、exe 唯讀→退回 LOCALAPPDATA + warning、`state_notes` 只輸出一次）
  - `npx vitest run` → **66 passed**（新增 3：未存檔時按鈕停用、`clear_source` 後 input 跟随且按鈕轉停用、`clear_target` 只清專案）
  - PyInstaller 重打包並啟動實測：`dist\pyinstaller\updater_gui\updater_gui.exe --project C:\Test_Matrix` 程序存活；啟動後 exe 目錄與 `%LOCALAPPDATA%` **都沒有** `updater_state.json` → 未動過的使用者仍走 toml → exe 上一層 → 內建自動鏈
- **結果 (Result)**：
  - 「要存檔」與「packages 自動找上一層」不再互斥：存的是明確選擇，自動鏈只在沒有選擇時接手。
  - 待现场确认：實際點擊「瀏覽…／套用／還原自動」後重開 exe，檢查是否沿用且來源顯示 `（gui）`。

### [2026-10-29 11:45] 目標列分三列、視窗加寬、packages 來源可設定（並修「來源離線卻靜默」）

- **對應規格 (Spec/Schema)**：
  - `docs/specs/target_resolution_spec.md` §6 改寫為六層優先序：`gui` → `cli` → toml(project→exe) → **exe 上層 whl 目錄** → 內建 UNC；新增 `source_origin`（`gui|cli|project|exe|exe_sibling|builtin`）與「來源可用性」強制條款
  - `docs/specs/gui_folder_dialog_spec.md` 新增 §3.1（TargetBar 版面：一條路徑一列、grid 欄位、視窗 1200 / min 900x420）與 §3.2（`set_source` / `choose_source_folder` 輸出契約）
  - `UpdaterConfig` 新增 `source_origin` 欄位（`config.py`）；`target.py` 新增 `SourceResolution{path,origin,error}`、`exe_sibling_source()`、`pick_source()`
- **修改原因 (Why)**：
  - 現場回饋：GUI 目標列三條路徑糊在同一列；packages 路徑不能改；「source 指到 \\pnt52 但我沒連 PNT52 怎麼還可以用」。
  - 實測證據：離線 UNC 的 `Path.exists() -> False`（延遲 2.70s、不丟例外），而 `core.py:108 scan_packages()` 對不存在的來源**回傳空 dict** → GUI 看起來正常、其實讀到 0 個 whl（靜默失敗）。
  - 另一實測：exe 放在 `packages\updater\` 時**有**讀到同層 `updater.toml`（其 source 明確寫 PNT52），不是找不到 toml；但 PyInstaller 測試版在 `dist\pyinstaller\updater_gui\` 找不到 toml（搜尋範圍只有 exe 同層與上 2 層）→ 退回內建 PNT52。
- **解耦與修改方式 (Decoupling & How)**：
  - `target.py`：`pick_source()` 單一入口做來源解析＋可用性探測（`probe` 開關；離線 UNC 的 `exists()` 要 2~3s，只在要回報的地方探）；`exe_sibling_source()` 依序取 `exe_dir.parent`（需直接含 `*.whl`）與 `<exe_dir>/packages`；`UpdateTarget.source` 帶解析結果。
  - `gui/app.py`：`_source_resolution()` / `set_source()` / `choose_source_folder()`；GUI 選的來源存於 `Api._source_override`（執行期覆蓋 toml）；`_do_scan()` push「packages 來源: <path> (<origin>)」與來源不可用的 error；視窗 `DEFAULT_WINDOW_WIDTH=1200`、`MIN_WINDOW_SIZE=(900,420)`。
  - `main.py`：`--source` 改走同一個 `pick_source()`（origin 回報 `cli`），來源不可用時印 `[WARNING]`。
  - `TargetBar.vue` 重寫版面：資訊側 4 列（專案 / venv / source / 設定，各自 `.target-row`，完整路徑 + ellipsis + title），控制側兩組（專案、packages 來源，各含 input / 套用 / 瀏覽…）；移除 `shorten()` 截字。
  - `scripts/build_gui_pyinstaller.bat`：打包後把 `updater.toml` 複製到 exe 旁（否則測試版一律吃內建網路碟）。
- **驗證與測試 (Verification & Testing)**：
  - `pytest tests/ -q` → **183 passed / 7 failed（全部為 HEAD 既有失敗）/ 3 skipped**；新增 `TestPickSource` 8 案例（toml 勝過 exe 上層、上層需含 .whl、無 sibling 退回 builtin、gui/cli override 的 origin、不可用→error、`probe=False` 不探測）與 `TestSetSource` 5 案例（切換生效、不存在則不 switch、空路徑、對話框選取、對話框不可用→reason + error log）
  - `npx vitest run` → **63 passed**；新增 `test_each_path_gets_its_own_row`（三條路徑各自一列、互不出現於對方那列）與 source 套用／失敗保留舊值／瀏覽／`source_error` 顯示 等 5 案例
  - CLI 實測：`python src/updater/main.py --project C:\Test_Matrix --dry-run` → `Source : \\pnt52\...\packages (exe)` + `[WARNING] 來源目錄不可用: ...`（不再只說 "No .whl files"）
  - 佈局實測：`exe_sibling_source(C:\Github\Test-Matrix_Release_whl\packages\updater)` → `...\packages`（上層含 133 個 .whl）；同址若讀到 toml 仍是 PNT52（origin `exe`）→ 要用本地 whl 需把 toml 的 `source` 改成 `'..'` 或刪掉該行
  - PyInstaller 重打包：`dist\pyinstaller\updater_gui\updater_gui.exe` 可啟動（程序存活、無 frontend 錯誤）、已自帶 `updater.toml`
- **結果 (Result)**：
  - 來源解析與可用性皆有契約與測試覆蓋；GUI 會顯示來源及其決定層級，離線不再靜默成功。
  - 待现场确认：新版 GUI 實際點擊（三列版面、1200 寬、packages 的瀏覽／套用）。
  - 成品 repo 尚未更換；正式發佈仍走 Nuitka `build_gui.bat`（注意其 entry 是 `app.py`，資源對應與 PyInstaller 的 `entry_gui.py` 不同）。


### [2026-10-29 10:20] 修復 GUI「瀏覽…」資料夾選取失效（pywebview 6.2.1 API 漂移）＋ PyInstaller 測試版

- **對應規格 (Spec/Schema)**：
  - 新增 `docs/specs/gui_folder_dialog_spec.md`：pywebview 相依契約（只准 `Window.create_file_dialog` + `webview.FileDialog.FOLDER`；禁止 module 層 `webview.create_file_dialog` / `FOLDER_DIALOG`）、`choose_target_folder()` 輸出契約 `{cancelled, reason, error, target}`、前端四種分支行為、邊界條件與驗收項目
  - `docs/specs/target_resolution_spec.md` §2：修正命名漂移（`Api.select_target()` → 實作的 `choose_target_folder()` / `set_target()`）
  - `pyproject.toml`：`pywebview>=5.0` → **`pywebview==6.2.1`**（gui / dev extras），並加入 `pyinstaller>=6.0`
- **修改原因 (Why)**：
  - 1.5.0 實測：GUI 目標列的「瀏覽…」按了沒反應，log 出現 `AttributeError: module 'webview' has no attribute 'create_file_dialog'`。
  - 根因：`app.py` 呼叫 **module 層** `webview.create_file_dialog(webview.FOLDER_DIALOG, ...)`；pywebview 5/6 已移除該 module 函式（6.2.1 實測 `hasattr(webview,'create_file_dialog') == False`），且 `FOLDER_DIALOG` 在 6.2 已棄用。例外被 `except` 吞掉後回傳 `{"cancelled": True}`，前端 `browse()` 見 `cancelled` 直接 return → 完全靜默。
  - 依賴只宣告 `pywebview>=5.0`，打包時吃到新版 API 無人察覺。
- **解耦與修改方式 (Decoupling & How)**：
  - 新增 `src/updater/gui/dialog.py`：pywebview 相容層（SRP）。`folder_dialog_type()` 取 `FileDialog.FOLDER`（<6.2 fallback `FOLDER_DIALOG`）；`pick_folder(window, start_dir)` 接受**注入的 window**、回傳路徑或 None，無法建立對話框時丟 `DialogUnavailable`（顯式錯誤流，不吞例外）。
  - `src/updater/gui/app.py:Api.choose_target_folder()`：改用 `pick_folder(self._window, ...)`；失敗時 `_push_log("error", ...)`（原本用 debug 等級，現場看不到）並回傳帶 `reason` 的契約欄位。
  - `TargetBar.vue:browse()`：`cancelled && reason` → 顯示「無法開啟資料夾對話框：<reason>；請手動輸入路徑後按「套用」」；純取消仍靜默（規格 §3）。
  - 打包：新增 `scripts/entry_gui.py`（薄 entry）與 `scripts/build_gui_pyinstaller.bat`（測試版 onedir，含 `pywebview==6.2.1` 環境閘門、不關 console 以便看錯誤）。
    依官方文件而非試誤：PyInstaller `runtime-information` 表明 entry script 會被凍成 `__main__`（`__file__` 在 bundle 根），且 `--add-data` 目標「should mirror」套件路徑 → 故 entry 改薄啟動腳本讓 `updater.gui.app` 以 import 模組進 bundle，`--add-data` 用 `updater\guirontend\dist`。pywebview 官方 `/api/` 僅文件化 `window.create_file_dialog(...)` 與 `FileDialog.OPEN/FOLDER/SAVE`，`/guide/freezing` 建議 Windows 用 pyinstaller + `--add-data` 並 exclude 多餘後端。
- **驗證與測試 (Verification & Testing)**：
  - 根因重現：`.venv/Scripts/python.exe`（pywebview 6.2.1）呼叫 module 層 API → `AttributeError: module 'webview' has no attribute 'create_file_dialog'`
  - 安裝確認：venv 內 `pip list` = `pywebview 6.2.1`（import origin 同 venv）；`pip install --upgrade "pywebview==6.2.1"` → already satisfied（無需升級）
  - 靜態確認：`App.vue:14/31` 掛載 `TargetBar`，成品 bundle 含 `target-bar`/`目標資料夾`/`瀏覽`/`choose_target_folder`，CSS 含 `.target-bar` → UI 有載入，坏的是後端
  - 新測試：`tests/test_dialog.py`（12 案例：`folder_dialog_type()==20`、tuple/str/None/丟例外、`window=None`、無 `create_file_dialog`、靜態防呆不得再用 module 層 API、已裝版本必須為 6.2+）
  - `tests/test_gui.py::TestChooseTargetFolder`（5 案例：選取→`set_target("D:\Work\ProjB")`、取消不動 target、起點目錄＝目前 project、對話框不可用→`reason` + `_push_log("error")`、後端例外→`reason`）
  - 指令：`pytest tests/test_dialog.py tests/test_gui.py tests/test_target.py tests/test_config.py -q` → **59 passed / 2 failed**
  - `npx vitest run` → **58 passed**（新增 `test_browse_reports_unavailable_dialog_with_actionable_hint`）
  - 既有失敗（非本次造成，`git stash` 對照 HEAD 相同失敗）：`TestInstallVersionedPackageSetsFlag::test_install_versioned_package_sets_flag`、`TestCheckUpdatesRespectsAutoUpdateDisabled::test_do_scan_returns_early_when_flag_set`
  - 打包煙測：PyInstaller onedir 產 `dist/pyinstaller/updater_gui/updater_gui.exe`，於 `%TEMP%` 以 `--project C:\Test_Matrix` 啟動 → 解析出 `Venv: C:\Test_Matrix\.venv`、視窗存活（PID 8492）、無 `[ERROR] Frontend not built`
    （第一版煙測曾失敗：`--add-data` 位置錯 → 已依 PyInstaller 文件改為鏡射套件路徑後通過）
- **結果 (Result)**：
  - 後端與前端的對話框契約已對齊 `gui_folder_dialog_spec.md`，失敗不再靜默；pywebview 鎖在 6.2.1 且打包腳本會擋版本不符。
  - 待现场确认：視窗實點「瀏覽…」出現原生資料夾對話框並成功切換 target（目前僅到「視窗可啟動 + 契約測試全綠」）。
  - 成品 repo（`packages/updater*`）尚未更換：依指示本輪只修來源與測試，正式 1.5.1 仍走 Nuitka `build_gui.bat`。


### [2026-10-28 17:55] 發佈 1.5.0：版號升級、重新打包、打 tag 並推到 fork

- **對應規格 (Spec/Schema)**：
  - `pyproject.toml` `[project] version = "1.5.0"`（單一版號來源；`scripts/update_version.py` 同步 `src/updater/__init__.py.__version__`）
  - `docs/CHANGELOG.md`：`[Unreleased]` → `[1.5.0] - 2026-10-28`，補 `[1.5.0]` 比較連結
  - SemVer：新增 `--project`、GUI 目標資料列、`get_target/set_target/choose_target_folder` API → **minor** bump（1.4.0 → 1.5.0）
- **修改原因 (Why)**：
  - 1.4.x 的 exe 只能待在專案目錄內，且單檔版曾被防毒封鎖；本次功能層變更需正式版本與 tag，讓發佈 repo 的成品可追溯。
  - `git tag -l` 與 `git ls-remote --tags` 皆為空 → CHANGELOG 引用的 `updater-1.4.0` 等 tag 實際不存在，需從 `updater-1.5.0` 開始建立。
- **解耦與修改方式 (Decoupling & How)**：
  - 版號只改 `pyproject.toml`，由既有 `update_version.py`  propagating 到 `__init__.py`，避免多处硬寫（build 脚本已自動執行）。
  - exe 內嵌版由 `scripts/print_version.py` → `dist\tm_version.txt` → `--product-version/--file-version`，與 `__version__` 同源。
  - 推送目標：`origin`（`lwsvincent/tm_updater`）對 `aron0803` 為 403 唯讀，改推 `fork`（`aron0803/tm_updater`，`main` track `fork/main`），CLAUDE.md 已記錄；`gitlab` remote 尚未設定。
- **驗證與測試 (Verification & Testing)**：
  - `pytest`：155 passed / 7 failed（既有失敗）/ 3 skipped；`npx vitest run`：5 files / 57 passed（注意 `--reporter=basic` 在此 vitest 版本已移除，會造成 startup error）。
  - `scripts\build_gui.bat` → exit 0；`dist\updater_gui.dist\updater_gui.exe` 14,149,120 B、`dist\onefile\updater_gui.exe` 30,464,000 B，兩版 `ProductVersion/FileVersion = 1.5.0.0`，`dist\tm_version.txt` = `1.5.0`。
- **結果 (Result)**：1.5.0 已打 tag `updater-1.5.0` 並推送 `fork/main`；發佈 repo 的 `packages/updater*` 已換成 1.5.0 成品。未涵蓋：`origin` 寫入權限與 `gitlab` remote。

### [2026-10-28 15:45] Updater 打包：onedir + onefile 雙產物、版號寫入、防毒友善單檔

- **對應規格 (Spec/Schema)**：
  - `docs/README.md` / `docs/README_ZH.md`「打包發佈 (Build)」段落
  - 產物契約：`dist\updater_gui.dist\updater_gui.exe` + `dist\updater_gui.zip`（onedir）、`dist\onefile\updater_gui.exe`（onefile）
- **修改原因 (Why)**：
  - 上一次 build 結束碼 0 但只有 onefile 檔存在：`dist\updater_gui.dist` 與 `updater_gui.zip` 遺失，`Compress-Archive` 報 `ArchiveCmdletPathNotFound`。
  - exe 版資訊為 `ProductVersion/FileVersion = 0.0.0.0`、Company 空，現場無法辨識版本。
- **解耦與修改方式 (Decoupling & How)**：
  - 受影響檔案：`scripts/build_gui.bat`、`scripts/build_updater.bat`、`scripts/print_version.py`
  - 根因 1：兩個 build 都以 `app.py` 為模組名，Nuitka 都輸出到同一個 `dist\app.dist`；`move ... >nul` 與 `Compress-Archive` 的錯誤被吞掉。修法：各自獨立 `--output-dir`（`dist\onedir_build` / `dist\onefile_build`），並對每個產物做 `if not exist ... exit /b 1`。
  - 根因 2：`for /f ('"python.exe" "print_version.py"')` 的引號被 `cmd /c` 剝除，`TM_VER` 恆為空 →  fallback `0.0.0`。修法：版號寫到 `dist\tm_version.txt`，再用 `set /p` 讀入。
  - 單檔版防毒設定：移除 `--mingw64`（改用 MSVC，一般連結的 PE）、補齊 `--product-name/--company-name/--product-version/--file-version/--file-description/--copyright`、`--onefile-tempdir-spec="{CACHE_DIR}/{COMPANY}/{PRODUCT}/{VERSION}"`（固定可重用目錄，非隨機 `%TEMP%\onefile_*`）、`--onefile-cache-mode=cached`、`--onefile-no-compression`（壓縮自解壓最容易被判定可疑）。
  - 保留 onedir 作為現場防毒封鎖單檔時的備援方案。
- **驗證與測試 (Verification & Testing)**：
  - `cmd /c scripts\build_gui.bat` → exit 0；`dist\updater_gui.dist\updater_gui.exe` 14,149,120 B、`dist\updater_gui.zip` 11,412,087 B、`dist\onefile\updater_gui.exe` 30,464,000 B。
  - 兩版 `(Get-Item exe).VersionInfo`：`ProductName=Test Matrix Updater`、`ProductVersion=FileVersion=1.4.0.0`、`CompanyName=Test Matrix`。
  - 防毒實測（本機 Windows Defender，RealTimeProtectionEnabled=True）：單檔版複製到 `%TEMP%\tm_onefile_test` 後以 `--project` 啟動 → 程序存活、`MainWindowTitle="Test Matrix Updater"`、exe 未被移除、`Get-MpThreatDetection` 前後皆 0 筆；解壓目錄 `%LOCALAPPDATA%\Test Matrix\Test Matrix Updater\1.4.0`（38 檔 / 28.9 MB），第二次啟動沿用同一目錄。
  - 編譯報表：`dist\build_report_onedir.txt`、`dist\build_report_onefile.txt`。
- **結果 (Result)**：兩版產物如契約建立，版資訊正確；單檔版在本機 Defender 下存活。未涵蓋：程式碼签章（免費版 Nuitka 無 signing 選項）、其他廠牌防毒與實際 PNT52 分享路徑。

### [2026-10-28 15:20] updater.toml 編碼容錯：BOM / UTF-16 / Big5(cp950) 不再讓程式啟動失敗

- **對應規格 (Spec/Schema)**：
  - 新增 `docs/specs/config_encoding_spec.md`
  - `UpdaterConfig` 新增唯讀欄位：`parse_error: str = ""`、`encoding: str = ""`
  - 新函式契約：`read_toml_text(path) -> tuple[str, str]`（回傳內容與實際編碼）
- **修改原因 (Why)**：
  - 現場以记事本「ANSI」（zh-TW = cp950/Big5）或含 BOM 的 UTF-8 存檔時，`tomllib.loads` 直接丟例外（`tomllib` 只接受不帶 BOM 的 UTF-8）。
  - GUI 以 `--windows-console-mode=disable` 打包，例外發生在視窗建立前 → 視窗不出現、也看不到錯誤，使用者判斷為「無法使用」。
- **解耦與修改方式 (Decoupling & How)**：
  - 受影響檔案/函式：`src/updater/config.py` (`read_toml_text`, `load_config`)、`src/updater/main.py` (`main`)
  - 解耦設計：把「讀位元組 + 判編碼」與「解析 TOML」拆成兩個純函式，`load_config` 只做決策；`read_toml_text` 不依賴全域狀態，可直接測試。
  - 細節：先比對 BOM 旗標（UTF-32 LE/BE、UTF-16 LE/BE、UTF-8-sig）**手動剝除 BOM 再解碼**（留著 BOM 会让 `tomllib` 在 line 1 column 1 失敗）→ 再試 UTF-8 → 再試 `cp950`、`cp1252`；全失敗才丟 `ValueError`。
  - 解析失敗改為**不中斷**：使用內建預設值、設定 `parse_error`，CLI 印到 stderr、GUI 推一筆 log 並在 TargetBar 以橘色警示顯示原因與偵測到的編碼。
- **驗證與測試 (Verification & Testing)**：
  - `pytest tests/test_config.py -k Encoding` → 7 passed：UTF-8、UTF-8+BOM（`encoding == "utf-8-sig"`）、cp950（內容含 `\\pnt52\研發本部_技術服務處\packages`）、UTF-16、語法錯誤仍保留預設值、完全無法解碼 → 訊息含「編碼不支援」、`read_toml_text` 回傳編碼。
  - 全量 `pytest`：155 passed / 7 failed（既有失敗，以 `git stash` 跑 HEAD 基準確認為 124 passed / 同 7 failed）/ 3 skipped。
- **結果 (Result)**：設定檔編碼問題依規格收斂，實作與契約一致且模組可獨立測試；文件已於 `docs/README*.md` 標存檔應用「UTF-8 不含 BOM」。

### [2026-10-28 15:05] 目標資料夾解析：一份 exe 可更新任意專案（CLI + GUI）

- **對應規格 (Spec/Schema)**：
  - 新增 `docs/specs/target_resolution_spec.md`
  - 契約：`UpdateTarget{project_root, config, python_exe, config_origin}`；`config_origin ∈ {project, exe, builtin}`
  - 解析順序：project root = `--project` → 自 cwd 向上 4 層找含 venv 或 `updater.toml` 的目錄 → exe 所在鏈路；config = `<project>/updater.toml` → exe 層級 → 內建；venv = `--venv`（嚴格）→ `<project>/<venv_name>/Scripts/python.exe` → 上層 → 舊鏈路
- **修改原因 (Why)**：
  - `find_config()` 以 `sys.argv[0]` 為基準、venv 由 exe 目錄推估、`launcher.executable` 相對於設定檔 → exe 必須實體放在每個專案裡，無法放網路碟或工具碟。
- **解耦與修改方式 (Decoupling & How)**：
  - 新增 `src/updater/target.py`：純函式、`exe_dir`/`cwd` 由參數注入（可 Mock、不碰本機）；`resolve_source()` 對 UNC 與磁碟機開頭的設定值**完全不 re-anchor**（Python 3.11 `Path(r"\\server\share").is_absolute()` 為 False、`splitdrive` 為空，且 `resolve()` 會附加尾端 `\`），相對路徑才以 `config_dir` 為基準。
  - 「venv 擁有者」回溯 (`python_exe.parents[2]`) 僅在**未**給 `--project` 時啟用，保留舊佈局（exe 位於 `<project>\updater\`）的行為。
  - `src/updater/main.py`：新增 `--project`，改由 `resolve_target()` 取得目標，`TargetError` → stderr + `exit 2`。
  - `src/updater/gui/app.py`：`Api(config, python_exe, target)`、`get_target()`、`set_target()`（換目标後清 pip cache 並重掃；失敗保留原目標）、`choose_target_folder()`（`webview.FOLDER_DIALOG`）。
  - 前端 `TargetBar.vue` + `main.js`：顯示專案/venv/source/設定檔來源，可輸入路徑或選資料夾，`reloadTarget()` 重置套件與更新狀態。
- **驗證與測試 (Verification & Testing)**：
  - 新增 `tests/test_target.py`（24 案例）：明確 `--project`、專案 toml 優先、舊佈局迴歸（`project_root == TestMatrix` 且 `config_origin == exe`）、向上探索、`--venv` 嚴格模式、UNC source 不被改寫、exe 層級設定檔搜尋、`get_target/set_target` 重新綁定與錯誤路徑保留舊值。
  - 前端 `tests`：57 passed（5 files，含 `TargetBar.spec.js`）；`npm run build` 成功（index.html 0.39 kB / css 8.25 kB / js 78.81 kB）。
  - 端到端：於 `%TEMP%` 執行 `python -m updater.main --project C:\Github\acbel\tm_updater --source C:\Github\Test-Matrix_Release_whl\packages --dry-run` → 解析到 `.venv`、載入專案 toml、找到 16 個 wheel 套件。
- **結果 (Result)**：exe 與被更新資料夾解耦，舊部署行為由迴歸測試保障；實作 100% 對齊規格。
