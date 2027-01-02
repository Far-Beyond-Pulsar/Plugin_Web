//! Cargo accepts the wrapper: a small workspace with a `dylib`, the kind wasm32
//! has none of, builds for it through the real program, and a second build does
//! nothing. Skipped, saying so, without the wasm32 standard library.

#![expect(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::process::Command;

const TARGET: &str = "wasm32-unknown-unknown";

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn manifest(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{rest}")
}

fn installed() -> bool {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let Ok(said) = Command::new(rustc)
        .args(["--print", "target-libdir", "--target", TARGET])
        .output()
    else {
        return false;
    };
    said.status.success() && Path::new(String::from_utf8_lossy(&said.stdout).trim()).is_dir()
}

#[test]
fn a_dylib_builds_for_wasm_through_the_wrapper() {
    if !installed() {
        eprintln!("skipped: the {TARGET} standard library is not installed");
        return;
    }
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("web-wrapper");
    let wrapper = root.join(format!("wrapper{}", std::env::consts::EXE_SUFFIX));
    std::fs::create_dir_all(&root).unwrap();
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let compiled = Command::new(rustc)
        .args(["--edition=2021", "--crate-name", "wrapper", "-o"])
        .arg(&wrapper)
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/src/rustc_wrapper.rs"))
        .status()
        .unwrap();
    assert!(compiled.success());

    let work = root.join("work");
    write(
        &work,
        "Cargo.toml",
        "[workspace]\nmembers = [\"shared\", \"game\"]\nresolver = \"2\"\n",
    );
    write(
        &work,
        "shared/Cargo.toml",
        &manifest("shared", "[lib]\ncrate-type = [\"dylib\"]\n"),
    );
    write(
        &work,
        "shared/src/lib.rs",
        "pub fn answer() -> u32 { 42 }\n",
    );
    write(
        &work,
        "game/Cargo.toml",
        &manifest(
            "game",
            "[dependencies]\nshared = { path = \"../shared\" }\n",
        ),
    );
    write(
        &work,
        "game/src/main.rs",
        "fn main() { assert_eq!(shared::answer(), 42); }\n",
    );

    let build = || {
        let output = Command::new(env!("CARGO"))
            .current_dir(&work)
            .args(["build", "--offline", "--jobs", "2", "--target", TARGET])
            .env("CARGO_TARGET_DIR", root.join("target"))
            .env("RUSTC_WRAPPER", &wrapper)
            .env_remove("PULSAR_WEB_NEXT_RUSTC_WRAPPER")
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{said}");
        said
    };
    build();
    let again = build();
    assert!(!again.contains("Compiling"), "{again}");
}
