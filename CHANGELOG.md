# What's New

## 0.0.4

### Security

- Run/Debug PowerShell launchers no longer interpolate project paths into script text. Paths are passed as separate arguments to fixed scripts, so directory names containing quotes (including smart quotes) cannot be interpreted as PowerShell code.

## 0.0.3

### Language support

- Cangjie file recognition, syntax highlighting, semantic tokens and code folding for multi-line blocks and `/* ... */` comments.
- Project/file templates, snippets, file icons and project generators.
- Language server integration: go-to-definition, references, hover, completion, inline completion, inlay hints, document highlight, selection range, rename, code actions and formatting (when the SDK's `cjfmt` is available).

### Run and Debug

- `cjpm` run configurations (`Cangjie: Build` / `Run` / `Test` / `Debug`) for projects with `cjpm.toml`, including multiple modules.
- Single-file Run/Debug with `cjc` when no `cjpm.toml` is found above the file; output is written under `.openidea/cangjie-run`, and Debug compiles with `-g`.
- Fixed invalid run configuration ids for nested module paths such as `vendor/cj-tauri`.

### Analyzer management

- One-click install and update of `cangjie-analyzer` from GitHub Releases.
- Periodic update check every 30 minutes while the analyzer is running; failed or slow network checks only write a log entry.
- Updates stop the running analyzer, replace the binary and guide re-approval of `process:cangjie-analyzer`.

### Notes

- On Windows, single-file runs use generated PowerShell scripts and static `cjc` builds; approve `process:powershell.exe` when prompted.
- Single-file Debug compiles with `-g` and runs in the terminal; it does not auto-attach the CodeLLDB debugger yet.
