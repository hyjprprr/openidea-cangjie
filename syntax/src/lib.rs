//! Cangjie syntax decorations plus cjpm run configurations.
//!
//! The base Scala stream mode stops `number` tokens at digit separators
//! (`1_234_567i64` → `1` + `_234_567i64`). This provider extends those `number`
//! nodes over the contiguous `variableName` / `number` tail using the theme's
//! `--syn-number` colours, and exports cjpm run configurations for each
//! `cjpm.toml` found in the project (including subprojects).

mod folding;
mod installer;
mod updater;

use openidea_plugin::{
    Context, Debugger, Event, ExecutionConfigurations, LogLevel, OutputMode, PluginExecutionConfiguration,
    PluginLaunchConfiguration, PluginRunConfiguration, Project, register_plugin,
    language_features::{Document as FeatureDocument, FoldRange, LanguageFeatures},
    syntax_decorations::{SyntaxDecorationRequest, SyntaxDecorations, SyntaxMark, SyntaxNode},
    Error, FileKind, Invocation, Plugin, Range, host,
};
use std::collections::BTreeSet;

/// Dark / light theme values matching `--syn-number` in OpenIDEA's Islands schemes.
const NUMBER_DARK: &str = "#2aacb8";
const NUMBER_LIGHT: &str = "#1750eb";
const RUN_COMMAND: &str = "hyjprprr.cangjie.run";
const DEBUG_COMMAND: &str = "hyjprprr.cangjie.debug";
const MAX_MANIFESTS: usize = 32;

#[derive(Default)]
struct CangjieSyntax;

impl Plugin for CangjieSyntax {
    fn activate(&mut self, _: &Context) -> Result<(), Error> {
        installer::prompt_if_missing();
        updater::arm_timer();
        Ok(())
    }

    fn handle_events(&mut self, events: &[Event], _: &Invocation) {
        updater::handle_events(events);
    }

    fn run_command(&mut self, id: &str, inv: &Invocation, _: Option<&str>) -> Result<Option<String>, Error> {
        host::log(LogLevel::Debug, &format!("cangjie plugin command: {id}"));
        if installer::is_install_command(id) {
            return installer::run_install_command(id);
        }
        if updater::is_update_command(id) {
            return updater::run_update_command();
        }
        match id {
            RUN_COMMAND => start_run("cjpm-run", false, inv),
            DEBUG_COMMAND => start_run("cjpm-debug", true, inv),
            _ => Err(Error::NotFound(id.into())),
        }
    }
}

fn normalize_path(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_owned()
}

/// Relative prefix (case-insensitive on Windows) of `path` under `root`.
pub fn relative_dir(path: &str, root: &str) -> Option<String> {
    let path = normalize_path(path);
    let root = normalize_path(root);
    if path.eq_ignore_ascii_case(&root) {
        return Some(String::new());
    }
    let prefix = format!("{root}/");
    if path.len() > prefix.len() && path[..prefix.len()].eq_ignore_ascii_case(&prefix) {
        Some(path[prefix.len()..].to_owned())
    } else {
        None
    }
}

/// Relative directory (from `project.root()`) of the nearest `cjpm.toml` at or above `file`.
fn nearest_manifest_dir(file: &str, project: &Project) -> Option<String> {
    let root = project.root().ok()?;
    let rel = relative_dir(file, &root)?;
    let mut parts: Vec<&str> = rel.split('/').collect();
    parts.pop(); // file name
    loop {
        let dir = parts.join("/");
        let candidate = if dir.is_empty() { "cjpm.toml".to_owned() } else { format!("{dir}/cjpm.toml") };
        if matches!(project.exists(&candidate), Ok(true)) {
            return Some(dir);
        }
        if parts.is_empty() {
            return None;
        }
        parts.pop();
    }
}

