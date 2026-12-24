//! Application metadata, ported 1:1 from the original `meta.ahk`.

#[allow(dead_code)]
pub const NAME_EN: &str = "Domiso Automata";
#[allow(dead_code)]
pub const NAME_ZH: &str = "自动弹琴人偶";
pub const VERSION: &str = "1.0.0";
pub const VERSION_FILENAME: &str = "version.txt";
pub const BINARY_FILENAME: &str = "Domiso-Genshin.exe";
pub const DOWNLOAD_FILENAME: &str = "DomisoGenshin.zip";

/// Release download path appended to a mirror host. Kept compatible with the
/// original AHK release feed; change this (and `MIRROR_LIST`) when publishing
/// a Rust build.
pub const DOWNLOAD_URL_PATH: &str = "/Nigh/DoMiSo-genshin/releases/latest/download/";

pub const MIRROR_LIST: [&str; 2] = ["https://github.com", "https://ghproxy.com/https://github.com"];

pub const GITHUB_PAGE: &str = "https://github.com/Nigh/DoMiSo-genshin";
pub const DONATE_PAGE: &str = "https://ko-fi.com/xianii";