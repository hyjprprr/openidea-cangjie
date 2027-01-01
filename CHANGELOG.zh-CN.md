# 新功能

## 0.0.4

### 安全修复

- Run/Debug 的 PowerShell 启动脚本不再把项目路径拼接进脚本文本，改为将路径作为独立参数传给固定脚本；目录名中的引号（包括弯引号）不会再被当作 PowerShell 代码解析。

## 0.0.3

### 语言支持

- 仓颉（`.cj`）文件识别、语法高亮、语义高亮，以及多行代码块和 `/* ... */` 块注释的代码折叠。
- 项目/文件模板、代码片段、文件图标与项目生成器。
- 语言服务器能力：定义跳转、引用查找、悬停、补全、行内补全、inlay hints、文档高亮、选择范围、重命名、code actions，以及格式化（检测到 SDK 的 `cjfmt` 时启用）。

### 运行与调试

- 含 `cjpm.toml` 的项目自动提供 `Cangjie: Build` / `Run` / `Test` / `Debug` 运行配置，支持多模块项目。
- 文件向上找不到 `cjpm.toml` 时，支持用 `cjc` 直接编译运行/调试单文件；产物输出到 `.openidea/cangjie-run`，Debug 会加 `-g` 编译。
- 修复嵌套模块路径（例如 `vendor/cj-tauri`）下运行配置 id 非法的问题。

### Analyzer 管理

- 支持从 GitHub Releases 一键安装和更新 `cangjie-analyzer`。
- analyzer 运行期间每 30 分钟检查一次更新；网络慢或失败时只写日志，不影响插件运行。
- 更新流程会先停止旧 analyzer、替换二进制，并引导重新批准 `process:cangjie-analyzer`。

### 说明

- Windows 下单文件运行使用生成的 PowerShell 脚本和静态链接的 `cjc` 产物；首次使用请批准 `process:powershell.exe`。
- 单文件 Debug 目前会以 `-g` 编译并在终端运行，暂不会自动附加 CodeLLDB 调试器。