/// Launches `cjpm` in a terminal tab rooted at the cjpm module owning the
/// focused file, or compiles and runs a single `.cj` file with `cjc` when no
/// `cjpm.toml` owns it.
fn start_run(_kind: &str, debug: bool, inv: &Invocation) -> Result<Option<String>, Error> {
    let mut file = inv.editor().map(|e| e.path()).unwrap_or_default();
    if file.is_empty() {
        // Command palette / keybinding: there may be no focused editor even when a .cj
        // tab is open. Menu invocations still carry the clicked file path here.
        file = inv
            .selected_paths()
            .into_iter()
            .find(|p| p.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("cj")))
            .unwrap_or_default();
    }
    let project = host::invoking_project().or_else(|| host::project_of(&file));
    let Some(project) = project else {
        return Err(Error::Failed("No open project for Cangjie: Run / Debug.".into()));
    };
    let root = project.root().unwrap_or_default();
    let os = host::fs::plugin_dir()
        .map(|dir| installer::host_os_from_path(&dir))
        .unwrap_or(installer::HostOs::Windows);

    if !file.is_empty() {
        if let Some(cwd) = nearest_manifest_dir(&file, &project) {
            return run_cjpm(&project, &root, &cwd, debug, os);
        }
        if !is_cangjie_file(&file) {
            return Err(Error::Failed(format!(
                "No cjpm.toml found above {file} and it is not a .cj file."
            )));
        }
        let cjc = find_cjc(os).unwrap_or_else(|| "cjc".to_owned());
        let plan = plan_single_file(&file, &root, os, &cjc)
            .ok_or_else(|| Error::Failed(format!("Cannot determine the directory of {file}.")))?;
        let (program, args) = if os == installer::HostOs::Windows {
            let script_path = write_windows_script("cangjie-single.ps1", WINDOWS_SINGLE_SCRIPT)?;
            let mut args = windows_powershell_args(script_path);
            args.extend(windows_single_args(&plan, debug));
            ("powershell.exe".to_owned(), args)
        } else {
            single_file_command(&plan, os, debug)
        };
        let title = format!("Cangjie {} ({})", if debug { "Debug" } else { "Run" }, plan.display_name);
        host::log(
            LogLevel::Info,
            &format!("cangjie single-file {}: {program} {args:?}", if debug { "debug" } else { "run" }),
        );
        host::open_terminal(&title, &program, &args)?;
        return Ok(None);
    }

    let mut dirs = discover_manifests(&root);
    let cwd = match dirs.len() {
        0 => {
            return Err(Error::Failed(
                "No cjpm.toml found in this project. Open or focus a .cj file to run it directly with cjc, or add cjpm.toml.".into(),
            ))
        }
        1 => dirs.pop().unwrap(),
        _ => {
            return Err(Error::Failed(format!(
                "Multiple cjpm.toml modules found ({}). Open a .cj file in the target module and retry.",
                dirs.join(", ")
            )))
        }
    };
    run_cjpm(&project, &root, &cwd, debug, os)
}

fn is_cangjie_file(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("cj"))
}

fn run_cjpm(
    project: &Project,
    root: &str,
    cwd: &str,
    debug: bool,
    os: installer::HostOs,
) -> Result<Option<String>, Error> {
    // Never launch cjpm from the workspace root: it exits immediately with
    // "the file '.\\cjpm.toml' does not exist" and the terminal flashes by.
    let manifest = if cwd.is_empty() { "cjpm.toml".to_owned() } else { format!("{cwd}/cjpm.toml") };
    if !matches!(project.exists(&manifest), Ok(true)) {
        return Err(Error::Failed(format!("{manifest} not found; cannot start cjpm in `{cwd}`.")));
    }
    let abs_dir =
        if cwd.is_empty() { root.to_owned() } else { format!("{}/{}", root.trim_end_matches(['/', '\\']), cwd) };
    let mut cjpm_args = vec!["run".to_owned()];
    if debug {
        cjpm_args.push("-g".to_owned());
    }
    // `host::open_terminal` starts the approved program in the project root and
    // keeps its terminal tab open after the program exits. A tiny launcher (or
    // `sh -c ... exec` on Unix) switches to the module directory and runs cjpm,
    // so the process exits cleanly when cjpm finishes with no lingering shell.
    let (program, args) = match os {
        installer::HostOs::Windows => {
            let script_path = write_windows_script("cangjie-cjpm.ps1", WINDOWS_CJPM_SCRIPT)?;
            let mut args = windows_powershell_args(script_path);
            args.extend(windows_cjpm_args(&abs_dir.replace('/', "\\"), debug));
            ("powershell.exe".to_owned(), args)
        }
        installer::HostOs::Mac | installer::HostOs::Linux => {
            let mut args = vec!["-c".to_owned(), "cd \"$1\" && shift && exec cjpm \"$@\"".to_owned(), "cjpm".to_owned(), abs_dir];
            args.extend(cjpm_args);
            ("sh".to_owned(), args)
        }
    };
    let title = if debug { "Cangjie Debug" } else { "Cangjie Run" };
    let title = if cwd.is_empty() { title.to_owned() } else { format!("{title} ({cwd})") };
    host::log(LogLevel::Info, &format!("cangjie run: {program} {args:?}"));
    host::open_terminal(&title, &program, &args)?;
    Ok(None)
}

