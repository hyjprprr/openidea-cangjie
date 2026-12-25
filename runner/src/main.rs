//! Minimal launcher for `cjpm` in a specific module directory.
//!
//! OpenIDEA's `host::open_terminal` starts the approved program in the project
//! root and keeps its terminal tab open after the program exits. Passing the
//! module directory as argv[1] lets this executable switch cwd and run `cjpm`
//! with no lingering shell process.

use std::process::Command;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(dir) = args.next() else {
        eprintln!("cangjie-runner: missing module directory");
        std::process::exit(2);
    };
    if let Err(e) = std::env::set_current_dir(&dir) {
        eprintln!("cangjie-runner: cannot enter {}: {e}", dir.to_string_lossy());
        std::process::exit(1);
    }
    let status = Command::new("cjpm").args(args).status();
    match status {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("cangjie-runner: cannot start cjpm: {e}");
            std::process::exit(1);
        }
    }
}
