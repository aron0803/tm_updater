# AGENTS.md

Refute my opinion if a better option exists, and explain why.
Always tell the truth, no sugarcoating.
Use Python in `.venv` environment.
Avoid icon in files or code.
File structure:
  frontend: ./src/updater/gui/frontend
  backend: ./src/updater
always reply by using Traditional Chinese (繁體中文)

## Release Workflow

When asked to 'upload' or 'push to PNT52', this means copying built distribution files to the PNT52 network share, NOT building the files. The upload step comes AFTER the build step.

Standard release workflow:
1. Smart commit
2. Version bump (`pyproject.toml`)
3. Changelog update (`docs/CHANGELOG.md`, `docs/RELEASE_NOTES.md`, `docs/RELEASE_NOTES_ZH.md`)
4. Build (`scripts/build_gui.bat` / `scripts/build_updater.bat`)
5. Git push (`origin`)
6. Publish GitHub Release / upload to PNT52 network share (always confirm upload destination before proceeding)

## Issue Management

Default reporter: Vincent Lee (dev)

## Release Workflow & Changelog Hub Sync

When a new `.whl` is built and uploaded to `T:\Test_Matrix\packages` (or `\\pnt52\研發本部_技術服務處_公用\Test_Matrix\packages`), you **MUST** also update `T:\Test_Matrix\packages\changelog.html` (along with `changelog_data.js` and `changelog_data.json`):

1. Ensure `CHANGELOG_中文.md` (preferred by the hub parser) and `CHANGELOG.md` contain the new version entry in Keep a Changelog format (`## [x.y.z] - YYYY-MM-DD`, `- **標題**：說明`).
2. After uploading the `.whl`, run the Changelog Hub generator with `--deploy`:
   ```bash
   python D:\4.git\Chamber_Driver\scripts\generate_changelog_hub.py --packages-dir "T:\Test_Matrix\packages" --deploy
   ```
