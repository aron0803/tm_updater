use crate::config::UpdaterConfig;
use crate::core::UpdateResult;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
const DETACHED_PROCESS: u32 = 0x00000008;
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn should_launch(mode: &str, result: &UpdateResult) -> bool {
    if mode == "on_complete" {
        return true;
    }
    result.all_success()
}

pub fn resolve_executable_path(executable: &str, config_dir: &Path) -> Result<PathBuf, String> {
    let mut path = PathBuf::from(executable);
    if !path.is_absolute() {
        path = config_dir.join(path);
    }
    let resolved = dunce::canonicalize(&path).unwrap_or(path);
    if !resolved.exists() {
        return Err(format!("Executable not found: {}", resolved.display()));
    }
    Ok(resolved)
}

pub fn launch_executable(config: &UpdaterConfig, python_exe: &Path) -> Result<Child, String> {
    let exe_path = resolve_executable_path(&config.launcher.executable, &config.config_dir)?;
    let suffix = exe_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e.to_ascii_lowercase()))
        .unwrap_or_default();

    let mut cmd = if suffix == ".py" {
        let mut c = Command::new(python_exe);
        c.arg(&exe_path);
        c
    } else if suffix == ".exe" {
        Command::new(&exe_path)
    } else {
        return Err(format!("Unsupported executable type: {suffix}"));
    };

    cmd.args(&config.launcher.args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW);

    cmd.spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", exe_path.display()))
}
