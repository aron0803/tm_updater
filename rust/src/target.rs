use crate::config::{load_config, UpdaterConfig, CONFIG_FILENAME};
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_ANCESTOR_LOOKUP: usize = 4;

pub const ORIGIN_PROJECT: &str = "project";
pub const ORIGIN_EXE: &str = "exe";
pub const ORIGIN_BUILTIN: &str = "builtin";
pub const ORIGIN_GUI: &str = "gui";
pub const ORIGIN_CLI: &str = "cli";
pub const ORIGIN_EXE_SIBLING: &str = "exe_sibling";

pub const EXE_SIBLING_SOURCE_DIRNAMES: &[&str] = &["packages", "whls", "wheels"];

#[derive(Debug, Clone)]
pub struct SourceResolution {
    pub path: PathBuf,
    pub origin: String,
    pub error: String,
}

#[derive(Debug, Clone)]
pub struct UpdateTarget {
    pub project_root: PathBuf,
    pub config: UpdaterConfig,
    pub python_exe: Option<PathBuf>,
    pub config_origin: String,
    pub source: Option<SourceResolution>,
}

impl UpdateTarget {
    pub fn describe(&self) -> String {
        let venv = self
            .python_exe
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "not found".to_string());

        let (source_str, source_err) = match &self.source {
            None => (self.config.source.clone(), String::new()),
            Some(s) => {
                let err = if s.error.is_empty() {
                    String::new()
                } else {
                    format!("\n[WARNING] {}", s.error)
                };
                (format!("{} ({})", s.path.display(), s.origin), err)
            }
        };

        format!(
            "Project: {} | Venv: {} | Config: {} ({}) | Source: {}{}",
            self.project_root.display(),
            venv,
            self.config.config_dir.display(),
            self.config_origin,
            source_str,
            source_err
        )
    }
}

fn has_python_in_venv(root: &Path, venv_name: &str) -> bool {
    root.join(venv_name)
        .join("Scripts")
        .join("python.exe")
        .exists()
}

fn is_project_marker(path: &Path, venv_names: &[String]) -> bool {
    if path.join(CONFIG_FILENAME).exists() {
        return true;
    }
    venv_names.iter().any(|name| has_python_in_venv(path, name))
}

pub fn find_project_root(
    start: &Path,
    venv_names: &[String],
    max_up: usize,
) -> Option<PathBuf> {
    let mut current = dunce::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
    for _ in 0..=max_up {
        if is_project_marker(&current, venv_names) {
            return Some(current);
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_path_buf(),
            _ => break,
        }
    }
    None
}