/// Home directory derived from the plugin data directory (the wasm plugin has no env access).
fn plugin_home() -> Option<String> {
    let dir = host::fs::plugin_dir().ok()?;
    let norm = dir.replace('\\', "/");
    for marker in ["/AppData/Roaming/", "/Library/Application Support/", "/.local/share/"] {
        if let Some(i) = norm.find(marker) {
            return Some(norm[..i].to_owned());
        }
    }
    None
}

/// Locate `cjc` under `~/.cangjie-sdk`, falling back to the PATH name `cjc`.
fn find_cjc(os: installer::HostOs) -> Option<String> {
    let home = plugin_home()?;
    let exe = if os == installer::HostOs::Windows { "cjc.exe" } else { "cjc" };
    let mut versions: Vec<String> = host::fs::read_dir("~/.cangjie-sdk")
        .ok()?
        .into_iter()
        .filter(|e| e.kind == FileKind::Directory)
        .map(|e| e.name)
        .collect();
    versions.sort();
    versions.reverse();
    for version in versions {
        for rel in [
            format!("cangjie/build-tools/bin/{exe}"),
            format!("cangjie/build-tools/tools/bin/{exe}"),
            format!("cangjie/bin/{exe}"),
        ] {
            let tilde = format!("~/.cangjie-sdk/{version}/{rel}");
            if matches!(host::fs::stat(&tilde), Ok(s) if s.kind == FileKind::File) {
                let path = format!("{home}/.cangjie-sdk/{version}/{rel}");
                return Some(if os == installer::HostOs::Windows { path.replace('/', "\\") } else { path });
            }
        }
    }
    None
}

pub struct SingleFilePlan {
    pub source_file: String,
    pub source_dir: String,
    pub out_dir: String,
    pub out_name: String,
    pub display_name: String,
    pub cjc: String,
}

fn fnv1a(text: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Plan for compiling a single `.cj` file with `cjc` when no `cjpm.toml` owns it.
fn plan_single_file(file: &str, root: &str, os: installer::HostOs, cjc: &str) -> Option<SingleFilePlan> {
    let file_norm = normalize_path(file);
    let (dir, name) = file_norm.rsplit_once('/')?;
    let source_dir = if dir.is_empty() {
        "/".to_owned()
    } else if dir.len() == 2 && dir.ends_with(':') {
        format!("{dir}/")
    } else {
        dir.to_owned()
    };
    let stem = name.rfind('.').map(|i| &name[..i]).unwrap_or(name);
    let safe_stem: String =
        stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).take(32).collect();
    let safe_stem = if safe_stem.is_empty() { "main".to_owned() } else { safe_stem };
    let root_norm = normalize_path(root);
    let out_dir = format!("{}/.openidea/cangjie-run", root_norm.trim_end_matches('/'));
    let windows = os == installer::HostOs::Windows;
    let out_name =
        format!("{}-{:08x}{}", safe_stem, fnv1a(&file_norm), if windows { ".exe" } else { "" });
    let display_name = name.to_owned();
    Some(SingleFilePlan {
        source_file: if windows { file_norm.replace('/', "\\") } else { file_norm.clone() },
        source_dir: if windows { source_dir.replace('/', "\\") } else { source_dir },
        out_dir: if windows { out_dir.replace('/', "\\") } else { out_dir },
        out_name,
        display_name,
        cjc: if windows { cjc.replace('/', "\\") } else { cjc.to_owned() },
    })
}

