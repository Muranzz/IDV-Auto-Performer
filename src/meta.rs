//! Application metadata, ported 1:1 from the original `meta.ahk`.

#[allow(dead_code)]
pub const NAME_EN: &str = "Auto Piano Puppet";
pub const NAME_ZH: &str = "自动弹琴人偶";
pub const VERSION: &str = "1.0.0";
pub const VERSION_FILENAME: &str = "version.txt";
pub const BINARY_FILENAME: &str = "自动弹琴人偶.exe";
pub const DOWNLOAD_FILENAME: &str = "AutoPianoPuppet.zip";
pub const CHECKSUM_FILENAME: &str = "AutoPianoPuppet.zip.sha256";

/// Upstream project page kept for attribution / source reference.
/// This fork has no public release feed configured by default; users who
/// publish a feed can set `[update] feed=<base-url>/` in `setting.ini`.
pub const GITHUB_PAGE: &str = "https://github.com/Nigh/DoMiSo-Universal";
pub const DONATE_PAGE: &str = "https://ko-fi.com/xianii";