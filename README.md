# OpenIDEA 仓颉语言支持插件

为 OpenIDEA 增加仓颉（Cangjie）语言支持。

## 功能

- `.cj` 文件识别、语法高亮、注释 / 缩进 / 配对规则、代码折叠（多行 `{}` 块与 `/* ... */` 块注释）
- 新建项目生成器（Executable / Library / OHOS module）、`.cj` 文件模板与代码片段
- 主语言服务器 `cangjie-analyzer`（纯 tree-sitter，不依赖 SDK）：大纲、语义高亮、折叠、定义跳转、引用、悬停、选择范围、补全、行内补全、行内类型/形参名提示、语法错误与未使用 import 诊断、文档级重命名、移除未使用导入快速修复；编辑器内编辑与外部文件变动会实时更新索引；检测到仓颉 SDK 的 `cjfmt` 时还提供格式化/选区格式化
- 兜底语言服务器 `cangjie-lsp`（官方 `LSPServer.exe`）：analyzer 不可用时自动接管，提供编译器级语义能力
- 启动时检测 `cangjie-analyzer`，缺失时提示并从 GitHub Release 一键下载安装
- 定时更新检查：IDE 开启且 `cangjie-analyzer` 正在运行时每 30 分钟查询一次 GitHub 最新 Release，发现新版本会弹窗提示；更新时先通知 analyzer 退出、再替换二进制，随后打开权限页引导重新批准 `process:cangjie-analyzer`；网络失败只写日志不打扰用户
- 数字字面量千分位与类型后缀的整体着色（`syntax-decorations` wasm）
- `cjpm` 运行配置：含 `cjpm.toml` 的项目自动提供 `Cangjie: Build`（`cjpm build`）、`Cangjie: Run`（`cjpm run`）、`Cangjie: Test`（`cjpm test`，结果进入测试树）、`Cangjie: Debug`（`cjpm run -g`，带 CodeLLDB 调试适配器）；支持 `**/cjpm.toml` 递归标记的 IDE 也能在包含多个子模块的目录中列出这些配置
- `.cj` 文件右键菜单 `Cangjie: Run` / `Cangjie: Debug`：在当前文件所属的 `cjpm.toml` 模块目录打开 IDE 终端执行 `cjpm run` / `cjpm run -g`（与 `cargo run` 一样，仓颉的运行单位是模块而非单个源文件），不要求工作区根目录放 `cjpm.toml`；原生 Run/Debug 按钮需 IDE 内置 `.cj` 上下文运行支持
- 单文件编译运行：右键的 `.cj` 文件向上找不到 `cjpm.toml` 时，改用 `cjc` 直接编译运行（输出到项目的 `.openidea/cangjie-run/`，Windows 下使用 `--static`）；`Cangjie: Debug` 会加 `-g` 编译并运行（带调试信息，不会自动 attach 调试器）。`cjc` 优先从 `~/.cangjie-sdk/*/cangjie/build-tools/bin/` 自动查找，否则使用 `PATH` 中的 `cjc`

## 依赖

