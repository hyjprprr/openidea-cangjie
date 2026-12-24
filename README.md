# OpenIDEA 仓颉语言支持插件

为 OpenIDEA 增加仓颉（Cangjie）语言支持。

## 功能

- `.cj` 文件识别、语法高亮、注释 / 缩进 / 配对规则
- 新建项目生成器（Executable / Library / OHOS module）、`.cj` 文件模板与代码片段
- 主语言服务器 `cangjie-analyzer`（纯 tree-sitter，不依赖 SDK）：大纲、语义高亮、折叠、定义跳转、引用、悬停、选择范围、补全、语法错误与未使用 import 诊断
- 兜底语言服务器 `cangjie-lsp`（官方 `LSPServer.exe`）：analyzer 不可用时自动接管，提供编译器级语义能力
- 启动时检测 `cangjie-analyzer`，缺失时提示并从 GitHub Release 一键下载安装
- 数字字面量千分位与类型后缀的整体着色（`syntax-decorations` wasm）

## 依赖

- [OpenIDEA](https://github.com/l0ng-ai/openidea)（API `^1.24`）
- [cangjie-analyzer](https://github.com/hyjprprr/cangjie-analyzer)（主 LSP，可在插件内自动下载安装）
- 可选：仓颉 SDK（官方 `LSPServer.exe` 兜底）
- 构建 wasm：Rust 稳定版与 `wasm32-wasip2` target

下载 `cangjie-analyzer` 后，OpenIDEA 会打开本插件的权限页：请在 `process:cangjie-analyzer` 处选择 `~/.cargo/bin/cangjie-analyzer(.exe)` 并允许，IDE 会自动将激活的语言服务器切换为 `cangjie-analyzer`（无需重启）。也可随时运行命令 `Cangjie: Approve Analyzer Permission` 打开该页面。

## 权限说明

插件在 `plugin.toml` 中声明的能力均用于以下用途：

- `net:api.github.com`、`net:github.com`、`net:*.githubusercontent.com`：启动时检测 `cangjie-analyzer`，缺失时查询 `hyjprprr/cangjie-analyzer` 的最新 Release 元数据并下载对应平台的 `.gz` 与 `.sha256` 校验文件（下载前校验 SHA-256 与可执行文件头）。
- `fs.read:~/.cargo/bin`、`fs.write:~/.cargo/bin/cangjie-analyzer.exe`、`fs.write:~/.cargo/bin/cangjie-analyzer`：检测是否已安装，并把下载的 analyzer 写入该目录（已在 PATH 中）。
- `fs.read:~/.cangjie-sdk`：检测仓颉 SDK 内是否已有 analyzer，避免重复下载。
- `editor.read`：`syntax-decorations` provider 的宿主前置要求，用于给 `.cj` 文件提供数字字面量着色。
- `process:cangjie-analyzer`、`process:LSPServer.exe`：由 `languages/cangjie.toml` 的 `[[language-servers]]` 自动派生，用于启动主语言服务器与官方兜底语言服务器。

## 安装

把本目录绝对路径写入 `%APPDATA%\ai.l0ng.openidea\plugins\links.json` 的 `paths`，或在 IDE 中通过 `Settings > Plugins > Install Plugin from Disk…` 加载，然后重启 OpenIDEA。
