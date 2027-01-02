//! The `pulsar.platform_web` plugin: the web (WebAssembly) as a build target.
//!
//! Web games cannot be built yet: the engine's runtime links shared libraries,
//! reads files from disk and runs threads of its own, none of which a browser
//! gives a WebAssembly module. The requirements say so, so that a build stops
//! before Cargo, and name the tools of this machine a web build needs. There is
//! no packaging and nothing serves or opens a page.
//!
//! What a web build does differently from the others is here and in
//! `rustc_wrapper.rs`: Cargo runs `rustc` through that program, which builds
//! the engine's `dylib` crates as `rlib`, and the entry point links SceneDB's
//! implementation in. Nothing a build for another target reads changes.

use std::path::Path;

use pulsar_platforms::tool::{ToolError, ToolOutput};
use pulsar_platforms::{
    BuildSettings, PlatformFamily, PlatformSupport, Requirement, TargetContext, TargetPlatform,
};

pulsar_plugins::installed!("pulsar-plugin.toml", build);

#[cfg(test)]
#[expect(dead_code)]
mod rustc_wrapper;

/// The source of the program a web build runs `rustc` through.
const WRAPPER_SOURCE: &str = include_str!("rustc_wrapper.rs");
const WRAPPER_NAME: &str = "pulsar-web-rustc";
/// The wrapper's variable for the one the machine already uses.
const NEXT_WRAPPER: &str = "PULSAR_WEB_NEXT_RUSTC_WRAPPER";
const CC: &str = "CC_wasm32_unknown_unknown";
const AR: &str = "AR_wasm32_unknown_unknown";

/// A game here is a program of its own.
const ENTRY: pulsar_platforms::entry::Entry = pulsar_platforms::entry::Entry {
    platform: "web",
    kind: pulsar_platforms::entry::EntryKind::Program,
    attributes: "",
    main: web_main,
};

/// What the game's `main` does first in a browser. `inventory`'s registrations
/// are constructors, which a wasm32 module runs when it calls them. A browser
/// loads no libraries, so the profiler's and SceneDB's implementations are
/// linked in and installed before anything uses them, the profiler first:
/// SceneDB profiles.
const BEFORE_THE_GAME: &str = "    unsafe extern \"C\" {
        fn __wasm_call_ctors();
    }
    // SAFETY: the linker's own function, called once, before anything reads a
    // registration.
    unsafe { __wasm_call_ctors() };
    profiling_impl::install_static();
    scenedb_impl::install_static();
";

fn web_main(key: &str) -> String {
    pulsar_platforms::entry::standalone_main_after(key, BEFORE_THE_GAME)
}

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
        build_settings,
        devices: None,
        prepare: Some(|context| pulsar_platforms::entry::prepare(context, &ENTRY)),
        package: None,
        ship: None,
    });
}

fn handles(platform: TargetPlatform) -> bool {
    platform.family() == PlatformFamily::Web
}

fn build_settings(context: &TargetContext<'_>) -> Result<BuildSettings, String> {
    let root = context.project_root;
    let wrapper = pulsar_platforms::host_program(root, WRAPPER_NAME, WRAPPER_SOURCE)?;
    let next = pulsar_platforms::configured_rustc_wrapper(root);
    Ok(settings(
        &wrapper,
        next,
        c_compiler(find_llvm(
            root,
            CC,
            "clang",
            "--print-targets",
            targets_wasm,
        )),
        c_archiver(find_llvm(root, AR, "llvm-ar", "--version", |_| true)),
    ))
}

