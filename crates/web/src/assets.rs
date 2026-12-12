use sha2::{Digest, Sha256};
use std::sync::LazyLock;

pub const APP_CSS: &str = include_str!("assets/app.css");
pub const THEME_INIT_JS: &str = include_str!("assets/theme-init.js");
pub const FAVICON_SVG: &str = include_str!("assets/favicon.svg");
pub const INTERFACE_FONT_WOFF2: &[u8] = include_bytes!("assets/fonts/epilogue-latin.woff2");
pub const INTERFACE_FONT_PATH: &str = "/assets/epilogue-latin.woff2";
pub const APP_CSS_PATH: &str = "/assets/app.css";
pub const THEME_INIT_PATH: &str = "/assets/theme-init.js";
pub const FAVICON_ICO: &[u8] = include_bytes!("assets/favicon.ico");
pub const APPLE_TOUCH_ICON_PNG: &[u8] = include_bytes!("assets/apple-touch-icon.png");
pub const FAVICON_PATH: &str = "/favicon.ico";
pub const FAVICON_SVG_PATH: &str = "/favicon.svg";
pub const APPLE_TOUCH_ICON_PATH: &str = "/apple-touch-icon.png";
pub const ISLANDS_ROUTE: &str = "/islands/*asset";
pub const ISLANDS_BOOT_PATH: &str = "/islands/boot.js";

pub static APP_CSS_VERSION: LazyLock<String> = LazyLock::new(|| {
    Sha256::digest(APP_CSS.as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
});
pub static APP_CSS_HREF: LazyLock<String> =
    LazyLock::new(|| format!("{APP_CSS_PATH}?v={}", *APP_CSS_VERSION));
