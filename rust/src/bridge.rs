use crate::config::UpdaterConfig;
use crate::core::{
    check_dependencies, check_updates, clear_pip_cache, fixable_missing, get_all_versions,
    get_installed_versions_batch, install_updates, repair_missing_dependencies, scan_packages,
    uninstall_package, PackageStatus, STATUS_UPDATE_AVAILABLE, UPDATABLE_STATUSES,
};
use crate::launcher::launch_executable;
use crate::state::{
    fallback_state_dir, load_saved_state, save_state, state_path, usable, GuiState,
};
use crate::target::{
    pick_source, resolve_target, SourceResolution, UpdateTarget, ORIGIN_EXE, ORIGIN_GUI,
};
use crate::VERSION;
use chrono::Local;
use pep440_rs::Version;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use tao::event_loop::EventLoopProxy;

#[derive(Debug)]
pub enum UserEvent {
    EvalJs(String),
    PickFolder {
        id: u64,
        kind: FolderKind,
    },
}

#[derive(Debug, Clone, Copy)]
pub enum FolderKind {
    Target,
    Source,
}

#[derive(Debug, Deserialize)]
pub struct IpcRequest {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub args: Vec<Value>,
}

pub const INIT_SCRIPT: &str = r#"
(function () {
  if (window.__tmBridgeInstalled) return;
  window.__tmBridgeInstalled = true;

  let nextId = 1;
  const pending = new Map();

  window.__tmResolve = function (id, value) {
    const entry = pending.get(id);
    if (!entry) return;
    pending.delete(id);
    entry.resolve(value);
  };

  window.__tmReject = function (id, err) {
    const entry = pending.get(id);
    if (!entry) return;
    pending.delete(id);
    entry.reject(new Error(err || 'IPC error'));
  };

  function callBackend(method, args) {
    return new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      window.ipc.postMessage(JSON.stringify({ id, method, args }));
    });
  }

  const apiMethods = [
    'get_target',
    'set_target',
    'clear_target',
    'choose_target_folder',
    'set_source',
    'clear_source',
    'choose_source_folder',
    'get_config',
    'get_packages',
    'get_versions',
    'check_for_updates',
    'run_update',
    'install_versioned_package',
    'uninstall_package',
    'launch_app',
  ];

  const api = {};
  for (const name of apiMethods) {
    api[name] = (...args) => callBackend(name, args);
  }

  window.pywebview = { api };

  window.addEventListener('DOMContentLoaded', () => {
    setTimeout(() => {
      window.dispatchEvent(new Event('pywebviewready'));
    }, 0);
  });
})();
"#;

pub struct AppState {
    exe_dir: PathBuf,
    config: UpdaterConfig,
    python_exe: Option<PathBuf>,
    target: Option<UpdateTarget>,
    auto_update_disabled: bool,
    config_error_logged: bool,
    source_override: Option<String>,
    project_override: Option<String>,
    state_file: PathBuf,
    state_notes: Vec<String>,
}

pub struct Backend {
    inner: Mutex<AppState>,
    op_lock: Mutex<()>,
    proxy: EventLoopProxy<UserEvent>,
}

