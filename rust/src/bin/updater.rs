use clap::Parser;
use std::path::PathBuf;
use tm_updater::core::{
    check_dependencies, check_updates, fixable_missing, get_installed_versions_batch,
    install_updates, repair_missing_dependencies, scan_packages, UPDATABLE_STATUSES,
};
use tm_updater::launcher::{launch_executable, should_launch};
use tm_updater::target::{pick_source, resolve_target, resolve_venv_arg, ORIGIN_CLI};
use tm_updater::VERSION;

#[derive(Parser, Debug)]
#[command(
    name = "updater",
    version = VERSION,
    about = "Test Matrix Package Updater - installs .whl packages from a local or network source"
)]
struct Cli {
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    source: Option<String>,
    #[arg(long)]
    venv: Option<String>,
    #[arg(long, num_args = 0..)]
    packages: Option<Vec<String>>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    debug: bool,
}

fn cli_progress(level: &str, message: &str) {
    let prefix = match level {
        "error" => "  [ERROR] ",
        _ => "  ",
    };
    println!("{prefix}{message}");
}

fn main() {
    println!("Test Matrix Updater (v{VERSION})");
    let cli = Cli::parse();

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let cwd = std::env::current_dir().unwrap_or_else(|_| exe_dir.clone());

    let mut target = match resolve_target(cli.project.as_deref(), &exe_dir, &cwd) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[ERROR] {e}");
            std::process::exit(2);
        }
    };

    if let Some(venv_arg) = &cli.venv {
        match resolve_venv_arg(venv_arg) {
            Ok(py) => target.python_exe = Some(py),
            Err(e) => {
                eprintln!("[ERROR] {e}");
                std::process::exit(2);
            }
        }
    }

    let source_res = pick_source(
        &target.config,
        Some(&exe_dir),
        cli.source.as_deref(),
        ORIGIN_CLI,
        &target.config_origin,
        Some(&cwd),
        true,
    );

    if cli.debug {
        println!("[DEBUG] {}", target.describe());
    }

    let Some(python_exe) = target.python_exe else {
        eprintln!("[ERROR] No Python venv found. Use --project or --venv.");
        std::process::exit(2);
    };

    if !source_res.error.is_empty() {
        eprintln!("[ERROR] {}", source_res.error);
        std::process::exit(1);
    }

    let packages = cli.packages.unwrap_or_else(|| target.config.packages.clone());
    let available = scan_packages(&source_res.path);
    let installed = get_installed_versions_batch(&python_exe, &packages);
    let statuses = check_updates(&packages, &installed, &available);

    for s in &statuses {
        println!(
            "  {:<28} installed={:<10} available={:<10} [{}]",
            s.name,
            s.installed.as_deref().unwrap_or("-"),
            s.available.as_deref().unwrap_or("-"),
            s.status
        );
    }

    // Packages that are up to date can still miss a dependency added later.
    let fixable_deps = match check_dependencies(&python_exe) {
        Ok(dep) => {
            let fixable = fixable_missing(&dep, &source_res.path);
            for name in &dep.missing {
                if fixable.contains(name) {
                    println!("  [missing dependency] {name} (will install from source)");
                } else {
                    println!("  [missing dependency] {name} (no wheel in source)");
                }
            }
            for line in &dep.conflicts {
                println!("  [dependency conflict] {line}");
            }
            fixable
        }
        Err(msg) => {
            eprintln!("[ERROR] {msg}");
            Vec::new()
        }
    };

    if cli.dry_run {
        println!("[DRY-RUN] No changes applied.");
        return;
    }

    let updatable_count = statuses
        .iter()
        .filter(|s| UPDATABLE_STATUSES.contains(&s.status.as_str()))
        .count();

    if updatable_count == 0 && fixable_deps.is_empty() {
        println!("All packages are up to date.");
        return;
    }

    let mut logger = |lvl: &str, msg: &str| cli_progress(lvl, msg);
    let mut result = install_updates(
        &statuses,
        &python_exe,
        &source_res.path,
        None,
        false,
        &mut logger,
    );
    let repair = repair_missing_dependencies(&python_exe, &source_res.path, &mut logger);
    result.absorb_repair(&repair);

    println!(
        "Summary: total={}, updated={}, failed={}",
        result.total, result.updated, result.failed
    );

    if target.config.launcher.enabled
        && !target.config.launcher.executable.is_empty()
        && should_launch(&target.config.launcher.mode, &result)
    {
        if let Err(e) = launch_executable(&target.config, &python_exe) {
            eprintln!("[ERROR] Launch failed: {e}");
        }
    }

    if !result.all_success() {
        std::process::exit(1);
    }
}
