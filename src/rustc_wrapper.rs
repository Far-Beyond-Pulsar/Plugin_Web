//! The program Cargo runs `rustc` through in a web build, and only there.
//!
//! The engine's shared libraries are `dylib` crates, which wasm32 has no such
//! thing as: Cargo refuses the build. This turns `--crate-type dylib` into
//! `rlib` for wasm32, and answers Cargo's question about that target's file
//! names as if a `dylib` were an `rlib`. No manifest changes, so nothing about
//! a build for another target does.
//!
//! `cdylib` is left alone. wasm32 has it, and Cargo decides from the manifest
//! whether a crate can be linked, so renaming it here would not make it so.
//!
//! The wrapper the machine already uses (a compile cache) still runs, named by
//! [`NEXT`]. `RUSTC_WORKSPACE_WRAPPER` is Cargo's own to chain: its program
//! arrives as part of the command and stays there.
//!
//! Compiled on its own with `rustc` before a web build (`lib.rs` embeds this
//! file): `std` only, which is why it reads argument files with `std::fs`. The
//! plugin compiles it as a module for its tests only.

#![cfg_attr(test, expect(clippy::disallowed_methods))]

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::Command;

/// The environment variable naming the wrapper to run `rustc` through next;
/// empty for none.
pub const NEXT: &str = "PULSAR_WEB_NEXT_RUSTC_WRAPPER";

pub fn main() {
    let mut command: Vec<OsString> = std::env::args_os().skip(1).collect();
    if command.is_empty() {
        eprintln!("this program is run by Cargo, as RUSTC_WRAPPER");
        std::process::exit(2);
    }
    let program = command.remove(0);
    let expanded = expand(&command);
    let code = if !for_wasm(&expanded) {
        run(&program, &command)
    } else if asks_file_names(&expanded) {
        probe(&program, &command)
    } else {
        compile(&program, command, expanded)
    };
    std::process::exit(code);
}

/// `arguments` with each `@file` replaced by the file's lines, which is how
/// Cargo passes a command too long for the system.
fn expand(arguments: &[OsString]) -> Vec<String> {
    let mut expanded = Vec::with_capacity(arguments.len());
    for argument in arguments {
        let text = argument.to_string_lossy();
        match text.strip_prefix('@').and_then(read) {
            Some(file) => expanded.extend(file.lines().map(str::to_owned)),
            None => expanded.push(text.into_owned()),
        }
    }
    expanded
}

fn read(path: &str) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut file, &mut text).ok()?;
    Some(text)
}

/// The values the option `name` is given, as `name value` or `name=value`.
fn values<'a>(arguments: &'a [String], name: &'a str) -> impl Iterator<Item = &'a str> {
    arguments
        .iter()
        .enumerate()
        .filter_map(move |(at, argument)| {
            if argument == name {
                arguments.get(at + 1).map(String::as_str)
            } else {
                argument.strip_prefix(name)?.strip_prefix('=')
            }
        })
}

fn for_wasm(arguments: &[String]) -> bool {
    values(arguments, "--target").any(|target| target.starts_with("wasm32"))
}

fn asks_file_names(arguments: &[String]) -> bool {
    values(arguments, "--print").any(|what| what == "file-names")
}

/// Each `--crate-type dylib` made `rlib`. Whether any was.
fn rewrite(arguments: &mut [String]) -> bool {
    let mut rewritten = false;
    for at in 0..arguments.len() {
        let separate = at > 0 && arguments[at - 1] == "--crate-type" && arguments[at] == "dylib";
        if separate {
            arguments[at] = "rlib".to_owned();
        } else if arguments[at] == "--crate-type=dylib" {
            arguments[at] = "--crate-type=rlib".to_owned();
        } else {
            continue;
        }
        rewritten = true;
    }
    rewritten
}

/// What Cargo is told the file names are. `rustc` prints one line per crate
/// type it supports, in the order asked, and warns about the others; Cargo
/// reads both. The line of a `dylib` is put back as the `rlib`'s, and its
/// warning taken out.
fn patch_probe(arguments: &[String], stdout: &str, stderr: &str) -> (String, String) {
    let asked: Vec<&str> = values(arguments, "--crate-type")
        .flat_map(|value| value.split(','))
        .collect();
    let dropped = |kind: &str| stderr.contains(&format!("crate type `{kind}`"));
    let supported: Vec<&str> = asked
        .iter()
        .copied()
        .filter(|kind| !dropped(kind))
        .collect();
    let rlib = supported.iter().position(|kind| *kind == "rlib");
    let mut lines: Vec<&str> = stdout.lines().collect();
    if let Some(rlib) =
        rlib.filter(|at| asked.contains(&"dylib") && dropped("dylib") && *at < lines.len())
    {
        // Where the `dylib` line belongs: after the lines of every supported
        // type asked before it.
        let at = asked
            .iter()
            .take_while(|kind| **kind != "dylib")
            .filter(|kind| !dropped(kind))
            .count();
        let line = lines[rlib];
        lines.insert(at.min(lines.len()), line);
    }
    let out = lines.iter().map(|line| format!("{line}\n")).collect();
    let err = stderr
        .lines()
        .filter(|line| !line.contains("crate type `dylib`"))
        .map(|line| format!("{line}\n"))
        .collect();
    (out, err)
}

