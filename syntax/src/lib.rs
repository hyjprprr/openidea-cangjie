//! Cangjie syntax decorations plus cjpm run configurations.
//!
//! The base Scala stream mode stops `number` tokens at digit separators
//! (`1_234_567i64` → `1` + `_234_567i64`). This provider extends those `number`
//! nodes over the contiguous `variableName` / `number` tail using the theme's
//! `--syn-number` colours, and exports cjpm run configurations for each
//! `cjpm.toml` found in the project (including subprojects).

mod installer;
mod updater;

use openidea_plugin::{
    Context, Debugger, Event, ExecutionConfigurations, LogLevel, OutputMode, PluginExecutionConfiguration,
    PluginLaunchConfiguration, PluginRunConfiguration, Project, register_plugin,
    syntax_decorations::{SyntaxDecorationRequest, SyntaxDecorations, SyntaxMark, SyntaxNode},
    Error, Invocation, Plugin, Range, host,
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
/// focused file, keeping the tab open after the process exits via a small
/// cwd-switching launcher (no lingering shell process).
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
    let cwd = if file.is_empty() {
        // No file context at all: pick the sole cjpm module, or ask the user to
        // focus a .cj file when the workspace holds several modules.
        let root = project.root().unwrap_or_default();
        let mut dirs = discover_manifests(&root);
        match dirs.len() {
            0 => {
                return Err(Error::Failed(
                    "No cjpm.toml found in this project. Cangjie: Run / Debug only works in cjpm projects.".into(),
                ))
            }
            1 => dirs.pop().unwrap(),
            _ => {
                return Err(Error::Failed(format!(
                    "Multiple cjpm.toml modules found ({}). Open a .cj file in the target module and retry.",
                    dirs.join(", ")
                )))
            }
        }
    } else {
        nearest_manifest_dir(&file, &project).ok_or_else(|| {
            Error::Failed(format!(
                "No cjpm.toml found above {file}. Cangjie: Run / Debug only works in cjpm projects."
            ))
        })?
    };
    // Never launch cjpm from the workspace root: it exits immediately with
    // "the file '.\cjpm.toml' does not exist" and the terminal flashes by.
    let manifest = if cwd.is_empty() { "cjpm.toml".to_owned() } else { format!("{cwd}/cjpm.toml") };
    if !matches!(project.exists(&manifest), Ok(true)) {
        return Err(Error::Failed(format!("{manifest} not found; cannot start cjpm in `{cwd}`.")));
    }
    let root = project.root().unwrap_or_default();
    let abs_dir = if cwd.is_empty() { root } else { format!("{}/{}", root.trim_end_matches(['/', '\\']), cwd) };
    let mut cjpm_args = vec!["run".to_owned()];
    if debug {
        cjpm_args.push("-g".to_owned());
    }
    // `host::open_terminal` starts the approved program in the project root and
    // keeps its terminal tab open after the program exits. A tiny launcher (or
    // `sh -c ... exec` on Unix) switches to the module directory and runs cjpm,
    // so the process exits cleanly when cjpm finishes with no lingering shell.
    let os = host::fs::plugin_dir()
        .map(|dir| installer::host_os_from_path(&dir))
        .unwrap_or(installer::HostOs::Windows);
    let (program, args) = match os {
        installer::HostOs::Windows => {
            let mut args = vec![abs_dir.replace('/', "\\")];
            args.extend(cjpm_args);
            ("cangjie-runner.exe", args)
        }
        installer::HostOs::Mac | installer::HostOs::Linux => {
            let mut args = vec!["-c".to_owned(), "cd \"$1\" && shift && exec cjpm \"$@\"".to_owned(), "cjpm".to_owned(), abs_dir];
            args.extend(cjpm_args);
            ("sh", args)
        }
    };
    let title = if debug { "Cangjie Debug" } else { "Cangjie Run" };
    let title = if cwd.is_empty() { title.to_owned() } else { format!("{title} ({cwd})") };
    host::log(LogLevel::Info, &format!("cangjie run: {program} {args:?}"));
    host::open_terminal(&title, program, &args)?;
    Ok(None)
}

fn config_id(kind: &str, rel: &str) -> String {
    if rel.is_empty() { kind.to_owned() } else { format!("{kind}:{rel}") }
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

register_plugin!(CangjieSyntax, syntax_decorations, execution_configurations);

#[cfg(test)]
mod tests {
    use super::{config_id, execution_config, extended_number_ranges, relative_dir};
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
        assert_eq!(c.launch.config.id, "cjpm-debug:key-wave");
        assert_eq!(c.launch.config.cwd.as_deref(), Some("key-wave"));
        assert_eq!(c.launch.config.program, "cjpm");
        assert_eq!(c.launch.config.args, ["run", "-g"]);
        assert_eq!(c.launch.debugger, Some(Debugger::Launch { language: "cangjie".into() }));
        assert_eq!(c.output_mode, OutputMode::Pipes);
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
}
