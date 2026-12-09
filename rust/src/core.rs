use pep440_rs::Version;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const STATUS_UP_TO_DATE: &str = "up_to_date";
pub const STATUS_UPDATE_AVAILABLE: &str = "update_available";
pub const STATUS_NOT_INSTALLED: &str = "not_installed";
pub const STATUS_NOT_IN_SOURCE: &str = "not_in_source";
pub const STATUS_VERSION_SPECIFIED: &str = "version_specified";

pub const UPDATABLE_STATUSES: &[&str] = &[
    STATUS_UPDATE_AVAILABLE,
    STATUS_NOT_INSTALLED,
    STATUS_VERSION_SPECIFIED,
];

const CREATE_NO_WINDOW: u32 = 0x08000000;

static PIP_CACHE: OnceLock<Mutex<HashMap<String, HashMap<String, String>>>> = OnceLock::new();

fn pip_cache() -> &'static Mutex<HashMap<String, HashMap<String, String>>> {
    PIP_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_pip_cache() {
    if let Ok(mut guard) = pip_cache().lock() {
        guard.clear();
    }
}

pub fn normalize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch == '-' || ch == '_' || ch == '.' {
            if !prev_dash {
                out.push('-');
                prev_dash = true;
            }
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct WheelInfo {
    pub version: String,
    pub parsed_version: Version,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackageStatus {
    pub name: String,
    pub installed: Option<String>,
    pub available: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct UpdateResult {
    pub total: usize,
    pub updated: usize,
    pub failed: usize,
    pub failures: Vec<(String, String)>,
}

impl UpdateResult {
    pub fn all_success(&self) -> bool {
        self.failed == 0
    }

    /// Fold a dependency repair into this result. Install failures count as
    /// failures; dependencies with no wheel in the source are reported in the
    /// log only, since the updater cannot fix them.
    pub fn absorb_repair(&mut self, repair: &RepairResult) {
        self.total += repair.installed.len() + repair.failures.len();
        self.updated += repair.installed.len();
        self.failed += repair.failures.len();
        self.failures.extend(repair.failures.iter().cloned());
    }
}

pub fn parse_wheel_filename(filename: &str) -> Option<(String, String)> {
    if !filename.to_ascii_lowercase().ends_with(".whl") {
        return None;
    }
    let stem = &filename[..filename.len() - 4];
    let parts: Vec<&str> = stem.split('-').collect();
    if parts.len() < 5 {
        return None;
    }
    let dist = parts[0];
    let ver = parts[1];
    if dist.is_empty() || ver.is_empty() {
        return None;
    }
    Some((normalize_name(dist), ver.to_string()))
}

pub fn scan_packages(source_dir: &Path) -> HashMap<String, Vec<WheelInfo>> {
    let mut map: HashMap<String, Vec<WheelInfo>> = HashMap::new();
    if !source_dir.is_dir() {
        return map;
    }
    let Ok(entries) = fs::read_dir(source_dir) else {
        return map;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some((norm_name, ver_str)) = parse_wheel_filename(fname) else {
            continue;
        };
        let Ok(parsed_version) = Version::from_str(&ver_str) else {
            continue;
        };
        map.entry(norm_name).or_default().push(WheelInfo {
            version: ver_str,
            parsed_version,
            path,
        });
    }

    for list in map.values_mut() {
        list.sort_by(|a, b| b.parsed_version.cmp(&a.parsed_version));
    }

    map
}

pub fn get_all_versions(package_name: &str, source_dir: &Path) -> Vec<String> {
    let available = scan_packages(source_dir);
    let norm = normalize_name(package_name);
    available
        .get(&norm)
        .map(|list| list.iter().map(|w| w.version.clone()).collect())
        .unwrap_or_default()
}

fn run_command_with_timeout(
    mut cmd: Command,
    timeout: Duration,
) -> Result<(i32, String, String), String> {
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().map_err(|e| format!("啟動子行程失敗: {e}"))?;
    let start = Instant::now();

    loop {
        match child.try_wait() {
            Ok(Some(_status)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|e| format!("讀取子行程輸出失敗: {e}"))?;
                let code = output.status.code().unwrap_or(-1);
                let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                return Ok((code, stdout, stderr));
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("Timed out after {}s", timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("等待子行程失敗: {e}")),
        }
    }
}

#[derive(Deserialize)]
struct PipListEntry {
    name: String,
    version: String,
}

pub fn get_installed_versions_batch(
    python_exe: &Path,
    package_names: &[String],
) -> HashMap<String, Option<String>> {
    let exe_key = python_exe.display().to_string();

    let need_fetch = pip_cache()
        .lock()
        .map(|g| !g.contains_key(&exe_key))
        .unwrap_or(true);

    if need_fetch {
        let mut cmd = Command::new(python_exe);
        cmd.args(["-m", "pip", "list", "--format=json"]);
        let fetched = match run_command_with_timeout(cmd, Duration::from_secs(30)) {
            Ok((0, stdout, _)) => match serde_json::from_str::<Vec<PipListEntry>>(&stdout) {
                Ok(entries) => entries
                    .into_iter()
                    .map(|p| (normalize_name(&p.name), p.version))
                    .collect(),
                Err(_) => HashMap::new(),
            },
            _ => HashMap::new(),
        };

        if let Ok(mut g) = pip_cache().lock() {
            g.insert(exe_key.clone(), fetched);
        }
    }

    let cached = pip_cache()
        .lock()
        .ok()
        .and_then(|g| g.get(&exe_key).cloned())
        .unwrap_or_default();

    package_names
        .iter()
        .map(|pkg| {
            let v = cached.get(&normalize_name(pkg)).cloned();
            (pkg.clone(), v)
        })
        .collect()
}

pub fn check_updates(
    packages: &[String],
    installed: &HashMap<String, Option<String>>,
    available: &HashMap<String, Vec<WheelInfo>>,
) -> Vec<PackageStatus> {
    packages
        .iter()
        .map(|name| {
            let norm = normalize_name(name);
            let inst_ver = installed.get(name).and_then(|v| v.clone());
            let avail_latest = available.get(&norm).and_then(|list| list.first());

            let (avail_str, status) = match (inst_ver.as_deref(), avail_latest) {
                (_, None) => (None, STATUS_NOT_IN_SOURCE.to_string()),
                (None, Some(w)) => (Some(w.version.clone()), STATUS_NOT_INSTALLED.to_string()),
                (Some(iv), Some(w)) => {
                    let parsed_inst = Version::from_str(iv);
                    let st = match parsed_inst {
                        Ok(pi) if w.parsed_version > pi => STATUS_UPDATE_AVAILABLE,
                        Ok(_) => STATUS_UP_TO_DATE,
                        Err(_) => STATUS_UPDATE_AVAILABLE,
                    };
                    (Some(w.version.clone()), st.to_string())
                }
            };

            PackageStatus {
                name: name.clone(),
                installed: inst_ver,
                available: avail_str,
                status,
            }
        })
        .collect()
}

pub fn uninstall_package(
    package_name: &str,
    python_exe: &Path,
    on_progress: &mut dyn FnMut(&str, &str),
) -> (bool, String) {
    let mut cmd = Command::new(python_exe);
    cmd.args(["-m", "pip", "uninstall", "-y", "--no-input", package_name]);

    on_progress("info", &format!("{package_name}: [解除安裝] 移除既有套件..."));
    on_progress(
        "debug",
        &format!(
            "{package_name}: [DEBUG] pip uninstall cmd: {} -m pip uninstall -y --no-input {package_name}",
            python_exe.display()
        ),
    );

    let start = Instant::now();
    match run_command_with_timeout(cmd, Duration::from_secs(120)) {
        Ok((0, _, _)) => {
            on_progress(
                "success",
                &format!(
                    "{package_name}: [解除安裝完成] 已移除 ({:.1}s)",
                    start.elapsed().as_secs_f64()
                ),
            );
            clear_pip_cache();
            (true, String::new())
        }
        Ok((_code, stdout, stderr)) => {
            let err = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else {
                stdout.trim().to_string()
            };
            on_progress("error", &format!("{package_name}: [解除安裝失敗] {err}"));
            (false, err)
        }
        Err(msg) => {
            on_progress("error", &format!("{package_name}: [解除安裝逾時] {msg}"));
            (false, msg)
        }
    }
}

pub fn install_updates(
    statuses: &[PackageStatus],
    python_exe: &Path,
    source_path: &Path,
    target_version: Option<&str>,
    reinstall: bool,
    on_progress: &mut dyn FnMut(&str, &str),
) -> UpdateResult {
    let available = scan_packages(source_path);
    let mut updated = 0usize;
    let mut failed = 0usize;
    let mut failures: Vec<(String, String)> = Vec::new();

    let to_process: Vec<&PackageStatus> = statuses
        .iter()
        .filter(|s| {
            if target_version.is_some() || reinstall {
                true
            } else {
                UPDATABLE_STATUSES.contains(&s.status.as_str())
            }
        })
        .collect();

    for ps in &to_process {
        let norm = normalize_name(&ps.name);
        let desired_ver = target_version
            .map(String::from)
            .or_else(|| ps.available.clone());

        let Some(ver) = desired_ver else {
            let msg = "No version available in source".to_string();
            on_progress("error", &format!("{}: FAILED - {msg}", ps.name));
            failed += 1;
            failures.push((ps.name.clone(), msg));
            continue;
        };

        let whl_opt = available
            .get(&norm)
            .and_then(|list| list.iter().find(|w| w.version == ver));

        let Some(whl) = whl_opt else {
            let msg = format!("Wheel not found for {}=={ver}", ps.name);
            on_progress("error", &format!("{}: FAILED - {msg}", ps.name));
            failed += 1;
            failures.push((ps.name.clone(), msg));
            continue;
        };

        // Uninstall first when replacing an installed version (downgrade / reinstall / versioned install)
        if ps.installed.is_some() && (target_version.is_some() || reinstall) {
            let (ok, err) = uninstall_package(&ps.name, python_exe, on_progress);
            if !ok {
                failed += 1;
                failures.push((ps.name.clone(), format!("Uninstall failed: {err}")));
                continue;
            }
        }

        on_progress(
            "info",
            &format!("{}: 安裝 {}=={ver}...", ps.name, ps.name),
        );

        let mut cmd = Command::new(python_exe);
        cmd.args([
            "-m",
            "pip",
            "install",
            "--no-index",
            "--find-links",
            &source_path.display().to_string(),
            &whl.path.display().to_string(),
        ]);

        let t0 = Instant::now();
        match run_command_with_timeout(cmd, Duration::from_secs(120)) {
            Ok((0, _, _)) => {
                on_progress(
                    "success",
                    &format!(
                        "{}: 已安裝 v{ver} ({:.1}s)",
                        ps.name,
                        t0.elapsed().as_secs_f64()
                    ),
                );
                updated += 1;
            }
            Ok((_code, stdout, stderr)) => {
                let err = if !stderr.trim().is_empty() {
                    stderr.trim().to_string()
                } else {
                    stdout.trim().to_string()
                };
                on_progress("error", &format!("{}: FAILED - {err}", ps.name));
                failed += 1;
                failures.push((ps.name.clone(), err));
            }
            Err(msg) => {
                on_progress("error", &format!("{}: FAILED - {msg}", ps.name));
                failed += 1;
                failures.push((ps.name.clone(), msg));
            }
        }
    }

    clear_pip_cache();
    UpdateResult {
        total: to_process.len(),
        updated,
        failed,
        failures,
    }
}

/// Result of `pip check`, split into what the updater can act on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DependencyCheck {
    /// Normalized names of required packages that are not installed.
    pub missing: Vec<String>,
    /// Other problems (e.g. wrong version installed), as raw `pip check` lines.
    pub conflicts: Vec<String>,
}

impl DependencyCheck {
    pub fn is_clean(&self) -> bool {
        self.missing.is_empty() && self.conflicts.is_empty()
    }
}

/// Parse `pip check` output.
///
/// Lines look like:
///   `i2c-driver 2.0.3 requires pysub20, which is not installed.`
///   `foo 1.0 has requirement bar>=2.0, but you have bar 1.0.`
pub fn parse_pip_check_output(output: &str) -> DependencyCheck {
    let mut check = DependencyCheck::default();
    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("No broken requirements") {
            continue;
        }
        if let (Some(start), Some(end)) = (line.find(" requires "), line.rfind(", which is not installed")) {
            let begin = start + " requires ".len();
            if begin < end {
                let name = normalize_name(line[begin..end].trim());
                if !name.is_empty() && !check.missing.contains(&name) {
                    check.missing.push(name);
                }
                continue;
            }
        }
        if !check.conflicts.iter().any(|c| c == line) {
            check.conflicts.push(line.to_string());
        }
    }
    check
}

/// Run `pip check` in the target venv.
pub fn check_dependencies(python_exe: &Path) -> Result<DependencyCheck, String> {
    let mut cmd = Command::new(python_exe);
    cmd.args(["-m", "pip", "check"]);
    match run_command_with_timeout(cmd, Duration::from_secs(60)) {
        // pip check exits 0 when clean and 1 when it found problems.
        Ok((0, stdout, _)) | Ok((1, stdout, _)) => Ok(parse_pip_check_output(&stdout)),
        Ok((code, stdout, stderr)) => Err(format!(
            "pip check failed (code {code}): {}",
            if stderr.trim().is_empty() { stdout.trim() } else { stderr.trim() }
        )),
        Err(msg) => Err(format!("pip check failed: {msg}")),
    }
}

/// Missing dependencies that can be installed from `source_path`.
pub fn fixable_missing(check: &DependencyCheck, source_path: &Path) -> Vec<String> {
    let available = scan_packages(source_path);
    check
        .missing
        .iter()
        .filter(|name| available.contains_key(name.as_str()))
        .cloned()
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct RepairResult {
    /// Dependencies installed by this run.
    pub installed: Vec<String>,
    /// Dependencies whose install failed: (name, error).
    pub failures: Vec<(String, String)>,
    /// Dependencies that are missing but have no wheel in the source folder.
    pub not_in_source: Vec<String>,
    /// Problems still reported by `pip check` after the repair (raw lines).
    pub remaining: Vec<String>,
}

/// Install any missing dependency reported by `pip check` from the source folder.
///
/// Needed because a package that is already up to date is never re-installed,
/// so a dependency added to it later would otherwise never be installed.
pub fn repair_missing_dependencies(
    python_exe: &Path,
    source_path: &Path,
    on_progress: &mut dyn FnMut(&str, &str),
) -> RepairResult {
    let mut result = RepairResult::default();

    on_progress("info", "相依套件檢查 (pip check)...");
    let check = match check_dependencies(python_exe) {
        Ok(c) => c,
        Err(msg) => {
            on_progress("error", &msg);
            result.remaining.push(msg);
            return result;
        }
    };
    if check.is_clean() {
        on_progress("success", "相依套件完整");
        return result;
    }

    let fixable = fixable_missing(&check, source_path);
    for name in &check.missing {
        if !fixable.contains(name) {
            on_progress(
                "error",
                &format!("{name}: 缺少此相依套件，且 packages 來源中沒有它的 .whl"),
            );
            result.not_in_source.push(name.clone());
        }
    }

    for name in &fixable {
        on_progress("info", &format!("{name}: 補裝缺少的相依套件..."));
        let mut cmd = Command::new(python_exe);
        cmd.args([
            "-m",
            "pip",
            "install",
            "--no-index",
            "--find-links",
            &source_path.display().to_string(),
            name.as_str(),
        ]);
        let t0 = Instant::now();
        match run_command_with_timeout(cmd, Duration::from_secs(120)) {
            Ok((0, _, _)) => {
                on_progress(
                    "success",
                    &format!("{name}: 已補裝 ({:.1}s)", t0.elapsed().as_secs_f64()),
                );
                result.installed.push(name.clone());
            }
            Ok((_code, stdout, stderr)) => {
                let err = if stderr.trim().is_empty() { stdout.trim().to_string() } else { stderr.trim().to_string() };
                on_progress("error", &format!("{name}: 補裝失敗 - {err}"));
                result.failures.push((name.clone(), err));
            }
            Err(msg) => {
                on_progress("error", &format!("{name}: 補裝失敗 - {msg}"));
                result.failures.push((name.clone(), msg));
            }
        }
    }
    clear_pip_cache();

    match check_dependencies(python_exe) {
        Ok(after) => {
            for name in &after.missing {
                result.remaining.push(format!("missing: {name}"));
            }
            for line in &after.conflicts {
                on_progress("error", &format!("相依版本問題: {line}"));
                result.remaining.push(line.clone());
            }
            if after.is_clean() {
                on_progress("success", "相依套件完整");
            }
        }
        Err(msg) => {
            on_progress("error", &msg);
            result.remaining.push(msg);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_normalize_name() {
        assert_eq!(normalize_name("Scope_Driver"), "scope-driver");
        assert_eq!(normalize_name("test.matrix"), "test-matrix");
        assert_eq!(normalize_name("am__shared"), "am-shared");
    }

    #[test]
    fn test_scan_packages_sorts_newest_first() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("test_matrix-1.0.0-py3-none-any.whl"), b"").unwrap();
        fs::write(dir.path().join("test_matrix-1.10.0-py3-none-any.whl"), b"").unwrap();
        fs::write(dir.path().join("test_matrix-1.2.0-py3-none-any.whl"), b"").unwrap();

        let vers = get_all_versions("test-matrix", dir.path());
        assert_eq!(vers, vec!["1.10.0", "1.2.0", "1.0.0"]);
    }

    #[test]
    fn test_check_updates_statuses() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("pkg_a-2.0.0-py3-none-any.whl"), b"").unwrap();
        fs::write(dir.path().join("pkg_b-1.0.0-py3-none-any.whl"), b"").unwrap();
        fs::write(dir.path().join("pkg_c-1.0.0-py3-none-any.whl"), b"").unwrap();

        let available = scan_packages(dir.path());
        let mut installed = HashMap::new();
        installed.insert("pkg-a".to_string(), Some("1.0.0".to_string()));
        installed.insert("pkg-b".to_string(), Some("1.0.0".to_string()));
        installed.insert("pkg-c".to_string(), None);
        installed.insert("pkg-d".to_string(), Some("1.0.0".to_string()));

        let pkgs = vec![
            "pkg-a".to_string(),
            "pkg-b".to_string(),
            "pkg-c".to_string(),
            "pkg-d".to_string(),
        ];
        let statuses = check_updates(&pkgs, &installed, &available);
        assert_eq!(statuses[0].status, STATUS_UPDATE_AVAILABLE);
        assert_eq!(statuses[1].status, STATUS_UP_TO_DATE);
        assert_eq!(statuses[2].status, STATUS_NOT_INSTALLED);
        assert_eq!(statuses[3].status, STATUS_NOT_IN_SOURCE);
    }

    #[test]
    fn test_parse_pip_check_output() {
        let out = "\
i2c-driver 2.0.3 requires pysub20, which is not installed.
gpio-driver 3.1.4 requires pysub20, which is not installed.
acbel-r90000 1.0.0 requires usb-hid, which is not installed.
foo 1.0 has requirement bar>=2.0, but you have bar 1.0.
";
        let check = parse_pip_check_output(out);
        assert_eq!(check.missing, vec!["pysub20", "usb-hid"]);
        assert_eq!(check.conflicts, vec!["foo 1.0 has requirement bar>=2.0, but you have bar 1.0."]);
        assert!(!check.is_clean());

        let clean = parse_pip_check_output("No broken requirements found.\n");
        assert!(clean.is_clean());
    }

    #[test]
    fn test_fixable_missing_only_returns_wheels_in_source() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("pysub20-0.0.2-py3-none-any.whl"), b"").unwrap();
        fs::write(dir.path().join("usb_hid-0.2.1-py3-none-any.whl"), b"").unwrap();

        let check = DependencyCheck {
            missing: vec!["pysub20".into(), "usb-hid".into(), "mangum".into()],
            conflicts: vec![],
        };
        assert_eq!(fixable_missing(&check, dir.path()), vec!["pysub20", "usb-hid"]);
    }
}