- [OpenIDEA](https://github.com/l0ng-ai/openidea)（API `^1.24`）
- [cangjie-analyzer](https://github.com/hyjprprr/cangjie-analyzer)（主 LSP，可在插件内自动下载安装）
- 可选：仓颉 SDK（官方 `LSPServer.exe` 兜底）
- 构建 wasm：Rust 稳定版与 `wasm32-wasip2` target

下载 `cangjie-analyzer` 后，OpenIDEA 会打开本插件的权限页：请在 `process:cangjie-analyzer` 处选择 `~/.cargo/bin/cangjie-analyzer(.exe)` 并允许，IDE 会自动将激活的语言服务器切换为 `cangjie-analyzer`（无需重启）。也可随时运行命令 `Cangjie: Approve Analyzer Permission` 打开该页面。

## 权限说明

插件在 `plugin.toml` 中声明的能力均用于以下用途：

- `net:api.github.com`、`net:github.com`、`net:*.githubusercontent.com`：启动时检测 `cangjie-analyzer`，缺失时查询 `hyjprprr/cangjie-analyzer` 的最新 Release 元数据并下载对应平台的 `.gz` 与 `.sha256` 校验文件（下载前校验 SHA-256 与可执行文件头）；运行中每 30 分钟查询最新 Release 以检查更新。
- `lsp:cangjie-analyzer`：向正在运行的 analyzer 发送其扩展请求 `cangjie/version`（查询本地版本）与 `cangjie/stop`（更新前停止旧进程以释放可执行文件）。
- `storage`：记录已提示过的版本，避免同一版本每 30 分钟重复弹出更新通知。
- `fs.read:~/.cargo/bin`、`fs.write:~/.cargo/bin/cangjie-analyzer.exe`、`fs.write:~/.cargo/bin/cangjie-analyzer`：检测是否已安装，并把下载的 analyzer 写入该目录（已在 PATH 中）。
- `fs.read:~/.cangjie-sdk`：检测仓颉 SDK 内是否已有 analyzer，避免重复下载。
- `editor.read`：`syntax-decorations` provider 的宿主前置要求，用于给 `.cj` 文件提供数字字面量着色。
- `process:cangjie-analyzer`、`process:LSPServer.exe`：由 `languages/cangjie.toml` 的 `[[language-servers]]` 自动派生，用于启动主语言服务器与官方兜底语言服务器。
- `process:powershell.exe`、`process:sh`：右键 Run / Debug 通过系统命令解释器（Windows PowerShell / Unix `sh`）切到模块或源文件目录执行 `cjpm` / `cjc`，不再需要单独的 runner 可执行文件。
- `process:cjpm`：显式声明的 optional 能力，用于右键 Run/Debug 的终端启动以及 `[[contributes.runConfigurations]]` 的构建、运行、测试与调试配置；需在 **设置 › 插件** 中批准 `cjpm` 的可执行文件（IDE 会固定绝对路径与哈希）。配置由 wasm 扫描项目（含多模块子项目）中的 `cjpm.toml` 动态生成并设置正确的 `cwd`；OHOS 模块的实际构建走 DevEco/Hvigor，上述 `cjpm` 配置面向标准仓颉项目。
- `process:codelldb`：由 `languages/cangjie.toml` 的 `[debugger]` 自动派生，用于 Debug 启动 DAP 适配器；可在 **设置 › 语言和框架 › 语言服务器** 中安装 CodeLLDB。

## 配置仓颉 SDK（跨平台，无需修改系统环境变量）

不需要先运行 `setup-env.ps1`：OpenIDEA 的 **设置 › 插件** 对每一项 `process:` 权限都提供 **Choose executable…**（可选 Global / Project 作用域），可以直接指定 SDK 中的可执行文件，不依赖 PATH 里是否有 `cjpm` / `LSPServer`：

| 权限 | 推荐选择 |
| --- | --- |
| `process:cjpm` | `<Cangjie SDK>/build-tools/tools/bin/cjpm`（Linux/macOS 无 `.exe`） |
| `process:LSPServer.exe` | `<Cangjie SDK>/build-tools/tools/bin/LSPServer`（名称仅是权限标识，可指向任意平台的可执行文件） |
| `process:cangjie-analyzer` | 插件自动下载的 `~/.cargo/bin/cangjie-analyzer(.exe)` |
| `process:codelldb` | 在 **设置 › 语言和框架 › 语言服务器** 中安装 CodeLLDB（仅 Debug 需要） |

右击 `.cj` 文件选 **Cangjie: Run** / **Cangjie: Debug** 会在模块目录的 IDE 终端中执行 `cjpm run` / `cjpm run -g`（后者带调试符号，但不会自动 attach 调试器）；要使用原生断点与单步，需在权限页批准 `process:codelldb`、安装 CodeLLDB，并从 Run/Debug 配置下拉框启动 `Cangjie: Debug`。仓颉 SDK 自带 `cjdb.exe`（LLDB + 仓颉插件）但没有 `lldb-dap`，因此当前用 CodeLLDB 提供原生调试；仓颉字符串、集合类型和协程的变量渲染可能不准确。

若 `cjpm` 构建时提示找不到编译器或动态库，说明启动 IDE 的环境还缺少 SDK 的库目录，按平台执行 SDK 官方脚本后再启动 OpenIDEA：

- Windows：`& "<SDK>/build-tools/envsetup.ps1"`
- Linux / macOS：`source "<SDK>/build-tools/envsetup.sh"`

也可不碰系统环境，在项目级 `.openidea/run.toml` 或 `.envrc`（direnv）里设置 `CANGJIE_HOME` 与 `PATH`；`setup-env.ps1` 仅作为 Windows 下的一键便捷脚本保留。注意：出于沙箱限制，插件设置只能新增环境变量，不能覆盖 `PATH` 等已有变量，因此可执行文件选择与库路径仍需通过上述方式提供。

格式化能力由 `cangjie-analyzer` 从 `CANGJIE_HOME` / `DEVECO_CANGJIE_HOME`、`PATH` 或 `~/.cangjie-sdk` 中查找 `cjfmt(.exe)`；找不到时不会声明格式化能力（不影响其他功能）。由于索引是纯语法级的，重命名仅作用于当前文件以避免误改其他文件中的同名符号；行内类型提示仅覆盖字面量可推断类型与已声明的函数返回类型，形参名提示在签名唯一时显示，歧义时留空。

## 安装

把本目录绝对路径写入 `%APPDATA%\ai.l0ng.openidea\plugins\links.json` 的 `paths`，或在 IDE 中通过 `Settings > Plugins > Install Plugin from Disk…` 加载，然后重启 OpenIDEA。
