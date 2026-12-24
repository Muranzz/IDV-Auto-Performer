//! Application metadata: display names, version and release file names.

#[allow(dead_code)]
pub const NAME_EN: &str = "IDV Auto Performer";
pub const NAME_ZH: &str = "第五人格演奏助手";
pub const VERSION: &str = "1.0.0";
pub const VERSION_FILENAME: &str = "version.txt";
/// The built executable's file name; the updater restarts this same name.
pub const BINARY_FILENAME: &str = "IDV-Auto-Performer.exe";
/// Asset names the updater expects on a GitHub Release.
pub const DOWNLOAD_FILENAME: &str = "IdentityVPerformanceAssistant.zip";
pub const CHECKSUM_FILENAME: &str = "IdentityVPerformanceAssistant.zip.sha256";

/// Public project repository, opened from the tray menu.
pub const GITHUB_PAGE: &str = "https://github.com/Muranzz/IDV-Auto-Performer";
