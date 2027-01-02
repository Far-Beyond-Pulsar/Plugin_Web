# Web

**Web games cannot be built yet.** This plugin is the start of the web (WebAssembly) build target: it lists the tools a web build needs and stops the build before it compiles. It does not package, serve or open a page.

## Getting started

There is nothing to set up for a game yet. To publish a game, choose another platform.

## What you need

- [Pulsar-Native](https://github.com/Far-Beyond-Pulsar/Pulsar-Native). The plugin comes with its source (`plugins/vendor/platform_web`), so there is nothing else to download. It is on by default. To turn it off for a project, add `"pulsar.platform_web" = false` under `[plugins]` in the project's `Pulsar.toml`.
- A web build needs, on this machine: the `wasm32-unknown-unknown` standard library, LLVM (a `clang` that can target wasm32, and `llvm-ar`; on `PATH`, in LLVM's install folder, or named by `CC_wasm32_unknown_unknown` and `AR_wasm32_unknown_unknown`), and the `wasm-bindgen` command line at the version the project's `Cargo.lock` names. The build requirements report each one.

## For developers

`pulsar.platform_web` is a target platform plugin. Pulsar-Native vendors this repository as a git submodule at `plugins/vendor/platform_web`. It builds only inside a Pulsar-Native checkout.

A web build runs `rustc` through `src/rustc_wrapper.rs`, which builds the engine's `dylib` crates as `rlib` for wasm32 only. The wrapper the machine already uses still runs behind it. A `cargo check` for wasm32 needs it too; after one run without it, delete the target directory's `wasm32-unknown-unknown` folder, and only that folder (not `cargo clean`).

The game links SceneDB's and the profiler's implementations in (a browser loads no libraries); the profiler's comes from Pulsar-Profiling's `profiling_impl_web`.
