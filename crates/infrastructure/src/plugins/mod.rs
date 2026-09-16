pub mod external;
pub mod installer;

pub use external::{discover_external_plugins, ExternalPreprocessorPlugin, PluginManifest};
pub use installer::FsPluginInstaller;
