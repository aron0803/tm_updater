# Changelog

All notable changes to the Updater microservice will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.5.3] - 2026-12-09

### Added
- native Rust backend: `updater_gui.exe` and `updater.exe` are now single-file Rust executables (WebView2 GUI, same Vue frontend), built with `scripts/build_rust.bat`
- missing dependency repair: scan and update run `pip check` and install any missing dependency that has a wheel in the packages source. A package that is already up to date is never reinstalled, so a dependency added to it later (for example `i2c_driver` needing `pysub20`) was never installed before
- CLI `--dry-run` lists missing dependencies; a normal run repairs them even when all packages are up to date

### Changed
- a missing dependency with no wheel in the source, or a version conflict, is shown as an error in the log but does not fail the run (the updater cannot fix it)

### Fixed
- Python backend `install_whl` no longer uses `--no-deps`; it resolves dependencies from the same source folder, matching the Rust backend
- GUI WebView2 data folder moved to `%LOCALAPPDATA%` (no write access needed next to the exe), and a fatal start error now shows a dialog instead of closing silently

## [1.5.2] - 2026-10-29

### Changed
- the GUI runtime state file is now **`updater_state.toml`** (was `updater_state.json`): Windows / UNC paths stay readable as literal strings (`source = '\\pnt52\...\packages'`) and it matches the format the operator already edits (`updater.toml`). A 1.5.1 JSON file is still read and is migrated to TOML on the next save (spec: `gui_folder_dialog_spec.md` section 3.3)

## [1.5.1] - 2026-10-29

### Fixed
- folder picker (`browse`) actually works on pywebview 6.2.1: `Window.create_file_dialog(webview.FileDialog.FOLDER)` instead of the removed module-level call, and a failed dialog is now reported instead of doing nothing
- an unreadable/unreachable `source` (offline `\pnt52` share) no longer looks like "nothing to update": the source is reported with its origin and an error (spec: `target_resolution_spec.md` section 6)

### Added
- packages (whl) source can be changed at runtime from the GUI: `set_source()` / `choose_source_folder()`
- chosen project / packages folders are remembered in `updater_state.json` (next to the exe, falling back to `%LOCALAPPDATA%\Test Matrix\Updater`); 「還原自動」 clears a choice so the automatic chain takes over again — `updater.toml` is never overwritten, and a deployment that never picks a folder keeps `toml → wheels folder above the updater → built-in` (spec: `gui_folder_dialog_spec.md` section 3.3)
- default source falls back to the wheels folder one level above the updater when no updater.toml sets one (`exe_sibling`)
- `build_gui_pyinstaller.bat` + `scripts/entry_gui.py`: PyInstaller test build with a pywebview 6.2.1 gate

### Changed
- target bar shows project / venv / source on separate rows; window default width 1200, minimum size 900x420
- the window now opens centered on the screen: `create_window(screen=...)` instead of hand-computed `x/y`, which pywebview scaled a second time by DPI (off-center / off-screen on 125%–150% displays)
- `pywebview` pinned to `==6.2.1` (was `>=5.0`)

## [1.5.0] - 2026-10-28

### Added
- `--project <folder>` on both CLI and GUI: the updater can now live anywhere and still update a chosen project folder (spec: `docs/specs/target_resolution_spec.md`)
- `src/updater/target.py`: single injectable resolver for project root / config / venv / source, unit-tested without touching the machine
- GUI target bar (`TargetBar.vue`): shows which folder, venv and whl source are in effect; type a path or pick one with a folder dialog, then everything re-scans
- `scripts/build_gui.bat` now also produces an antivirus-friendly **onefile** build (`dist\onefile\updater_gui.exe`) next to the onedir folder build
- exe version metadata (`--product-name/--company-name/--product-version`) and MSVC toolchain by default instead of forcing MinGW64
- Specs: `docs/specs/target_resolution_spec.md`, `docs/specs/config_encoding_spec.md`