/// Fixed PowerShell scripts. Project paths are never interpolated into the
/// script text; they are passed as separate process arguments instead. This
/// avoids PowerShell parsing path characters (such as smart quotes) as code.
const WINDOWS_CJPM_SCRIPT: &str = r#"param(
    [Parameter(Position = 0)][string]$Dir,
    [Parameter(Position = 1)][string]$Mode
)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $Dir
$cjpmArgs = @('run')
if ($Mode -eq 'debug') { $cjpmArgs += '-g' }
& cjpm @cjpmArgs
exit $LASTEXITCODE
"#;

const WINDOWS_SINGLE_SCRIPT: &str = r#"param(
    [Parameter(Position = 0)][string]$Dir,
    [Parameter(Position = 1)][string]$OutDir,
    [Parameter(Position = 2)][string]$OutName,
    [Parameter(Position = 3)][string]$Source,
    [Parameter(Position = 4)][string]$Cjc,
    [Parameter(Position = 5)][string]$Mode
)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $Dir
if (-not (Test-Path -LiteralPath $OutDir)) {
    [System.IO.Directory]::CreateDirectory($OutDir) | Out-Null
}
$cjcArgs = @('--static', '--output-dir', $OutDir, '-o', $OutName)
if ($Mode -eq 'debug') { $cjcArgs += '-g' }
$cjcArgs += $Source
& $Cjc @cjcArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& (Join-Path $OutDir $OutName)
exit $LASTEXITCODE
"#;

fn windows_powershell_args(script_path: String) -> Vec<String> {
    vec![
        "-NoProfile".to_owned(),
        "-NonInteractive".to_owned(),
        "-ExecutionPolicy".to_owned(),
        "Bypass".to_owned(),
        "-File".to_owned(),
        script_path,
    ]
}

fn windows_cjpm_args(dir: &str, debug: bool) -> Vec<String> {
    vec![dir.to_owned(), if debug { "debug".to_owned() } else { "run".to_owned() }]
}

fn windows_single_args(plan: &SingleFilePlan, debug: bool) -> Vec<String> {
    vec![
        plan.source_dir.clone(),
        plan.out_dir.clone(),
        plan.out_name.clone(),
        plan.source_file.clone(),
        plan.cjc.clone(),
        if debug { "debug".to_owned() } else { "run".to_owned() },
    ]
}

fn write_windows_script(name: &str, content: &str) -> Result<String, Error> {
    let dir = host::fs::plugin_dir().map_err(|e| Error::Failed(format!("plugin directory unavailable: {e}")))?;
    let dir = normalize_path(&dir);
    let path = format!("{dir}/{name}");
    let mut bytes = Vec::with_capacity(content.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(content.as_bytes());
    host::fs::write_bytes(&path, &bytes).map_err(|e| Error::Failed(format!("cannot write {path}: {e}")))?;
    Ok(path.replace('/', "\\"))
}
fn single_file_command(plan: &SingleFilePlan, os: installer::HostOs, debug: bool) -> (String, Vec<String>) {
    match os {
        installer::HostOs::Windows => (
            "cmd.exe".to_owned(),
            vec!["/D".to_owned(), "/C".to_owned(), format!("{}/{}", plan.out_dir, plan.out_name)],
        ),
        installer::HostOs::Mac | installer::HostOs::Linux => {
            let debug_flag = if debug { " -g" } else { "" };
            let script = format!(
                "cd \"$1\" && mkdir -p \"$2\" && CJC=$(command -v cjc 2>/dev/null); if [ -z \"$CJC\" ]; then for c in \"$HOME\"/.cangjie-sdk/*/cangjie/build-tools/bin/cjc \"$HOME\"/.cangjie-sdk/*/cangjie/build-tools/tools/bin/cjc \"$HOME\"/.cangjie-sdk/*/cangjie/bin/cjc; do if [ -x \"$c\" ]; then CJC=\"$c\"; fi; done; fi; if [ -z \"$CJC\" ]; then echo 'cangjie-runner: cannot find cjc (is the Cangjie SDK on PATH?)' >&2; exit 1; fi; \"$CJC\" --output-dir \"$2\" -o \"$3\"{debug_flag} \"$4\" && \"$2/$3\""
            );
            (
                "sh".to_owned(),
                vec![
                    "-c".to_owned(),
                    script,
                    "cangjie-single".to_owned(),
                    plan.source_dir.clone(),
                    plan.out_dir.clone(),
                    plan.out_name.clone(),
                    plan.source_file.clone(),
                ],
            )
        }
    }
}

fn config_id(kind: &str, rel: &str) -> String {
    if rel.is_empty() {
        return kind.to_owned();
    }
    let clean: String = rel
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '-' }
        })
        .collect();
    let mut id = format!("{kind}-{clean}");
    if clean != rel || id.len() > 64 {
        let suffix = format!("-{:08x}", fnv1a(rel));
        if id.len() + suffix.len() > 64 {
            id.truncate(64 - suffix.len());
        }
        id.push_str(&suffix);
    }
    id
}

