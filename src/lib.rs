//! The `pulsar.platform_web` plugin: the web (WebAssembly) as a build target.
//!
//! Web games cannot be built yet: the engine's runtime loads shared libraries,
//! reads files from disk and runs threads of its own, none of which a browser
//! gives a WebAssembly module. The requirements say so, so that a build stops
//! before Cargo. There is no packaging and nothing serves or opens a page.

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
    vec![
        pulsar_platforms::rust_target(context.platform, context.project_root),
        runtime(),
    ]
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

    #[test]
    fn it_handles_the_web_and_nothing_else() {
        assert!(handles(TargetPlatform::WebWasm32));
        assert!(!handles(TargetPlatform::LinuxX86_64Gnu));
    }
}

#[cfg(feature = "dll")]
plugin_editor_api::export_library_plugin!();