### Fixed
- `updater.toml` saved as UTF-8 with BOM, UTF-16, or zh-TW ANSI/Big5 (cp950) no longer breaks startup; a bad file is reported in the GUI log/target bar and built-in defaults are used (spec: `docs/specs/config_encoding_spec.md`)
- UNC `source` paths (`\\pnt52\...`) are no longer treated as relative — `Path.is_absolute()` returns False for UNC on Python 3.11
- GUI no longer dies silently when no venv is found: it logs how to point at a project folder

## [1.4.0] - 2026-04-24

### Added
- Dual-mode primary button in ActionPanel for enhanced user interaction flexibility

### Changed
- Improved UI responsiveness and layout stability for better user experience

### Fixed
- Surgical auto-update suppression for downgrades to prevent unintended version overwrite

## [1.3.0] - 2026-04-23

### Added
- Version downgrade capability: Users can now select and install older package versions via a dropdown selector in the GUI
- Modal confirmation dialog to prevent accidental downgrades
- Session-level auto-update disabling: When an older version is installed, auto-update is disabled for the current session to prevent overwrites
- Version selection dropdown: Replace static "Available: X.Y.Z" text with interactive dropdown showing all available versions sorted newest-first
- Comprehensive integration tests for version selection and downgrade workflows

### Changed
- PackageTable now displays version selector as dropdown instead of static text
- install_updates() function enhanced to support target_version parameter for versioned installations
- API response includes all available versions for each package

### Fixed
- Auto-update now respects session-level disable flag to prevent version overwrites after manual downgrades

## [1.2.0] - 2026-04-23

### Added
- Vue-based GUI with PyWebView bridge for package management
- Auto-update flow with config-driven initialization
- GUI launcher executable built with Nuitka
- Scan/update separation with concurrent execution
- Post-update executable launcher with mode evaluation
- Comprehensive test suite for CLI, config, core, launcher, and GUI components
- Relocated documentation files to docs/ directory

### Changed
- Refactored main.py as thin CLI wrapper using core, config, and launcher modules
- Enhanced status constants extraction for cleaner code organization

### Fixed
- Resolved code review issues including pipe deadlock and cache staleness

## [1.1.0] - 2026-04-22

### Added
- `updater.toml` configuration file to externalize `DEFAULT_SOURCE` and `MANAGED_PACKAGES`
- Config is loaded from next to the exe; built-in defaults apply when file is absent

## [1.0.0] - 2026-04-22

### Added
- Initial release of Updater microservice
- Standalone exe compiled with Nuitka
- Parallel scanning of wheel files for performance
- Batch version checking via pip list
- Support for dry-run mode
- Package-level independent versioning and deployment
- Microservice architecture with own venv and dependencies

### Changed
- Migrated updater.py from test_matrix root to independent Updater sub-project

[Unreleased]: https://github.com/lwsvincent/tm_updater/compare/updater-1.5.3...HEAD
[1.5.3]: https://github.com/lwsvincent/tm_updater/compare/updater-1.5.2...updater-1.5.3
[1.5.2]: https://github.com/lwsvincent/tm_updater/compare/updater-1.5.1...updater-1.5.2
[1.5.1]: https://github.com/lwsvincent/tm_updater/compare/updater-1.5.0...updater-1.5.1
[1.5.0]: https://github.com/lwsvincent/tm_updater/compare/updater-1.4.0...updater-1.5.0
[1.4.0]: https://github.com/lwsvincent/tm_updater/compare/updater-1.3.0...updater-1.4.0
[1.3.0]: https://github.com/lwsvincent/tm_updater/compare/updater-1.2.0...updater-1.3.0
[1.2.0]: https://github.com/testmatrix/test-matrix/compare/updater-1.1.0...updater-1.2.0
[1.1.0]: https://github.com/testmatrix/test-matrix/compare/updater-1.0.0...updater-1.1.0
[1.0.0]: https://github.com/testmatrix/test-matrix/releases/tag/updater-1.0.0