/// The command to run: `program`, behind the next wrapper when there is one.
/// The next one is not told of [`NEXT`]: were it this program again, it would
/// run itself without end.
fn chained(program: &OsStr, next: Option<OsString>) -> Command {
    let mut command = match next.filter(|next| !next.is_empty()) {
        Some(next) => {
            let mut command = Command::new(next);
            command.arg(program);
            command
        }
        None => Command::new(program),
    };
    command.env_remove(NEXT);
    command
}

fn command(program: &OsStr) -> Command {
    chained(program, std::env::var_os(NEXT))
}

fn run(program: &OsStr, arguments: &[impl AsRef<OsStr>]) -> i32 {
    match command(program).args(arguments).status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            eprintln!("could not run {}: {error}", program.to_string_lossy());
            1
        }
    }
}

fn probe(program: &OsStr, arguments: &[OsString]) -> i32 {
    match command(program).args(arguments).output() {
        Ok(output) => {
            let (out, err) = patch_probe(
                &expand(arguments),
                &String::from_utf8_lossy(&output.stdout),
                &String::from_utf8_lossy(&output.stderr),
            );
            print!("{out}");
            eprint!("{err}");
            output.status.code().unwrap_or(1)
        }
        Err(error) => {
            eprintln!("could not run {}: {error}", program.to_string_lossy());
            1
        }
    }
}

fn compile(program: &OsStr, command: Vec<OsString>, mut expanded: Vec<String>) -> i32 {
    if !rewrite(&mut expanded) {
        return run(program, &command);
    }
    // A command that came in a file has to leave in one: it is too long.
    let from_file = command
        .iter()
        .find_map(|argument| argument.to_str()?.strip_prefix('@').map(PathBuf::from));
    let Some(file) = from_file else {
        return run(program, &expanded);
    };
    let rewritten = file.with_extension("web-args");
    let written = std::fs::File::create(&rewritten)
        .and_then(|mut file| std::io::Write::write_all(&mut file, expanded.join("\n").as_bytes()));
    if let Err(error) = written {
        eprintln!("could not write {}: {error}", rewritten.display());
        return 1;
    }
    let mut argument = OsString::from("@");
    argument.push(&rewritten);
    let code = run(program, &[argument]);
    let _ = std::fs::remove_file(&rewritten);
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(arguments: &[&str]) -> Vec<String> {
        arguments.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn only_a_dylib_for_wasm_becomes_an_rlib() {
        let mut arguments = strings(&[
            "--crate-type",
            "dylib",
            "--crate-type",
            "cdylib",
            "--crate-type=dylib",
            "--target",
            "wasm32-unknown-unknown",
        ]);
        assert!(for_wasm(&arguments));
        assert!(rewrite(&mut arguments));
        assert_eq!(arguments[1], "rlib");
        assert_eq!(arguments[3], "cdylib");
        assert_eq!(arguments[4], "--crate-type=rlib");
        assert!(!rewrite(&mut arguments));
        assert!(!for_wasm(&strings(&["--target", "x86_64-pc-windows-msvc"])));
        assert!(!for_wasm(&strings(&["--crate-type", "dylib"])));
    }

    #[test]
    fn the_probe_answers_for_a_dylib_with_the_rlibs_name() {
        let arguments = strings(&[
            "--print=file-names",
            "--crate-type",
            "bin",
            "--crate-type",
            "rlib",
            "--crate-type",
            "dylib",
            "--crate-type",
            "cdylib",
            "--crate-type",
            "staticlib",
            "--crate-type",
            "proc-macro",
        ]);
        let stderr = "warning: dropping unsupported crate type `dylib` for target `w`\n\
                      warning: dropping unsupported crate type `proc-macro` for target `w`\n";
        let (out, err) = patch_probe(
            &arguments,
            "a.wasm\nliba.rlib\na.wasm\nliba.a\n/sysroot\n",
            stderr,
        );
        assert_eq!(
            out,
            "a.wasm\nliba.rlib\nliba.rlib\na.wasm\nliba.a\n/sysroot\n"
        );
        assert!(!err.contains("`dylib`"));
        assert!(err.contains("`proc-macro`"));
    }

    #[test]
    fn the_wrapper_already_in_use_runs_next() {
        let direct = chained(OsStr::new("rustc"), Some(OsString::new()));
        assert_eq!(direct.get_program(), "rustc");
        let through = chained(OsStr::new("rustc"), Some("sccache".into()));
        assert_eq!(through.get_program(), "sccache");
        assert_eq!(through.get_args().collect::<Vec<_>>(), ["rustc"]);
        assert!(
            through
                .get_envs()
                .any(|(name, value)| name == NEXT && value.is_none())
        );
    }
}