/// The environment of a web build's Cargo commands: the wrapper, what it runs
/// next, and the C tools where they were found (they need not be on `PATH`).
fn settings(
    wrapper: &Path,
    next: Option<String>,
    compiler: (Requirement, Option<String>),
    archiver: (Requirement, Option<String>),
) -> BuildSettings {
    let wrapper = wrapper.to_string_lossy().into_owned();
    // Never itself, and empty rather than unset: the editor's own environment
    // may hold a value.
    let next = next.filter(|next| *next != wrapper).unwrap_or_default();
    let mut env = vec![
        ("RUSTC_WRAPPER".to_owned(), wrapper),
        (NEXT_WRAPPER.to_owned(), next),
    ];
    for (variable, found) in [(CC, compiler.1), (AR, archiver.1)] {
        env.extend(found.map(|program| (variable.to_owned(), program)));
    }
    BuildSettings { env }
}

fn requirements(context: &TargetContext<'_>) -> Vec<Requirement> {
    let root = context.project_root;
    let bindgen = pulsar_platforms::ask(root, "wasm-bindgen", &["--version"]);
    vec![
        pulsar_platforms::std_target(context.platform, root),
        c_compiler(find_llvm(
            root,
            CC,
            "clang",
            "--print-targets",
            targets_wasm,
        ))
        .0,
        c_archiver(find_llvm(root, AR, "llvm-ar", "--version", |_| true)).0,
        bindings(bindgen, locked(root)),
        runtime(),
    ]
}

/// What looking for one of LLVM's programs found.
enum Llvm {
    /// The program to use.
    Found(String),
    /// There is one, which cannot do the job.
    Unusable,
    Absent,
    Unknown(String),
}

/// The places `program` of LLVM may be: only the one `variable` names when it
/// is set; else the `PATH`, then where LLVM's own installers put it.
fn llvm_candidates(
    variable: Option<String>,
    program: &str,
    program_files: Option<String>,
) -> Vec<String> {
    if let Some(named) = variable.filter(|value| !value.trim().is_empty()) {
        return vec![named];
    }
    let mut found = vec![program.to_owned()];
    if let Some(files) = program_files {
        let installed = Path::new(&files).join("LLVM").join("bin");
        found.push(
            installed
                .join(format!("{program}.exe"))
                .to_string_lossy()
                .into_owned(),
        );
    }
    if cfg!(target_os = "macos") {
        for prefix in ["/opt/homebrew", "/usr/local"] {
            found.push(format!("{prefix}/opt/llvm/bin/{program}"));
        }
    }
    found
}

/// The first of `candidates` that runs and is good enough.
fn search(
    candidates: Vec<String>,
    run: impl Fn(&str) -> Result<ToolOutput, ToolError>,
    good: fn(&ToolOutput) -> bool,
) -> Llvm {
    let mut found = Llvm::Absent;
    for candidate in candidates {
        match run(&candidate) {
            Ok(output) if output.success && good(&output) => return Llvm::Found(candidate),
            Ok(output) if output.success => found = Llvm::Unusable,
            Ok(output) => found = Llvm::Unknown(output.stderr.trim().to_owned()),
            Err(ToolError::Missing) => {}
            Err(ToolError::Failed(why)) => found = Llvm::Unknown(why),
        }
    }
    found
}

fn find_llvm(
    root: &Path,
    variable: &str,
    program: &str,
    argument: &str,
    good: fn(&ToolOutput) -> bool,
) -> Llvm {
    let candidates = llvm_candidates(
        std::env::var(variable).ok(),
        program,
        std::env::var("ProgramFiles").ok(),
    );
    search(
        candidates,
        |candidate| pulsar_platforms::ask(root, candidate, &[argument]),
        good,
    )
}

/// Not every `clang` can target WebAssembly (Apple's cannot).
fn targets_wasm(output: &ToolOutput) -> bool {
    output.stdout.contains("wasm32")
}

const LLVM: &str = "Install LLVM (https://llvm.org)";

