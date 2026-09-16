pub mod dedrm;
pub mod external;
pub mod installer;

pub use dedrm::DeDrmPlugin;
pub use external::{discover_external_plugins, ExternalPreprocessorPlugin, PluginManifest};
pub use installer::FsPluginInstaller;
