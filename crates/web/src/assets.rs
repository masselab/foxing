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
pub struct EmbeddedAsset {
    pub path: &'static str,
    pub content_type: &'static str,
    pub cache_control: &'static str,
    pub body: &'static [u8],
}

const HOUR_CACHE: &str = "public, max-age=3600";
const DAY_CACHE: &str = "public, max-age=86400";
const WEEK_CACHE: &str = "public, max-age=604800";

pub const EMBEDDED_ASSETS: &[EmbeddedAsset] = &[
    EmbeddedAsset {
        path: THEME_INIT_PATH,
        content_type: "text/javascript; charset=utf-8",
        cache_control: HOUR_CACHE,
        body: THEME_INIT_JS.as_bytes(),
    },
    EmbeddedAsset {
        path: INTERFACE_FONT_PATH,
        content_type: "font/woff2",
        cache_control: WEEK_CACHE,
        body: INTERFACE_FONT_WOFF2,
    },
    EmbeddedAsset {
        path: FAVICON_PATH,
        content_type: "image/x-icon",
        cache_control: DAY_CACHE,
        body: FAVICON_ICO,
    },
    EmbeddedAsset {
        path: FAVICON_SVG_PATH,
        content_type: "image/svg+xml",
        cache_control: DAY_CACHE,
        body: FAVICON_SVG.as_bytes(),
    },
    EmbeddedAsset {
        path: APPLE_TOUCH_ICON_PATH,
        content_type: "image/png",
        cache_control: DAY_CACHE,
        body: APPLE_TOUCH_ICON_PNG,
    },
];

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