pub fn find_target_python(project_root: &Path, venv_names: &[String]) -> Option<PathBuf> {
    for name in venv_names {
        let candidate = project_root.join(name).join("Scripts").join("python.exe");
        if candidate.exists() {
            return Some(candidate);
        }
    }
    if let Some(parent) = project_root.parent() {
        for name in venv_names {
            let candidate = parent.join(name).join("Scripts").join("python.exe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn resolve_venv_arg(venv_arg: &str) -> Result<PathBuf, String> {
    let venv_dir = PathBuf::from(venv_arg);
    if !venv_dir.is_dir() {
        return Err(format!("venv directory not found: {}", venv_dir.display()));
    }
    let python_exe = venv_dir.join("Scripts").join("python.exe");
    if python_exe.exists() {
        return Ok(python_exe);
    }
    let alt = venv_dir.join("python.exe");
    if alt.exists() {
        return Ok(alt);
    }
    Err(format!(
        "no Scripts/python.exe under the given venv: {} (expected {})",
        venv_dir.display(),
        python_exe.display()
    ))
}

pub fn is_anchored(raw: &str) -> bool {
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return true;
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    Path::new(raw).is_absolute()
}

pub fn resolve_source(config: &UpdaterConfig) -> PathBuf {
    let raw = &config.source;
    if is_anchored(raw) {
        PathBuf::from(raw)
    } else {
        let joined = config.config_dir.join(raw);
        dunce::canonicalize(&joined).unwrap_or(joined)
    }
}

fn dir_has_wheels(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    fs::read_dir(dir)
        .ok()
        .map(|entries| {
            entries.flatten().any(|e| {
                e.path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("whl"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

pub fn exe_sibling_source(exe_dir: &Path) -> Option<PathBuf> {
    if let Some(parent) = exe_dir.parent() {
        if dir_has_wheels(parent) {
            return Some(parent.to_path_buf());
        }
    }
    for name in EXE_SIBLING_SOURCE_DIRNAMES {
        let sub = exe_dir.join(name);
        if dir_has_wheels(&sub) {
            return Some(sub);
        }
    }
    None
}

pub fn pick_source(
    config: &UpdaterConfig,
    exe_dir: Option<&Path>,
    override_source: Option<&str>,
    override_origin: &str,
    config_origin: &str,
    cwd: Option<&Path>,
    probe: bool,
) -> SourceResolution {
    let (path, origin) = if let Some(ov) = override_source.filter(|s| !s.trim().is_empty()) {
        let raw = ov.trim().trim_matches('"');
        let p = if is_anchored(raw) {
            PathBuf::from(raw)
        } else {
            let base = cwd
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
            base.join(raw)
        };
        (p, override_origin.to_string())
    } else if config.source_origin == "toml" {
        let origin = if config_origin == ORIGIN_PROJECT {
            ORIGIN_PROJECT
        } else {
            ORIGIN_EXE
        };
        (resolve_source(config), origin.to_string())
    } else if let Some(sibling) = exe_dir.and_then(exe_sibling_source) {
        (sibling, ORIGIN_EXE_SIBLING.to_string())
    } else {
        (resolve_source(config), ORIGIN_BUILTIN.to_string())
    };

    let error = if probe && !path.exists() {
        format!("來源目錄不可用: {}", path.display())
    } else {
        String::new()
    };

    SourceResolution {
        path,
        origin,
        error,
    }
}

pub fn find_exe_config(exe_dir: &Path) -> PathBuf {
    let mut candidates = vec![exe_dir.to_path_buf()];
    if let Some(p1) = exe_dir.parent() {
        candidates.push(p1.to_path_buf());
        if let Some(p2) = p1.parent() {
            candidates.push(p2.to_path_buf());
        }
    }
    for dir in candidates {
        let c = dir.join(CONFIG_FILENAME);
        if c.exists() {
            return c;
        }
    }
    exe_dir.join(CONFIG_FILENAME)
}

pub fn resolve_target(
    project_arg: Option<&str>,
    exe_dir: &Path,
    cwd: &Path,
) -> Result<UpdateTarget, String> {
    let default_venvs = vec!["venv".to_string(), ".venv".to_string()];

    let mut project_root = if let Some(arg) = project_arg {
        let p = PathBuf::from(arg);
        if !p.exists() {
            return Err(format!("--project path not found: {}", p.display()));
        }
        if !p.is_dir() {
            return Err(format!("--project is not a directory: {}", p.display()));
        }
        dunce::canonicalize(&p).unwrap_or(p)
    } else {
        find_project_root(cwd, &default_venvs, MAX_ANCESTOR_LOOKUP)
            .or_else(|| find_project_root(exe_dir, &default_venvs, MAX_ANCESTOR_LOOKUP))
            .unwrap_or_else(|| exe_dir.to_path_buf())
    };

    let exe_config_path = find_exe_config(exe_dir);
    let project_toml = project_root.join(CONFIG_FILENAME);

    let (config, config_origin) = if project_toml.exists() {
        let cfg = load_config(&project_toml);
        let origin = if project_toml == exe_config_path {
            ORIGIN_EXE
        } else {
            ORIGIN_PROJECT
        };
        (cfg, origin.to_string())
    } else if exe_config_path.exists() {
        (load_config(&exe_config_path), ORIGIN_EXE.to_string())
    } else {
        (load_config(&exe_config_path), ORIGIN_BUILTIN.to_string())
    };

    let mut python_exe = find_target_python(&project_root, &config.venv_names);
    if python_exe.is_none() && project_root != exe_dir {
        python_exe = find_target_python(exe_dir, &config.venv_names);
    }

    if project_arg.is_none() {
        if let Some(ref py) = python_exe {
            if let Some(root) = py.parent().and_then(|s| s.parent()).and_then(|v| v.parent()) {
                project_root = root.to_path_buf();
            }
        }
    }

    let source = pick_source(
        &config,
        Some(exe_dir),
        None,
        ORIGIN_GUI,
        &config_origin,
        Some(cwd),
        true,
    );

    Ok(UpdateTarget {
        project_root,
        config,
        python_exe,
        config_origin,
        source: Some(source),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_is_anchored_unc_and_drive() {
        assert!(is_anchored(r"\\pnt52\packages"));
        assert!(is_anchored(r"D:\whls"));
        assert!(!is_anchored("packages"));
        assert!(!is_anchored(r"..\whls"));
    }

    #[test]
    fn test_pick_source_override_wins() {
        let dir = tempdir().unwrap();
        let src_dir = dir.path().join("my_whls");
        fs::create_dir_all(&src_dir).unwrap();
        let cfg = UpdaterConfig::default();

        let res = pick_source(
            &cfg,
            Some(dir.path()),
            Some(src_dir.to_str().unwrap()),
            ORIGIN_GUI,
            ORIGIN_EXE,
            Some(dir.path()),
            true,
        );
        assert_eq!(res.origin, ORIGIN_GUI);
        assert!(res.error.is_empty());
    }
}
