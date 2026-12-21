# OpenIDEA 仓颉语言支持插件

一个**纯数据型** OpenIDEA 插件，为 IDE 增加仓颉（Cangjie）语言支持。

> 配套的 language server 见 [`cangjie-analyzer`](https://github.com/hyjprprr/cangjie-analyzer)（独立的 Rust 项目，需自行构建并放到 PATH）。本插件只负责语言定义、模板、片段、高亮规则与两个 server 的 fallback 配置。

功能：

- `File > New Project` 中出现独立分组 **Cangjie**，生成器 **Cangjie Project**，用选项卡选择项目类型（Executable / Library / OHOS module），每种类型生成不同的文件结构（见下表）；Library 类型下还有二级选项 **Static / Dynamic**，决定 `output-type`。
- `File > New` 中出现 **Cangjie Main / Cangjie Class** 文件模板；
- 打开 `.cj` 文件即识别为 Cangjie，按 Scala 风格即时高亮，并带注释/缩进/配对规则；
- 通过独立的 `cangjie-analyzer` 提供大纲、语义高亮、折叠、跳转、引用、悬停、补全，以及语法错误与「未使用 import」灰字诊断（纯语法，不依赖 SDK）；
- 官方 `LSPServer.exe` 作为 fallback：analyzer 不可用时自动接管，提供编译器级语义能力；
- 内置常用仓颉代码片段。

## 原理

插件不写 Rust、不产 WASM。全部能力来自 `plugin.toml` 的声明式贡献：

| 贡献 | 作用 |
| --- | --- |
| `[[contributes.languages]]` | `.cj` 语言识别、注释、缩进、`ui-mode = "Scala"` 即时高亮 |
| `[[language-servers]]`（写在 `languages/cangjie.toml` 内） | 一次只运行一个的 fallback 链：analyzer 主、官方 LSP 兜底 |
| `[[contributes.projectGenerators]]` | 新建项目生成器 |
| `[[contributes.fileTemplates]]` | 新建 `.cj` 文件模板 |
| `[[contributes.snippets]]` | 代码片段 |

高亮是**两层协作**，缺一不可：
- **Lezer 层**（`ui-mode = "Scala"`）：OpenIDEA 里唯一能着色字符串/数字/注释/运算符的层（semantic 层无这些类型的 CSS）。Scala 模式原生支持三引号多行字符串和 `${}` 插值，且字符串内的 `//` 不会被误判为注释。
- **Semantic 层**（`cangjie-analyzer`）：精确着色关键字/类型/函数/属性/变量/参数/常量/命名空间。其 token 类型名严格对齐 OpenIDEA 的 `TYPE_CLASS`（关键字用 `selfKeyword` 以命中 keyword class）。

### 两个语言服务器（一次只运行一个）

`languages/cangjie.toml` 里用数组顺序 + `fallback` 形成 OpenIDEA 的「Only one runs at a time」组，设置页显示为 `Automatic — First available: cangjie-analyzer → cangjie-lsp`：

| 顺序 | 服务器 | 来源 | 能力 | 依赖 |
| --- | --- | --- | --- | --- |
| 1（主） | `cangjie-analyzer` | 独立 Rust 项目 `../cangjie-analyzer` | 大纲、语义高亮、折叠、定义跳转、引用、悬停、选择范围、补全、语法诊断、未使用 import 灰字 | 无（纯 tree-sitter） |
| 2（fallback） | `cangjie-lsp` | 仓颉 SDK | 编译器级语义能力（完整类型感知补全、签名帮助、语义重命名、inlay hints、call/type hierarchy、格式化等） | Cangjie SDK |

只要 analyzer 可用就由它独占服务，官方 fallback 不启动——消除了重复诊断和抢占 semantic-tokens 的问题。analyzer 缺失 / 无法启动时官方自动接管；也可在设置里临时切到「Use only cangjie-lsp」拿回完整语义能力。

`cangjie-analyzer` 需自行构建并放到 PATH（或让插件的 `programChoices` 指向产物）：

```bash
cd ../cangjie-analyzer
cargo build --release
# 把 target/release 加入 PATH
```

## 项目类型与文件结构

| 类型 | 生成的结构 | 包名约定 |
| --- | --- | --- |
| Executable | `cjpm.toml`、`src/main.cj`、`src/greeter.cj` | 根包名 = 项目名（`cjpm init` 默认取父目录名） |
| Library | `cjpm.toml`、`src/lib.cj`、`src/test/lib_test.cj` | 同上，子包 `.test` |
| OHOS module | `cjpm.toml`、`src/main/cangjie/{ability_stage,main_ability,module_entry_entry}.cj` | 固定 `ohos_app_cangjie_entry`（DevEco 约定） |

Library 是单一类型，源码结构固定；静态/动态只是二级选项 **Library type**（Static / Dynamic），渲染为 `cjpm.toml` 里的 `output-type`，两者源码完全一致。事后也可直接改 `output-type` 一行切换。

包名用 `{{name|ident}}` 渲染成合法标识符；鸿蒙模块按 DevEco 约定固定为 `ohos_app_cangjie_entry`，源码目录为 `./src/main/cangjie`。

## 安装

### 1. 配置仓颉 SDK 环境

在本目录下执行：

```powershell
powershell -File setup-env.ps1
```

脚本把 `<Cangjie SDK>/build-tools/tools/bin` 加入用户 PATH，并设置 `CANGJIE_HOME`。
默认 SDK 路径为 `%USERPROFILE%\.cangjie-sdk\26.0\cangjie`，可用 `-SdkRoot` 覆盖。

### 2. 加载插件

本插件是纯数据插件，等价于 `openidea-plugin link`。把本目录的绝对路径写入：

```
%APPDATA%\ai.l0ng.openidea\plugins\links.json
```

```json
{
  "paths": [
    "D:\\path\\to\\openidea-cangjie"
  ]
}
```

也可在 IDE 中用 `Settings > Plugins > Install Plugin from Disk…` 安装本目录。

> 若已安装 `openidea-plugin` CLI，可在对应的 OpenIDEA 源码 checkout 中执行
> `openidea-plugin check` 校验清单，再执行 `openidea-plugin link`。

### 3. 重启 OpenIDEA

语言定义和语言服务器在启动时加载。

## 验证

1. `File > New Project` 出现 “Cangjie Project”，选择项目类型后生成对应的 `cjpm.toml` 与源码；
2. 新建文件可见两个 Cangjie 模板，Class 模板提示输入类名；
3. 打开 `.cj`：状态栏显示 Cangjie，关键字/字符串正确着色；
4. `Settings > Language Servers > Cangjie` 出现单个「Only one runs at a time」组，Automatic 显示 `First available: cangjie-analyzer → cangjie-lsp`，analyzer 标 “In use”；
5. 输入 `main`、`for` 触发片段/LSP 补全；引入未定义符号出现诊断；定义跳转可用；
6. 大纲视图可见类/函数/枚举，代码可折叠，语法错误有波浪线，未使用的 import 显示为灰色并提示 unused；
7. Ctrl+左键跳到依赖符号：项目内的 path 依赖与 `~/.cjpm` 缓存里的 git 依赖源码都能跳；`~/.cjpm` 里的依赖以只读打开（项目外），SDK 标准库无源码则无可跳目标；
8. 若 LSP 未启动，检查 `Settings > Language Servers`、`CANGJIE_HOME` 与 PATH。

## 限制

- cangjie-analyzer 是纯语法分析，无类型信息：补全无类型感知的成员补全，无签名帮助 / 语义重命名 / inlay hints / call & type hierarchy / 格式化；引用 / 跳转 / 悬停是名字级近似（同名符号可能混淆）。需要完整语义能力时，在设置里切到「Use only cangjie-lsp」（需本机仓颉 SDK）。
- 跨文件索引在首次需要时构建（约 1-2 秒）并缓存；跨文件新增声明需重启 IDE 重建索引。
- 依赖源码跳转：项目内 path 依赖与 `~/.cjpm` 缓存依赖的源码可跳；SDK 标准库（std/ohos/kit）只有 `.cjo`、无源码，无跳转目标。`~/.cjpm` 依赖在项目外，跳转后自动只读；项目内 path 依赖保持可编辑（与 Java 多模块一致）。
- OpenIDEA 插件 API 仍在演进，本插件声明 `engines.openidea = "^1.24"`。