impl Backend {
    pub fn new(
        exe_dir: PathBuf,
        project_arg: Option<&str>,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Arc<Self> {
        let (saved_state, state_file, state_err) = load_saved_state(&exe_dir);
        let mut notes = Vec::new();
        if !state_err.is_empty() {
            notes.push(state_err);
        }

        let project_override = if project_arg.is_none() && usable(saved_state.project.as_deref()) {
            saved_state.project.clone()
        } else {
            None
        };
        let source_override = if usable(saved_state.source.as_deref()) {
            saved_state.source.clone()
        } else {
            None
        };

        let effective_project = project_arg.or(project_override.as_deref());
        let cwd = std::env::current_dir().unwrap_or_else(|_| exe_dir.clone());
        let target = resolve_target(effective_project, &exe_dir, &cwd).ok();

        let (config, python_exe) = match &target {
            Some(t) => (t.config.clone(), t.python_exe.clone()),
            None => (UpdaterConfig::default(), None),
        };

        let state_file = if state_file.as_os_str().is_empty() {
            state_path(&exe_dir)
        } else {
            state_file
        };

        Arc::new(Self {
            inner: Mutex::new(AppState {
                exe_dir,
                config,
                python_exe,
                target,
                auto_update_disabled: false,
                config_error_logged: false,
                source_override,
                project_override,
                state_file,
                state_notes: notes,
            }),
            op_lock: Mutex::new(()),
            proxy,
        })
    }

    fn eval_js(&self, script: String) {
        let _ = self.proxy.send_event(UserEvent::EvalJs(script));
    }

    pub fn push_log(&self, level: &str, message: &str) {
        let ts = Local::now().format("%H:%M:%S").to_string();
        let payload = json!({
            "level": level,
            "message": message,
            "timestamp": ts,
        });
        self.eval_js(format!("window.addLogLine({payload})"));
    }

    fn push_packages(&self, statuses: &[PackageStatus]) {
        let payload = serde_json::to_string(statuses).unwrap_or_else(|_| "[]".to_string());
        self.eval_js(format!("window.updatePackages({payload})"));
    }

    fn source_resolution_locked(st: &AppState, probe: bool) -> SourceResolution {
        let cwd = std::env::current_dir().unwrap_or_else(|_| st.exe_dir.clone());
        let cfg_origin = st
            .target
            .as_ref()
            .map(|t| t.config_origin.as_str())
            .unwrap_or(ORIGIN_EXE);

        pick_source(
            &st.config,
            Some(&st.exe_dir),
            st.source_override.as_deref(),
            ORIGIN_GUI,
            cfg_origin,
            Some(&cwd),
            probe,
        )
    }

    fn build_target_payload(st: &AppState) -> Value {
        let source = Self::source_resolution_locked(st, true);
        let mut obj = json!({
            "project": "",
            "venv": "",
            "source": source.path.display().to_string(),
            "source_origin": source.origin,
            "source_error": source.error,
            "config": st.config.config_dir.display().to_string(),
            "config_origin": "",
            "config_error": st.config.parse_error,
            "encoding": st.config.encoding,
            "project_saved": st.project_override.is_some(),
            "source_saved": st.source_override.is_some(),
        });

        if let Some(t) = &st.target {
            let venv = t
                .python_exe
                .as_ref()
                .and_then(|p| p.parent())
                .and_then(|p| p.parent())
                .map(|p| p.display().to_string())
                .unwrap_or_default();

            let err = if t.python_exe.is_some() {
                ""
            } else {
                "找不到 venv，請指定正確的專案資料夾"
            };

            if let Some(map) = obj.as_object_mut() {
                map.insert("project".into(), json!(t.project_root.display().to_string()));
                map.insert("venv".into(), json!(venv));
                map.insert("config_origin".into(), json!(t.config_origin));
                map.insert("error".into(), json!(err));
            }
        } else if let Some(map) = obj.as_object_mut() {
            map.insert("error".into(), json!("未解析到目標資料夾"));
        }

        obj
    }

    fn persist_state_locked(&self, st: &mut AppState) {
        let state = GuiState {
            project: st.project_override.clone(),
            source: st.source_override.clone(),
            updated_at: String::new(),
        };
        let err = save_state(&st.state_file, &state);
        if !err.is_empty() {
            let fallback = fallback_state_dir().join(
                st.state_file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("updater_state.toml"),
            );
            let err2 = save_state(&fallback, &state);
            if !err2.is_empty() {
                self.push_log("warning", &format!("狀態未保存: {err2}"));
            } else {
                st.state_file = fallback.clone();
                self.push_log(
                    "warning",
                    &format!("exe 資料夾不可寫，狀態改存到 {}", fallback.display()),
                );
            }
        }
    }

    pub fn get_target(&self) -> Value {
        let st = self.inner.lock().unwrap();
        Self::build_target_payload(&st)
    }

    pub fn set_target(&self, project_path: &str) -> Value {
        let mut st = self.inner.lock().unwrap();
        let cwd = std::env::current_dir().unwrap_or_else(|_| st.exe_dir.clone());
        match resolve_target(Some(project_path), &st.exe_dir, &cwd) {
            Ok(target) => {
                let desc = target.describe();
                st.config = target.config.clone();
                st.python_exe = target.python_exe.clone();
                st.project_override = Some(target.project_root.display().to_string());
                st.target = Some(target);
                st.auto_update_disabled = false;
                st.config_error_logged = false;
                clear_pip_cache();
                self.push_log("success", &format!("目標資料夾: {desc}"));
                self.persist_state_locked(&mut st);
                json!({ "error": Value::Null, "target": Self::build_target_payload(&st) })
            }
            Err(e) => {
                self.push_log("error", &format!("目標設定失敗: {e}"));
                json!({ "error": e, "target": Self::build_target_payload(&st) })
            }
        }
    }

    pub fn clear_target(&self) -> Value {
        let mut st = self.inner.lock().unwrap();
        st.project_override = None;
        let cwd = std::env::current_dir().unwrap_or_else(|_| st.exe_dir.clone());
        match resolve_target(None, &st.exe_dir, &cwd) {
            Ok(target) => {
                let desc = target.describe();
                st.config = target.config.clone();
                st.python_exe = target.python_exe.clone();
                st.target = Some(target);
                st.auto_update_disabled = false;
                st.config_error_logged = false;
                clear_pip_cache();
                self.persist_state_locked(&mut st);
                self.push_log("info", &format!("目標已還原為自動解析: {desc}"));
                json!({ "error": Value::Null, "target": Self::build_target_payload(&st) })
            }
            Err(e) => {
                json!({ "error": e, "target": Self::build_target_payload(&st) })
            }
        }
    }

    pub fn set_source(&self, source_path: &str) -> Value {
        let mut st = self.inner.lock().unwrap();
        let raw = source_path.trim().trim_matches('"');
        if raw.is_empty() {
            return json!({ "error": "packages 來源路徑為空", "target": Self::build_target_payload(&st) });
        }
        let cwd = std::env::current_dir().unwrap_or_else(|_| st.exe_dir.clone());
        let cfg_origin = st
            .target
            .as_ref()
            .map(|t| t.config_origin.as_str())
            .unwrap_or(ORIGIN_EXE);
        let res = pick_source(
            &st.config,
            Some(&st.exe_dir),
            Some(raw),
            ORIGIN_GUI,
            cfg_origin,
            Some(&cwd),
            true,
        );
        if !res.error.is_empty() {
            self.push_log("error", &format!("packages 來源設定失敗: {}", res.error));
            return json!({ "error": res.error, "target": Self::build_target_payload(&st) });
        }

        st.source_override = Some(res.path.display().to_string());
        clear_pip_cache();
        self.push_log(
            "success",
            &format!("packages 來源: {} ({})", res.path.display(), res.origin),
        );
        self.persist_state_locked(&mut st);
        json!({ "error": Value::Null, "target": Self::build_target_payload(&st) })
    }

    pub fn clear_source(&self) -> Value {
        let mut st = self.inner.lock().unwrap();
        st.source_override = None;
        clear_pip_cache();
        self.persist_state_locked(&mut st);
        self.push_log(
            "info",
            "packages 來源已還原為自動（toml → updater 上一層 → 內建預設）",
        );
        json!({ "error": Value::Null, "target": Self::build_target_payload(&st) })
    }

    pub fn default_folder_for(&self, kind: FolderKind) -> String {
        let st = self.inner.lock().unwrap();
        match kind {
            FolderKind::Target => st
                .target
                .as_ref()
                .map(|t| t.project_root.display().to_string())
                .unwrap_or_default(),
            FolderKind::Source => Self::source_resolution_locked(&st, false)
                .path
                .display()
                .to_string(),
        }
    }

    pub fn get_config(&self) -> Value {
        let st = self.inner.lock().unwrap();
        json!({
            "launcher_enabled": st.config.launcher.enabled,
            "launcher_executable": st.config.launcher.executable,
            "auto_launch": st.config.launcher.auto_launch,
            "auto_update": st.config.launcher.auto_update,
            "auto_launch_enable": st.config.launcher.auto_launch_enable,
            "auto_update_enable": st.config.launcher.auto_update_enable,
            "theme": st.config.gui.theme,
        })
    }

    pub fn get_packages(&self) -> Value {
        let (python_exe, packages, source_path) = {
            let st = self.inner.lock().unwrap();
            let src = Self::source_resolution_locked(&st, false).path;
            (st.python_exe.clone(), st.config.packages.clone(), src)
        };
        let Some(py) = python_exe else {
            return json!([]);
        };
        let available = scan_packages(&source_path);
        let installed = get_installed_versions_batch(&py, &packages);
        let statuses = check_updates(&packages, &installed, &available);
        serde_json::to_value(statuses).unwrap_or_else(|_| json!([]))
    }

    pub fn get_versions(&self, package_name: &str) -> Value {
        let source_path = {
            let st = self.inner.lock().unwrap();
            Self::source_resolution_locked(&st, false).path
        };
        json!(get_all_versions(package_name, &source_path))
    }

    pub fn check_for_updates(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let _guard = me.op_lock.lock().unwrap();
            let (notes, parse_err, python_exe, packages, auto_disabled, source) = {
                let mut st = me.inner.lock().unwrap();
                let notes = std::mem::take(&mut st.state_notes);
                let parse_err = if !st.config_error_logged && !st.config.parse_error.is_empty() {
                    st.config_error_logged = true;
                    Some(st.config.parse_error.clone())
                } else {
                    None
                };
                let src = Self::source_resolution_locked(&st, true);
                (
                    notes,
                    parse_err,
                    st.python_exe.clone(),
                    st.config.packages.clone(),
                    st.auto_update_disabled,
                    src,
                )
            };

            for n in notes {
                me.push_log("warning", &n);
            }
            if let Some(err) = parse_err {
                me.push_log("error", &err);
            }

            let Some(py) = python_exe else {
                me.push_log(
                    "error",
                    "找不到 venv：請在上方「目標資料夾」指定專案，或用 updater_gui.exe --project <專案資料夾> 啟動",
                );
                return;
            };

            if auto_disabled {
                me.push_log(
                    "info",
                    "Auto-update disabled for this session (older version installed) — scan continues",
                );
            }

            me.push_log("info", &format!("Test Matrix Updater GUI (v{VERSION})"));
            me.push_log(
                "info",
                &format!("packages 來源: {} ({})", source.path.display(), source.origin),
            );
            if !source.error.is_empty() {
                me.push_log(
                    "error",
                    &format!("{} — 讀不到任何 .whl，請變更上方 packages 來源", source.error),
                );
            }

            let available = scan_packages(&source.path);
            let installed = get_installed_versions_batch(&py, &packages);
            let statuses = check_updates(&packages, &installed, &available);
            me.push_packages(&statuses);

            let mut has_updates = statuses
                .iter()
                .any(|s| UPDATABLE_STATUSES.contains(&s.status.as_str()));

            // A package can be up to date while one of its dependencies is missing
            // (e.g. a dependency added in a later build). Treat a fixable gap as an update.
            match check_dependencies(&py) {
                Ok(dep) if !dep.is_clean() => {
                    let fixable = fixable_missing(&dep, &source.path);
                    if !fixable.is_empty() {
                        me.push_log(
                            "info",
                            &format!("缺少相依套件，更新時會自動補裝: {}", fixable.join(", ")),
                        );
                        has_updates = true;
                    }
                    for name in dep.missing.iter().filter(|n| !fixable.contains(n)) {
                        me.push_log(
                            "error",
                            &format!("{name}: 缺少此相依套件，且 packages 來源中沒有它的 .whl"),
                        );
                    }
                    for line in &dep.conflicts {
                        me.push_log("error", &format!("相依版本問題: {line}"));
                    }
                }
                Ok(_) => {}
                Err(msg) => me.push_log("error", &msg),
            }

            me.eval_js(format!(
                "window.onScanComplete({}, {})",
                serde_json::to_string(&has_updates).unwrap(),
                serde_json::to_string(&auto_disabled).unwrap()
            ));
        });
    }

    pub fn run_update(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let _guard = me.op_lock.lock().unwrap();
            let (python_exe, packages, source_path) = {
                let mut st = me.inner.lock().unwrap();
                st.auto_update_disabled = false;
                let src = Self::source_resolution_locked(&st, false).path;
                (st.python_exe.clone(), st.config.packages.clone(), src)
            };

            let Some(py) = python_exe else {
                me.push_log("error", "No venv Python found");
                return;
            };

            me.push_log("info", "Starting update process...");
            let available = scan_packages(&source_path);
            let installed = get_installed_versions_batch(&py, &packages);
            let statuses = check_updates(&packages, &installed, &available);

            let mut logger = |lvl: &str, msg: &str| me.push_log(lvl, msg);
            let mut result = install_updates(&statuses, &py, &source_path, None, false, &mut logger);
            let repair = repair_missing_dependencies(&py, &source_path, &mut logger);
            result.absorb_repair(&repair);

            let avail_now = scan_packages(&source_path);
            let inst_now = get_installed_versions_batch(&py, &packages);
            let statuses_now = check_updates(&packages, &inst_now, &avail_now);
            me.push_packages(&statuses_now);

            let summary = json!({
                "total": result.total,
                "updated": result.updated,
                "failed": result.failed,
                "success": result.all_success(),
            });
            me.eval_js(format!("window.onUpdateComplete({summary})"));
        });
    }

    pub fn install_versioned_package(self: &Arc<Self>, package_name: String, version: String) -> Value {
        let (python_exe, packages, source_path) = {
            let mut st = self.inner.lock().unwrap();
            let Some(py) = st.python_exe.clone() else {
                return json!({ "success": false, "error": "No venv Python found" });
            };
            let src = Self::source_resolution_locked(&st, false).path;
            let all_versions = get_all_versions(&package_name, &src);
            let is_downgrade = match (
                all_versions.first().and_then(|v| Version::from_str(v).ok()),
                Version::from_str(&version).ok(),
            ) {
                (Some(latest), Some(target)) => target < latest,
                _ => false,
            };

            if is_downgrade {
                st.auto_update_disabled = true;
                self.push_log(
                    "info",
                    &format!("Auto-update disabled for this session (downgrade to {version})"),
                );
            } else {
                st.auto_update_disabled = false;
                self.push_log("info", &format!("Installing {package_name}=={version} (latest)"));
            }

            (py, st.config.packages.clone(), src)
        };

        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let _guard = me.op_lock.lock().unwrap();
            me.push_log("info", &format!("Installing {package_name}=={version}..."));

            let available = scan_packages(&source_path);
            let installed = get_installed_versions_batch(&python_exe, &packages);
            let statuses = check_updates(&packages, &installed, &available);

            let mut target_statuses: Vec<PackageStatus> = statuses
                .into_iter()
                .filter(|s| s.name == package_name)
                .collect();

            if target_statuses.is_empty() {
                target_statuses.push(PackageStatus {
                    name: package_name.clone(),
                    installed: installed.get(&package_name).and_then(|v| v.clone()),
                    available: Some(version.clone()),
                    status: STATUS_UPDATE_AVAILABLE.to_string(),
                });
            }

            let mut logger = |lvl: &str, msg: &str| me.push_log(lvl, msg);
            let mut result = install_updates(
                &target_statuses,
                &python_exe,
                &source_path,
                Some(&version),
                true,
                &mut logger,
            );
            let repair = repair_missing_dependencies(&python_exe, &source_path, &mut logger);
            result.absorb_repair(&repair);

            let avail_now = scan_packages(&source_path);
            let inst_now = get_installed_versions_batch(&python_exe, &packages);
            let statuses_now = check_updates(&packages, &inst_now, &avail_now);
            me.push_packages(&statuses_now);

            let summary = json!({
                "total": result.total,
                "updated": result.updated,
                "failed": result.failed,
                "success": result.all_success(),
            });
            me.eval_js(format!("window.onVersionedInstallComplete({summary})"));
        });

        json!({ "success": true, "error": Value::Null })
    }

    pub fn uninstall_package(self: &Arc<Self>, package_name: String) -> Value {
        let (python_exe, packages, source_path) = {
            let st = self.inner.lock().unwrap();
            let Some(py) = st.python_exe.clone() else {
                return json!({ "success": false, "error": "No venv Python found" });
            };
            let src = Self::source_resolution_locked(&st, false).path;
            (py, st.config.packages.clone(), src)
        };

        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let _guard = me.op_lock.lock().unwrap();
            let mut logger = |lvl: &str, msg: &str| me.push_log(lvl, msg);
            let (ok, err) = uninstall_package(&package_name, &python_exe, &mut logger);

            let avail_now = scan_packages(&source_path);
            let inst_now = get_installed_versions_batch(&python_exe, &packages);
            let statuses_now = check_updates(&packages, &inst_now, &avail_now);
            me.push_packages(&statuses_now);

            let summary = json!({
                "packageName": package_name,
                "success": ok,
                "error": if ok { Value::Null } else { json!(err) },
            });
            me.eval_js(format!("window.onUninstallComplete({summary})"));
        });

        json!({ "success": true, "error": Value::Null })
    }

    pub fn launch_app(&self) -> Value {
        let (config, python_exe) = {
            let st = self.inner.lock().unwrap();
            (st.config.clone(), st.python_exe.clone())
        };

        if !config.launcher.enabled && !config.launcher.auto_launch_enable {
            return json!({ "success": false, "error": "Launcher is not enabled" });
        }
        if config.launcher.executable.is_empty() {
            return json!({ "success": false, "error": "No executable configured" });
        }
        let Some(py) = python_exe else {
            return json!({ "success": false, "error": "No venv Python found" });
        };

        match launch_executable(&config, &py) {
            Ok(_) => {
                self.push_log(
                    "success",
                    &format!("Launched {}", config.launcher.executable),
                );
                json!({ "success": true, "error": Value::Null })
            }
            Err(e) => {
                self.push_log("error", &format!("Launch failed: {e}"));
                json!({ "success": false, "error": e })
            }
        }
    }

    pub fn handle_ipc(self: &Arc<Self>, raw: &str) {
        let Ok(req) = serde_json::from_str::<IpcRequest>(raw) else {
            return;
        };
        let id = req.id;

        match req.method.as_str() {
            "choose_target_folder" => {
                let _ = self.proxy.send_event(UserEvent::PickFolder {
                    id,
                    kind: FolderKind::Target,
                });
            }
            "choose_source_folder" => {
                let _ = self.proxy.send_event(UserEvent::PickFolder {
                    id,
                    kind: FolderKind::Source,
                });
            }
            _ => {
                let me = Arc::clone(self);
                std::thread::spawn(move || {
                    let result = match req.method.as_str() {
                        "get_target" => me.get_target(),
                        "set_target" => {
                            let path = req.args.first().and_then(|v| v.as_str()).unwrap_or("");
                            me.set_target(path)
                        }
                        "clear_target" => me.clear_target(),
                        "set_source" => {
                            let path = req.args.first().and_then(|v| v.as_str()).unwrap_or("");
                            me.set_source(path)
                        }
                        "clear_source" => me.clear_source(),
                        "get_config" => me.get_config(),
                        "get_packages" => me.get_packages(),
                        "get_versions" => {
                            let pkg = req.args.first().and_then(|v| v.as_str()).unwrap_or("");
                            me.get_versions(pkg)
                        }
                        "check_for_updates" => {
                            me.check_for_updates();
                            Value::Null
                        }
                        "run_update" => {
                            me.run_update();
                            Value::Null
                        }
                        "install_versioned_package" => {
                            let pkg = req
                                .args
                                .first()
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let ver = req
                                .args
                                .get(1)
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            me.install_versioned_package(pkg, ver)
                        }
                        "uninstall_package" => {
                            let pkg = req
                                .args
                                .first()
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            me.uninstall_package(pkg)
                        }
                        "launch_app" => me.launch_app(),
                        _ => json!({ "error": format!("Unknown method: {}", req.method) }),
                    };
                    let js = format!("window.__tmResolve({id}, {result})");
                    me.eval_js(js);
                });
            }
        }
    }
}