fn config_label(kind: &str, rel: &str) -> String {
    let title = match kind {
        "cjpm-build" => "Cangjie: Build",
        "cjpm-run" => "Cangjie: Run",
        "cjpm-test" => "Cangjie: Test",
        _ => "Cangjie: Debug",
    };
    if rel.is_empty() { title.to_owned() } else { format!("{title} ({rel})") }
}

fn execution_config(kind: &str, rel: &str) -> PluginExecutionConfiguration {
    let (args, debugger, output_mode, test) = match kind {
        "cjpm-build" => (vec!["build".into()], None, OutputMode::Pipes, false),
        "cjpm-test" => (vec!["test".into()], None, OutputMode::Pipes, true),
        "cjpm-debug" => (
            vec!["run".into(), "-g".into()],
            Some(Debugger::Launch { language: "cangjie".into() }),
            OutputMode::Pipes,
            false,
        ),
        _ => (vec!["run".into()], None, OutputMode::Pty, false),
    };
    PluginExecutionConfiguration {
        launch: PluginLaunchConfiguration {
            config: PluginRunConfiguration {
                id: config_id(kind, rel),
                name: config_label(kind, rel),
                program: "cjpm".into(),
                args,
                cwd: if rel.is_empty() { None } else { Some(rel.into()) },
                test,
                ..Default::default()
            },
            env: Vec::new(),
            debugger,
        },
        output_mode,
    }
}

/// Relative directories (from `root`) containing a `cjpm.toml`, root first.
/// Uses `project.read` via `Project::find_files` / `exists` rather than `host::fs`,
/// which is restricted to explicitly granted `fs.read:<path>` roots.
pub fn discover_manifests(root: &str) -> Vec<String> {
    let Some(project) = host::projects().ok().and_then(|ps| {
        ps.into_iter()
            .find(|p| matches!(p.root(), Ok(r) if relative_dir(&r, root).as_deref() == Some("")))
    }) else {
        return Vec::new();
    };
    let mut dirs = BTreeSet::new();
    if matches!(project.exists("cjpm.toml"), Ok(true)) {
        dirs.insert(String::new());
    }
    if let Ok(files) = project.find_files("**/cjpm.toml", MAX_MANIFESTS as u32) {
        for file in files {
            if let Some(dir) = file.rsplit_once(['/', '\\']).map(|(d, _)| d) {
                if let Some(rel) = relative_dir(dir, root) {
                    dirs.insert(rel);
                }
            }
        }
    }
    dirs.into_iter().take(MAX_MANIFESTS).collect()
}

