# Plugin_Web

The web (WebAssembly) as a build target: not buildable yet

`pulsar.platform_web`: a target platform plugin for the Pulsar engine. Pulsar-Native vendors this repository at `plugins/vendor/platform_web`; it builds only inside a Pulsar-Native checkout.

A web build needs, on this machine: the `wasm32-unknown-unknown` standard library, LLVM (`clang` that can target wasm32, and `llvm-ar`), and the `wasm-bindgen` command line at the version the project's `Cargo.lock` names. The build requirements report each one.
