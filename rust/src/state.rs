use crate::config::read_toml_text;
use chrono::Local;
use serde::Deserialize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const STATE_FILENAME: &str = "updater_state.toml";
pub const LEGACY_STATE_FILENAME: &str = "updater_state.json";
pub const STATE_SCHEMA: i64 = 1;
pub const COMPANY_DIR: &str = "Test Matrix";
pub const PRODUCT_DIR: &str = "Updater";

const STATE_HEADER: &str = "# Test Matrix Updater 執行期狀態（GUI 自動維護，可手動修改）\n\
     # 沒有某個欄位 = 那一項改回自動解析（toml / updater 上一層 / 內建）\n";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiState {
    pub project: Option<String>,
    pub source: Option<String>,
    pub updated_at: String,
}

impl GuiState {
    pub fn is_empty(&self) -> bool {
        self.project.as_deref().unwrap_or("").is_empty()
            && self.source.as_deref().unwrap_or("").is_empty()
    }
}

#[derive(Debug, Deserialize)]
struct RawState {
    schema: Option<i64>,
    project: Option<String>,
    source: Option<String>,
    updated_at: Option<String>,
}

pub fn state_path(exe_dir: &Path) -> PathBuf {
    exe_dir.join(STATE_FILENAME)
}

pub fn fallback_state_dir() -> PathBuf {
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(COMPANY_DIR).join(PRODUCT_DIR)
}

pub fn state_files(exe_dir: &Path) -> Vec<PathBuf> {
    let primary = state_path(exe_dir);
    let fallback = fallback_state_dir().join(STATE_FILENAME);
    if fallback == primary {
        vec![primary]
    } else {
        vec![primary, fallback]
    }
}

pub fn legacy_state_files(exe_dir: &Path) -> Vec<PathBuf> {
    let primary = exe_dir.join(LEGACY_STATE_FILENAME);
    let fallback = fallback_state_dir().join(LEGACY_STATE_FILENAME);
    if fallback == primary {
        vec![primary]
    } else {
        vec![primary, fallback]
    }
}

pub fn usable(path_str: Option<&str>) -> bool {
    let Some(s) = path_str else {
        return false;
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return false;
    }
    Path::new(trimmed).is_dir()
}

pub fn load_state(path: &Path) -> (GuiState, String) {
    if !path.exists() {
        return (GuiState::default(), String::new());
    }

    let is_json = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("json"))
        .unwrap_or(false);

    let raw: RawState = if is_json {
        match fs::read_to_string(path) {
            Ok(txt) => match serde_json::from_str(&txt) {
                Ok(v) => v,
                Err(e) => {
                    return (
                        GuiState::default(),
                        format!("{} 無法讀取：{e}", path.display()),
                    )
                }
            },
            Err(e) => {
                return (
                    GuiState::default(),
                    format!("{} 無法讀取：{e}", path.display()),
                )
            }
        }
    } else {
        match read_toml_text(path) {
            Ok((txt, _)) => match toml::from_str(&txt) {
                Ok(v) => v,
                Err(e) => {
                    return (
                        GuiState::default(),
                        format!("{} 無法讀取：{e}", path.display()),
                    )
                }
            },
            Err(e) => {
                return (
                    GuiState::default(),
                    format!("{} 無法讀取：{e}", path.display()),
                )
            }
        }
    };

    if raw.schema != Some(STATE_SCHEMA) {
        return (
            GuiState::default(),
            format!(
                "{} 格式不支援（schema 不符），已忽略",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("")
            ),
        );
    }

    let project = raw.project.filter(|s| !s.trim().is_empty());
    let source = raw.source.filter(|s| !s.trim().is_empty());
    let updated_at = raw.updated_at.unwrap_or_default();

    (
        GuiState {
            project,
            source,
            updated_at,
        },
        String::new(),
    )
}

pub fn load_saved_state(exe_dir: &Path) -> (GuiState, PathBuf, String) {
    let files = state_files(exe_dir);
    for path in &files {
        if path.exists() {
            let (state, err) = load_state(path);
            return (state, path.clone(), err);
        }
    }

    for path in legacy_state_files(exe_dir) {
        if path.exists() {
            let (state, err) = load_state(&path);
            return (state, files[0].clone(), err);
        }
    }

    (GuiState::default(), files[0].clone(), String::new())
}

fn toml_literal_or_basic(value: &str) -> String {
    if !value.contains('\'') && !value.contains('\n') && !value.contains('\r') {
        format!("'{value}'")
    } else {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    }
}

pub fn save_state(path: &Path, state: &GuiState) -> String {
    if state.is_empty() {
        if path.exists() {
            if let Err(e) = fs::remove_file(path) {
                return format!("無法移除狀態檔: {e}");
            }
        }
        return String::new();
    }

    if let Some(parent) = path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            return format!("無法建立狀態資料夾: {e}");
        }
    }

    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut lines = vec![
        STATE_HEADER.trim_end().to_string(),
        format!("schema = {STATE_SCHEMA}"),
        format!("updated_at = {}", toml_literal_or_basic(&ts)),
    ];
    if let Some(proj) = state.project.as_deref().filter(|s| !s.trim().is_empty()) {
        lines.push(format!("project = {}", toml_literal_or_basic(proj)));
    }
    if let Some(src) = state.source.as_deref().filter(|s| !s.trim().is_empty()) {
        lines.push(format!("source = {}", toml_literal_or_basic(src)));
    }
    let content = format!("{}\n", lines.join("\n"));

    let tmp_path = path.with_extension("toml.tmp");
    if let Err(e) = fs::write(&tmp_path, content.as_bytes()) {
        return format!("無法寫入狀態檔: {e}");
    }
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return format!("無法更新狀態檔: {e}");
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_save_and_load_state_roundtrip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(STATE_FILENAME);
        let state = GuiState {
            project: Some(r"D:\Projects\Test".to_string()),
            source: Some(r"D:\whls".to_string()),
            updated_at: String::new(),
        };
        let err = save_state(&path, &state);
        assert!(err.is_empty());
        assert!(path.exists());

        let (loaded, load_err) = load_state(&path);
        assert!(load_err.is_empty());
        assert_eq!(loaded.project.as_deref(), Some(r"D:\Projects\Test"));
        assert_eq!(loaded.source.as_deref(), Some(r"D:\whls"));
    }

    #[test]
    fn test_empty_state_removes_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(STATE_FILENAME);
        fs::write(&path, "schema = 1\n").unwrap();
        let err = save_state(&path, &GuiState::default());
        assert!(err.is_empty());
        assert!(!path.exists());
    }
}
