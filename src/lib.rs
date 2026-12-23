//! The `pulsar.platform_web` plugin: the web (WebAssembly) as a build target.
//!
//! Web games cannot be built yet: the engine's runtime links shared libraries,
//! reads files from disk and runs threads of its own, none of which a browser
//! gives a WebAssembly module. The requirements say so, so that a build stops
//! before Cargo, and name the tools of this machine a web build needs. There is
//! no packaging and nothing serves or opens a page.

use std::path::Path;

use pulsar_platforms::tool::{ToolError, ToolOutput};
use pulsar_platforms::{
    BuildSettings, PlatformFamily, PlatformSupport, Requirement, TargetContext, TargetPlatform,
};

pulsar_plugins::installed!("pulsar-plugin.toml", build);

/// A game here is a program of its own.
const ENTRY: pulsar_platforms::entry::Entry = pulsar_platforms::entry::Entry {
    platform: "web",
    kind: pulsar_platforms::entry::EntryKind::Program,
    attributes: "",
    main: pulsar_platforms::entry::standalone_main,
};

pub fn build(p: &mut pulsar_plugins::PluginBuilder) {
    p.add(pulsar_plugins::PluginIcon {
        origin: p.origin(),
        format: pulsar_plugins::IconFormat::Svg,
        bytes: include_bytes!("../icon.svg"),
    });
    p.add(PlatformSupport {
        origin: p.origin(),
        id: "web",
        label: "Web",
        handles,
        requirements,
        build_settings: |_| Ok(BuildSettings::default()),
        devices: None,
        prepare: Some(|context| pulsar_platforms::entry::prepare(context, &ENTRY)),
        package: None,
        ship: None,
    });
}

fn handles(platform: TargetPlatform) -> bool {
    platform.family() == PlatformFamily::Web
}

fn requirements(context: &TargetContext<'_>) -> Vec<Requirement> {
    let root = context.project_root;
    let clang = configured("CC_wasm32_unknown_unknown", "clang");
    let archiver = configured("AR_wasm32_unknown_unknown", "llvm-ar");
    let bindgen = pulsar_platforms::ask(root, "wasm-bindgen", &["--version"]);
    vec![
        pulsar_platforms::std_target(context.platform, root),
        c_compiler(pulsar_platforms::ask(root, &clang, &["--print-targets"])),
        c_archiver(pulsar_platforms::ask(root, &archiver, &["--version"])),
        bindings(bindgen, locked(root)),
        runtime(),
    ]
}

/// The program the build scripts of C dependencies use: the one `variable`
/// names, else `otherwise` from the `PATH`.
fn configured(variable: &str, otherwise: &str) -> String {
    std::env::var(variable)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| otherwise.to_owned())
}

const LLVM: &str = "Install LLVM (https://llvm.org) and put its `bin` folder on PATH";

/// The C compiler for WebAssembly: the compression and cryptography libraries
/// a game links are C. Not every `clang` can target it (Apple's cannot).
fn c_compiler(targets: Result<ToolOutput, ToolError>) -> Requirement {
    const NAME: &str = "Clang for WebAssembly";
    let remedy = format!("{LLVM}, or set CC_wasm32_unknown_unknown to a clang that has wasm32");
    match targets {
        Ok(output) if output.success && output.stdout.contains("wasm32") => {
            Requirement::met(NAME, "installed")
        }
        Ok(output) if output.success => {
            Requirement::missing(NAME, "this clang cannot build for wasm32", remedy)
        }
        Ok(output) => Requirement::unknown(NAME, output.stderr.trim()),
        Err(ToolError::Missing) => Requirement::missing(NAME, "clang is not installed", remedy),
        Err(ToolError::Failed(why)) => Requirement::unknown(NAME, why),
    }
}

/// The archiver for the compiled C.
fn c_archiver(version: Result<ToolOutput, ToolError>) -> Requirement {
    const NAME: &str = "LLVM archiver (llvm-ar)";
    match version {
        Ok(output) if output.success => Requirement::met(NAME, "installed"),
        Ok(output) => Requirement::unknown(NAME, output.stderr.trim()),
        Err(ToolError::Missing) => Requirement::missing(
            NAME,
            "llvm-ar is not installed",
            format!("{LLVM}, or set AR_wasm32_unknown_unknown"),
        ),
        Err(ToolError::Failed(why)) => Requirement::unknown(NAME, why),
    }
}

/// The `wasm-bindgen` version the project builds with.
fn locked(root: &Path) -> Option<String> {
    pulsar_platforms::locked_version(root, "wasm-bindgen")
}

/// The program that makes the page's JavaScript from the built module. It has
/// to be the version of the library the game links, exactly.
fn bindings(version: Result<ToolOutput, ToolError>, locked: Option<String>) -> Requirement {
    const NAME: &str = "wasm-bindgen command line";
    let install = |version: Option<&str>| {
        let version = version.map_or_else(String::new, |v| format!(" --version {v}"));
        format!("cargo install wasm-bindgen-cli{version} --locked")
    };
    match version {
        Ok(output) if output.success => {
            // `wasm-bindgen 0.2.100`
            let found = output.stdout.split_whitespace().nth(1).unwrap_or_default();
            match locked.as_deref() {
                Some(wanted) if wanted != found => Requirement::missing(
                    NAME,
                    format!("version {found}, the project builds with {wanted}"),
                    install(Some(wanted)),
                ),
                _ => Requirement::met(NAME, format!("version {found}")),
            }
        }
        Ok(output) => Requirement::unknown(NAME, output.stderr.trim()),
        Err(ToolError::Missing) => {
            Requirement::missing(NAME, "not installed", install(locked.as_deref()))
        }
        Err(ToolError::Failed(why)) => Requirement::unknown(NAME, why),
    }
}

/// What no machine has yet: an engine runtime that works in a browser.
fn runtime() -> Requirement {
    Requirement::missing(
        "Web runtime",
        "the engine's runtime does not run in a browser yet",
        "Build for another platform: installing nothing makes this one work",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_build_is_refused_before_cargo() {
        assert!(runtime().is_missing());
    }

    fn printed(stdout: &str) -> Result<ToolOutput, ToolError> {
        Ok(ToolOutput {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        })
    }

    #[test]
    fn a_clang_without_webassembly_is_not_enough() {
        assert!(!c_compiler(printed("  wasm32 - WebAssembly 32-bit")).is_missing());
        assert!(c_compiler(printed("  aarch64 - AArch64")).is_missing());
        assert!(c_compiler(Err(ToolError::Missing)).is_missing());
        assert!(c_archiver(Err(ToolError::Missing)).is_missing());
    }

    #[test]
    fn the_bindings_program_matches_the_locked_library() {
        let check = |locked: Option<&str>| {
            bindings(printed("wasm-bindgen 0.2.1\n"), locked.map(str::to_owned))
        };
        assert!(!check(Some("0.2.1")).is_missing());
        assert!(!check(None).is_missing());
        assert!(check(Some("0.2.2")).is_missing());
        assert!(bindings(Err(ToolError::Missing), None).is_missing());
    }

    #[test]
    fn it_handles_the_web_and_nothing_else() {
        assert!(handles(TargetPlatform::WebWasm32));
        assert!(!handles(TargetPlatform::LinuxX86_64Gnu));
    }
}

#[cfg(feature = "dll")]
plugin_editor_api::export_library_plugin!();