/// The C compiler for WebAssembly, and where it is: the compression and
/// cryptography libraries a game links are C.
fn c_compiler(found: Llvm) -> (Requirement, Option<String>) {
    const NAME: &str = "Clang for WebAssembly";
    let remedy = format!("{LLVM}, or set {CC} to a clang that has wasm32");
    let requirement = match found {
        Llvm::Found(program) => {
            return (Requirement::met(NAME, program.clone()), Some(program));
        }
        Llvm::Unusable => Requirement::missing(NAME, "this clang cannot build for wasm32", remedy),
        Llvm::Absent => Requirement::missing(NAME, "clang is not installed", remedy),
        Llvm::Unknown(why) => Requirement::unknown(NAME, why),
    };
    (requirement, None)
}

/// The archiver for the compiled C.
fn c_archiver(found: Llvm) -> (Requirement, Option<String>) {
    const NAME: &str = "LLVM archiver (llvm-ar)";
    let requirement = match found {
        Llvm::Found(program) => {
            return (Requirement::met(NAME, program.clone()), Some(program));
        }
        Llvm::Unusable | Llvm::Absent => Requirement::missing(
            NAME,
            "llvm-ar is not installed",
            format!("{LLVM}, or set {AR}"),
        ),
        Llvm::Unknown(why) => Requirement::unknown(NAME, why),
    };
    (requirement, None)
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
    fn llvm_is_found_off_the_path_and_a_clang_without_webassembly_is_passed_over() {
        let candidates = llvm_candidates(None, "clang", Some("files".into()));
        assert_eq!(candidates[0], "clang");
        assert!(candidates[1].contains("LLVM"));
        assert_eq!(
            llvm_candidates(Some("mine".into()), "clang", Some("files".into())),
            ["mine"]
        );
        let run = |candidate: &str| match candidate {
            "apple" => printed("  aarch64 - AArch64"),
            "llvm" => printed("  wasm32 - WebAssembly 32-bit"),
            _ => Err(ToolError::Missing),
        };
        let look = |candidates: &[&str]| {
            let candidates = candidates.iter().map(|c| (*c).to_owned()).collect();
            c_compiler(search(candidates, run, targets_wasm))
        };
        assert_eq!(look(&["apple", "llvm"]).1.as_deref(), Some("llvm"));
        assert!(look(&["apple"]).0.is_missing());
        assert!(look(&["gone"]).0.is_missing());
        assert!(c_archiver(Llvm::Absent).0.is_missing());
    }

    #[test]
    fn a_web_build_goes_through_the_wrapper_and_keeps_the_machines_own() {
        let found = || c_compiler(Llvm::Found("c:/llvm/clang".into()));
        let get = |settings: &BuildSettings, name: &str| {
            settings
                .env
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, value)| value.clone())
        };
        let made = settings(
            Path::new("tools/w"),
            Some("sccache".into()),
            found(),
            c_archiver(Llvm::Absent),
        );
        assert_eq!(get(&made, "RUSTC_WRAPPER").as_deref(), Some("tools/w"));
        assert_eq!(get(&made, NEXT_WRAPPER).as_deref(), Some("sccache"));
        assert_eq!(get(&made, CC).as_deref(), Some("c:/llvm/clang"));
        assert_eq!(get(&made, AR), None);
        let again = settings(
            Path::new("tools/w"),
            Some("tools/w".into()),
            found(),
            found(),
        );
        assert_eq!(get(&again, NEXT_WRAPPER).as_deref(), Some(""));
    }

    #[test]
    fn the_web_entry_installs_the_implementations_before_the_game() {
        let main = web_main("0");
        let registrations = main.find("unsafe { __wasm_call_ctors() }").unwrap();
        let profiler = main.find("profiling_impl::install_static()").unwrap();
        let scenedb = main.find("scenedb_impl::install_static()").unwrap();
        assert!(registrations < profiler);
        assert!(profiler < scenedb);
        assert!(scenedb < main.find("pulsar_game::").unwrap());
    }

    #[test]
    fn the_wrappers_variable_is_the_one_it_reads() {
        assert_eq!(rustc_wrapper::NEXT, NEXT_WRAPPER);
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
