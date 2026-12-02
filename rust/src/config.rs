use encoding_rs::{BIG5, UTF_16BE, UTF_16LE, WINDOWS_1252};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONFIG_FILENAME: &str = "updater.toml";
pub const BUILTIN_SOURCE: &str = "packages";

pub fn builtin_packages() -> Vec<String> {
    vec![
        "test-matrix",
        "scope_driver",
        "source_driver",
        "load_driver",
        "meter_driver",
        "daq_driver",
        "chamber_driver",
        "gpio_driver",
        "i2c_driver",
        "dc_power_supply_driver",
        "multi_driver",
        "subdevice",
        "usb_hid",
        "acbel_r90000",
        "am_shared",
        "am_report_generator",
        "visa_bundle",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

#[derive(Debug, Clone)]
pub struct LauncherConfig {
    pub enabled: bool,
    pub executable: String,
    pub args: Vec<String>,
    pub mode: String,
    pub auto_launch: bool,
    pub auto_update: bool,
    pub auto_launch_enable: bool,
    pub auto_update_enable: bool,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            executable: String::new(),
            args: Vec::new(),
            mode: "on_success".to_string(),
            auto_launch: false,
            auto_update: false,
            auto_launch_enable: false,
            auto_update_enable: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GuiConfig {
    pub theme: String,
}

impl Default for GuiConfig {
    fn default() -> Self {
        Self {
            theme: "blueprint".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct UpdaterConfig {
    pub source: String,
    pub packages: Vec<String>,
    pub venv_names: Vec<String>,
    pub launcher: LauncherConfig,
    pub gui: GuiConfig,
    pub config_dir: PathBuf,
    pub parse_error: String,
    pub encoding: String,
    pub source_origin: String,
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            source: BUILTIN_SOURCE.to_string(),
            packages: builtin_packages(),
            venv_names: vec!["venv".to_string(), ".venv".to_string()],
            launcher: LauncherConfig::default(),
            gui: GuiConfig::default(),
            config_dir: PathBuf::from("."),
            parse_error: String::new(),
            encoding: String::new(),
            source_origin: "builtin".to_string(),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct RawToml {
    updater: Option<RawUpdater>,
    launcher: Option<RawLauncher>,
    gui: Option<RawGui>,
}

#[derive(Debug, Deserialize, Default)]
struct RawUpdater {
    source: Option<String>,
    packages: Option<Vec<String>>,
    venv_name: Option<toml::Value>,
    venv_names: Option<toml::Value>,
}

#[derive(Debug, Deserialize, Default)]
struct RawLauncher {
    enabled: Option<bool>,
    executable: Option<String>,
    args: Option<Vec<String>>,
    mode: Option<String>,
    auto_launch: Option<bool>,
    auto_update: Option<bool>,
    auto_launch_enable: Option<bool>,
    auto_update_enable: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
struct RawGui {
    theme: Option<String>,
}

pub fn read_toml_text(toml_path: &Path) -> Result<(String, String), String> {
    let raw = fs::read(toml_path).map_err(|e| format!("讀取檔案失敗: {e}"))?;

    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let text = String::from_utf8(raw[3..].to_vec())
            .map_err(|e| format!("UTF-8 BOM 解碼失敗: {e}"))?;
        return Ok((text, "utf-8-sig".to_string()));
    }
    if raw.starts_with(&[0xFF, 0xFE]) {
        let (cow, _, had_errors) = UTF_16LE.decode(&raw[2..]);
        if !had_errors {
            return Ok((cow.into_owned(), "utf-16-le".to_string()));
        }
    }
    if raw.starts_with(&[0xFE, 0xFF]) {
        let (cow, _, had_errors) = UTF_16BE.decode(&raw[2..]);
        if !had_errors {
            return Ok((cow.into_owned(), "utf-16-be".to_string()));
        }
    }

    if let Ok(text) = String::from_utf8(raw.clone()) {
        return Ok((text, "utf-8".to_string()));
    }

    let (cow_big5, _, had_big5_err) = BIG5.decode(&raw);
    if !had_big5_err {
        return Ok((cow_big5.into_owned(), "cp950".to_string()));
    }

    let (cow_1252, _, _) = WINDOWS_1252.decode(&raw);
    Ok((cow_1252.into_owned(), "cp1252".to_string()))
}

fn parse_venv_names(raw: Option<&toml::Value>) -> Option<Vec<String>> {
    match raw? {
        toml::Value::String(s) if !s.trim().is_empty() => Some(vec![s.clone()]),
        toml::Value::Array(arr) => {
            let list: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            if list.is_empty() {
                None
            } else {
                Some(list)
            }
        }
        _ => None,
    }
}

pub fn load_config(toml_path: &Path) -> UpdaterConfig {
    let config_dir = toml_path
        .parent()
        .map(|p| dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    if !toml_path.exists() {
        return UpdaterConfig {
            config_dir,
            ..UpdaterConfig::default()
        };
    }

    let mut parse_error = String::new();
    let mut encoding = String::new();
    let raw: RawToml = match read_toml_text(toml_path) {
        Ok((text, enc)) => {
            encoding = enc;
            match toml::from_str(&text) {
                Ok(parsed) => parsed,
                Err(e) => {
                    parse_error = format!(
                        "updater.toml 無法解析，已改用內建預設值：{e}（檔案：{}）",
                        toml_path.display()
                    );
                    RawToml::default()
                }
            }
        }
        Err(e) => {
            parse_error = format!(
                "updater.toml 無法解析，已改用內建預設值：{e}（檔案：{}）",
                toml_path.display()
            );
            RawToml::default()
        }
    };

    let upd = raw.updater.unwrap_or_default();
    let lch = raw.launcher.unwrap_or_default();
    let gui = raw.gui.unwrap_or_default();

    let (source, source_origin) = match upd.source {
        Some(s) if !s.trim().is_empty() => (s, "toml".to_string()),
        _ => (BUILTIN_SOURCE.to_string(), "builtin".to_string()),
    };

    let packages = upd.packages.unwrap_or_else(builtin_packages);
    let venv_names = parse_venv_names(upd.venv_name.as_ref())
        .or_else(|| parse_venv_names(upd.venv_names.as_ref()))
        .unwrap_or_else(|| vec!["venv".to_string(), ".venv".to_string()]);

    UpdaterConfig {
        source,
        packages,
        venv_names,
        launcher: LauncherConfig {
            enabled: lch.enabled.unwrap_or(false),
            executable: lch.executable.unwrap_or_default(),
            args: lch.args.unwrap_or_default(),
            mode: lch.mode.unwrap_or_else(|| "on_success".to_string()),
            auto_launch: lch.auto_launch.unwrap_or(false),
            auto_update: lch.auto_update.unwrap_or(false),
            auto_launch_enable: lch.auto_launch_enable.unwrap_or(false),
            auto_update_enable: lch.auto_update_enable.unwrap_or(false),
        },
        gui: GuiConfig {
            theme: gui.theme.unwrap_or_else(|| "blueprint".to_string()),
        },
        config_dir,
        parse_error,
        encoding,
        source_origin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_missing_config_uses_builtin_defaults() {
        let dir = tempdir().unwrap();
        let cfg = load_config(&dir.path().join("updater.toml"));
        assert_eq!(cfg.source, "packages");
        assert_eq!(cfg.source_origin, "builtin");
        assert!(cfg.parse_error.is_empty());
        assert!(cfg.packages.contains(&"test-matrix".to_string()));
    }

    #[test]
    fn test_utf8_bom_config() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("updater.toml");
        let mut content = vec![0xEF, 0xBB, 0xBF];
        content.extend_from_slice(b"[updater]\nsource = \"whls\"\n");
        fs::write(&path, content).unwrap();

        let cfg = load_config(&path);
        assert_eq!(cfg.source, "whls");
        assert_eq!(cfg.source_origin, "toml");
        assert_eq!(cfg.encoding, "utf-8-sig");
        assert!(cfg.parse_error.is_empty());
    }

    #[test]
    fn test_malformed_toml_sets_parse_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("updater.toml");
        fs::write(&path, "[updater\nbad = ???").unwrap();

        let cfg = load_config(&path);
        assert!(!cfg.parse_error.is_empty());
        assert_eq!(cfg.source, "packages");
    }
}
