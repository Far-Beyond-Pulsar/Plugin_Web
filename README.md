# Plugin_Web

The web (WebAssembly) as a build target: not buildable yet

`pulsar.platform_web`: a target platform plugin for the Pulsar engine. Pulsar-Native vendors this repository at `plugins/vendor/platform_web`; it builds only inside a Pulsar-Native checkout.

A web build needs, on this machine: the `wasm32-unknown-unknown` standard library, LLVM (a `clang` that can target wasm32, and `llvm-ar`; on `PATH`, in LLVM's install folder, or named by `CC_wasm32_unknown_unknown` and `AR_wasm32_unknown_unknown`), and the `wasm-bindgen` command line at the version the project's `Cargo.lock` names. The build requirements report each one.

A web build runs `rustc` through `src/rustc_wrapper.rs`, which builds the engine's `dylib` crates as `rlib` for wasm32 only. The wrapper the machine already uses still runs behind it. A `cargo check` for wasm32 needs it too; after one run without it, delete the target directory's `wasm32-unknown-unknown` folder, and only that folder (not `cargo clean`).

The game links SceneDB's and the profiler's implementations in (a browser loads no libraries); the profiler's comes from Pulsar-Profiling's `profiling_impl_web`.