impl ExecutionConfigurations for CangjieSyntax {
    fn execution_configurations(&mut self, project_root: &str) -> Vec<PluginExecutionConfiguration> {
        discover_manifests(project_root)
            .into_iter()
            .flat_map(|rel| {
                ["cjpm-build", "cjpm-run", "cjpm-test", "cjpm-debug"]
                    .into_iter()
                    .map(move |kind| execution_config(kind, &rel))
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

/// Ranges where a `number` node is preceded by, or followed by, contiguous numeric
/// tail nodes (`_234_567`, `i64`, `u32`, `f64`, ...). Requires the flat, position-ordered
/// node snapshot the host provides.
pub fn extended_number_ranges(nodes: &[SyntaxNode]) -> Vec<Range> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        if nodes[i].name != "number" {
            i += 1;
            continue;
        }
        let start = nodes[i].range.start;
        let mut end = nodes[i].range.end;
        let mut j = i + 1;
        while j < nodes.len()
            && nodes[j].range.start.line == end.line
            && nodes[j].range.start.character == end.character
            && (nodes[j].name == "variableName" || nodes[j].name == "number")
        {
            end = nodes[j].range.end;
            j += 1;
        }
        if end != nodes[i].range.end {
            out.push(Range::new(start, end));
        }
        i = j.max(i + 1);
    }
    out
}

impl SyntaxDecorations for CangjieSyntax {
    fn syntax_decorations(&mut self, request: &SyntaxDecorationRequest) -> Vec<SyntaxMark> {
        if request.document.language != "cangjie" {
            return Vec::new();
        }
        extended_number_ranges(&request.nodes)
            .into_iter()
            .map(|range| SyntaxMark::colored(range, NUMBER_DARK, NUMBER_LIGHT))
            .collect()
    }
}

impl LanguageFeatures for CangjieSyntax {
    fn folding(&mut self, doc: &FeatureDocument) -> Vec<FoldRange> {
        if doc.language != "cangjie" {
            return Vec::new();
        }
        folding::compute(&doc.text)
    }
}

register_plugin!(CangjieSyntax, syntax_decorations, execution_configurations, language_features);

#[cfg(test)]
mod tests {
    use super::{
        config_id, execution_config, extended_number_ranges, is_cangjie_file, plan_single_file, relative_dir,
        single_file_command, windows_cjpm_args, windows_single_args, WINDOWS_CJPM_SCRIPT,
        WINDOWS_SINGLE_SCRIPT,
    };
    use crate::installer::HostOs;
    use openidea_plugin::{Debugger, OutputMode, syntax_decorations::SyntaxNode, Position, Range};

    fn node(name: &str, line: u32, from: u32, to: u32) -> SyntaxNode {
        SyntaxNode {
            name: name.into(),
            range: Range::new(Position::new(line, from), Position::new(line, to)),
            parent: None,
        }
    }

    #[test]
    fn extends_underscored_literals_and_suffixes() {
        // let dec = 1_234_567i64
        let nodes = vec![
            node("variableName", 1, 4, 7),
            node("number", 1, 12, 13),
            node("variableName", 1, 13, 23),
        ];
        assert_eq!(extended_number_ranges(&nodes), vec![Range::new(Position::new(1, 12), Position::new(1, 23))]);
    }

    #[test]
    fn leaves_plain_numbers_and_separated_identifiers_alone() {
        let nodes = vec![
            node("number", 1, 12, 15),
            node("operator", 1, 16, 17),
            node("variableName", 1, 18, 21),
        ];
        assert!(extended_number_ranges(&nodes).is_empty());
    }

    #[test]
    fn debug_configuration_uses_debug_build_and_cangjie_debugger() {
        let c = execution_config("cjpm-debug", "key-wave");
        assert_eq!(c.launch.config.id, config_id("cjpm-debug", "key-wave"));
        assert_eq!(c.launch.config.id, "cjpm-debug-key-wave");
        assert_eq!(c.launch.config.cwd.as_deref(), Some("key-wave"));
        assert_eq!(c.launch.config.program, "cjpm");
        assert_eq!(c.launch.config.args, ["run", "-g"]);
        assert_eq!(c.launch.debugger, Some(Debugger::Launch { language: "cangjie".into() }));
        assert_eq!(c.output_mode, OutputMode::Pipes);
    }

    #[test]
    fn config_ids_are_valid_for_nested_modules() {
        let id = config_id("cjpm-build", "vendor/cj-tauri");
        assert!(id.starts_with("cjpm-build-vendor-cj-tauri-"), "{id}");
        assert!(id.len() <= 64);
        assert!(id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_')));
        assert_ne!(id, config_id("cjpm-build", "vendor-cj-tauri"));
    }

    #[test]
    fn relative_dir_normalizes_separators_and_drive_case() {
        assert_eq!(
            relative_dir(r"D:\Workspace\cangjie\key-wave", "D:/workspace/cangjie"),
            Some("key-wave".into())
        );
        assert_eq!(relative_dir("D:/workspace/cangjie", "D:/workspace/cangjie"), Some(String::new()));
        assert_eq!(relative_dir("E:/other/key-wave", "D:/workspace/cangjie"), None);
    }

    #[test]
    fn plans_single_file_cjc_invocation() {
        assert!(is_cangjie_file("D:/Work/demo/hello.CJ"));
        assert!(!is_cangjie_file("D:/Work/demo/hello.txt"));

        let plan = plan_single_file(
            "D:/Work/demo/src/hello.cj",
            "D:/Work/demo",
            HostOs::Windows,
            "D:/sdk/cjc.exe",
        )
        .unwrap();
        assert_eq!(plan.source_dir, r"D:\Work\demo\src");
        assert_eq!(plan.out_dir, r"D:\Work\demo\.openidea\cangjie-run");
        assert!(plan.out_name.starts_with("hello-") && plan.out_name.ends_with(".exe"));
        assert_eq!(plan.display_name, "hello.cj");

        assert!(WINDOWS_SINGLE_SCRIPT.contains("Set-Location -LiteralPath $Dir"));
        assert!(WINDOWS_SINGLE_SCRIPT.contains(r#"& $Cjc @cjcArgs"#));
        assert!(!WINDOWS_SINGLE_SCRIPT.contains("D:\\"));
        let args = windows_single_args(&plan, true);
        assert_eq!(
            args,
            [
                r"D:\Work\demo\src",
                r"D:\Work\demo\.openidea\cangjie-run",
                plan.out_name.as_str(),
                r"D:\Work\demo\src\hello.cj",
                r"D:\sdk\cjc.exe",
                "debug",
            ]
        );
        assert!(WINDOWS_CJPM_SCRIPT.contains("Set-Location -LiteralPath $Dir"));
        assert!(WINDOWS_CJPM_SCRIPT.contains(r#"& cjpm @cjpmArgs"#));
        assert_eq!(windows_cjpm_args(r"D:\Work\demo", true), [r"D:\Work\demo", "debug"]);
        assert_eq!(windows_cjpm_args(r"D:\Work\demo", false), [r"D:\Work\demo", "run"]);

        // A directory with smart quotes must never be parsed as PowerShell code:
        // paths stay in separate arguments for the fixed script.
        let tricky = "D:/Work/Demo\u{2019}; \u{2019}Docs/hello.cj";
        let tricky_plan =
            plan_single_file(tricky, "D:/Work/Demo\u{2019}; \u{2019}Docs", HostOs::Windows, "D:/sdk/cjc.exe")
                .unwrap();
        let tricky_args = windows_single_args(&tricky_plan, false);
        assert_eq!(tricky_args[0], "D:\\Work\\Demo\u{2019}; \u{2019}Docs");
        assert_eq!(tricky_args[3], "D:\\Work\\Demo\u{2019}; \u{2019}Docs\\hello.cj");
        assert_eq!(tricky_plan.out_dir, "D:\\Work\\Demo\u{2019}; \u{2019}Docs\\.openidea\\cangjie-run");

        let (program, args) = single_file_command(&plan, HostOs::Mac, false);
        assert_eq!(program, "sh");
        assert_eq!(args[0], "-c");
        assert!(args[1].contains("\"$CJC\" --output-dir"));
        assert!(args[1].contains("&& \"$2/$3\""));

        let plan = plan_single_file("D:/Work/demo/root.cj", "D:/Work/demo", HostOs::Linux, "cjc").unwrap();
        assert_eq!(plan.source_dir, "D:/Work/demo");
    }
}
