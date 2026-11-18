# CLAUDE.md

Refute my opinion if a better option exists, and explain why.
Always tell the truth, no sugarcoating.
Use Python in .venv environment.
Avoid icon in files or code.
File structure:
  frontend: ./src/updater/gui/frontend
  backend: ./src/updater
always reply by using Traditional Chinese (繁體中文)

## Release Workflow

Standard release workflow:
1. **Smart Commit**: Review git changes and commit logically using conventional commit format
2. **Version Bump**: Increment version in `pyproject.toml`
3. **Changelog Update**: Update `docs/CHANGELOG.md` and release notes
4. **Build**: Build executable using Nuitka (`scripts/build_gui.bat` / `scripts/build_updater.bat`)
5. **Git Push**: Push commits and tags to `origin` (`https://github.com/aron0803/tm_updater`)
6. **Publish Release**: Create GitHub release and upload binary assets (`updater_gui.exe`, `updater_gui.zip`, `updater.zip`)

## Git Management

- Branch naming: `feature/*`, `fix/*`, `refactor/*`
- Main development branch: `main`
- Reference documentation: `docs/git-management.md`, `docs/ReleaseRule.md`, `docs/IssueRule.md`

## Release Workflow & Changelog Hub Sync

When a new `.whl` is built and uploaded to `T:\Test_Matrix\packages` (or `\\pnt52\研發本部_技術服務處_公用\Test_Matrix\packages`), you **MUST** also update `T:\Test_Matrix\packages\changelog.html` (along with `changelog_data.js` and `changelog_data.json`):

1. Ensure `CHANGELOG_中文.md` (preferred by the hub parser) and `CHANGELOG.md` contain the new version entry in Keep a Changelog format (`## [x.y.z] - YYYY-MM-DD`, `- **標題**：說明`).
2. After uploading the `.whl`, run the Changelog Hub generator with `--deploy`:
   ```bash
   python D:\4.git\Chamber_Driver\scripts\generate_changelog_hub.py --packages-dir "T:\Test_Matrix\packages" --deploy
   ```
