//! Auto-update + self-update helper.
//!
//! Port of `update.ahk` / `updater.c`, extended with GitHub Releases:
//! * check the selected built-in route on startup once per day or on demand;
//! * ask the user before downloading when a newer semantic version exists;
//! * download `IdentityVAutoPerformer.zip` — for GitHub releases the
//!   download tries a direct connection first and then falls back to the
//!   community proxy prefixes in order — verify its SHA-256 (the asset digest
//!   from the GitHub API, or the `.sha256` sidecar), then run the same
//!   executable in updater mode (`___ORIGIN_ME___`) from a temporary copy:
//!   wait for the parent to exit, extract the zip over the install directory,
//!   start the new binary and delete the temporary helper.
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::infra::windows as win;
use crate::meta;

/// GitHub repository hosting the public releases of this app.
pub const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/Muranzz/IDV-Auto-Performer/releases/latest";

/// Gitee mirror repository release API (domestic source option).
pub const GITEE_LATEST_RELEASE_API: &str =
    "https://gitee.com/api/v5/repos/muranzz/IDV-Auto-Performer/releases/latest";

/// Update source / route mode stored in `setting.ini` `[update] mirror`.
pub const MIRROR_AUTO: i32 = 0;
pub const MIRROR_GITHUB: i32 = 1;
pub const MIRROR_GITEE: i32 = 2;
pub const MIRROR_PROXY_BASE: i32 = 10;

/// Selectable options `(mode_id, label, short_host_hint)` shared by UI & updater.
pub const MIRROR_OPTIONS: [(i32, &str, &str); 8] = [
    (MIRROR_AUTO, "自动（依次尝试可用线路）", "自动回退"),
    (MIRROR_GITHUB, "GitHub 官方直连", "github.com"),
    (MIRROR_GITEE, "Gitee 国内镜像", "gitee.com"),
    (MIRROR_PROXY_BASE, "代理镜像 · gh-proxy.com", "gh-proxy.com"),
    (
        MIRROR_PROXY_BASE + 1,
        "代理镜像 · gh-proxy.org",
        "gh-proxy.org",
    ),
    (
        MIRROR_PROXY_BASE + 2,
        "代理镜像 · ghproxy.imciel.com",
        "imciel.com",
    ),
    (MIRROR_PROXY_BASE + 3, "代理镜像 · fastgit.cc", "fastgit.cc"),
    (
        MIRROR_PROXY_BASE + 4,
        "代理镜像 · xsadwsd.kdns.fr",
        "kdns.fr",
    ),
];

/// Clamp an arbitrary ini/UI value to a supported mirror mode.
pub fn normalize_mirror(v: i32) -> i32 {
    if MIRROR_OPTIONS.iter().any(|(id, _, _)| *id == v) {
        v
    } else {
        MIRROR_AUTO
    }
}

pub fn mirror_label(v: i32) -> &'static str {
    let v = normalize_mirror(v);
    MIRROR_OPTIONS
        .iter()
        .find(|(id, _, _)| *id == v)
        .map(|(_, l, _)| *l)
        .unwrap_or("自动（依次尝试可用线路）")
}

pub fn mirror_host_hint(v: i32) -> &'static str {
    let v = normalize_mirror(v);
    MIRROR_OPTIONS
        .iter()
        .find(|(id, _, _)| *id == v)
        .map(|(_, _, h)| *h)
        .unwrap_or("自动回退")
}

/// Short description of how the selected mirror routes update requests.
pub fn mirror_route_hint(v: i32) -> &'static str {
    match normalize_mirror(v) {
        MIRROR_GITHUB => "固定使用 GitHub Releases 直连检查与下载更新包",
        MIRROR_GITEE => "固定从 Gitee 发行版镜像检查并直连下载更新包",
        MIRROR_AUTO => "按「GitHub 直连 → 内置代理镜像」顺序自动回退下载",
        _ => "固定通过所选代理镜像下载更新包，并校验 SHA-256",
    }
}

/// Community GitHub download mirrors. They are tried in order after a direct
/// download fails, so a throttled or blocked GitHub connection can still
/// fetch the release archive.
pub const DEFAULT_GITHUB_PROXIES: [&str; 5] = [
    "https://gh-proxy.com/",
    "https://gh-proxy.org/",
    "https://ghproxy.imciel.com/",
    "https://fastgit.cc/",
    "https://xsadwsd.kdns.fr/",
];

/// Where an available update should be downloaded from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateSource {
    /// GitHub Release: the zip asset is tried directly first and then via
    /// each proxy prefix in `proxies`. `sha256` comes from the GitHub API
    /// asset digest when present; otherwise the `.sha256` asset is fetched.
    GitHub {
        zip_url: String,
        sha256: Option<String>,
        sha256_url: Option<String>,
        proxies: Vec<String>,
    },
    /// GitHub Release pinned to a single chosen proxy prefix. The archive is
    /// fetched exclusively via `<proxy><zip_url>`; the `.sha256` sidecar (when
    /// the API digest is absent) is fetched via `<proxy><sha256_url>` as well.
    ProxiedGitHub {
        zip_url: String,
        proxy: String,
        sha256: Option<String>,
        sha256_url: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    Available {
        version: String,
        source: UpdateSource,
    },
    UpToDate,
    Failed,
    DownloadReady,
    DownloadFailed(String),
}

/// A single asset of a GitHub release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub sha256: Option<String>,
}

/// The parts of a GitHub release this updater needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubRelease {
    pub version: String,
    pub zip: ReleaseAsset,
    pub sha256_asset_url: Option<String>,
}

fn normalize_version(tag: &str) -> String {
    let t = tag.trim();
    t.strip_prefix('v')
        .or_else(|| t.strip_prefix('V'))
        .unwrap_or(t)
        .to_string()
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parse the JSON returned by GitHub's `releases/latest` endpoint. Returns
/// `None` unless the release carries a valid version tag and the update zip
/// asset.
pub fn parse_github_release(json: &str) -> Option<GitHubRelease> {
    let root: serde_json::Value = serde_json::from_str(json).ok()?;
    let tag = root.get("tag_name")?.as_str()?;
    let version = normalize_version(tag);
    parse_version(&version)?;
    let assets = root.get("assets")?.as_array()?;
    let mut zip: Option<ReleaseAsset> = None;
    let mut sha256_asset_url: Option<String> = None;
    for asset in assets {
        let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let url = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if url.is_empty() {
            continue;
        }
        if name == meta::DOWNLOAD_FILENAME {
            let digest = asset
                .get("digest")
                .and_then(|v| v.as_str())
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(|s| s.to_ascii_lowercase())
                .filter(|s| is_sha256_hex(s));
            zip = Some(ReleaseAsset {
                name: name.to_string(),
                url: url.to_string(),
                sha256: digest,
            });
        } else if name == meta::CHECKSUM_FILENAME {
            sha256_asset_url = Some(url.to_string());
        }
    }
    Some(GitHubRelease {
        version,
        zip: zip?,
        sha256_asset_url,
    })
}

pub fn today_mmdd() -> String {
    let t = win::local_time();
    format!("{:02}{:02}", t.month, t.day)
}

fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    let c = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

fn is_newer(remote: &str, current: &str) -> bool {
    match (parse_version(remote), parse_version(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

/// Candidate download URLs for `url`: the direct GitHub URL first, then each
/// proxy prefix (`<prefix><url>`).
pub fn proxy_routes_for(url: &str, proxies: &[String]) -> Vec<String> {
    let mut routes = Vec::with_capacity(proxies.len() + 1);
    routes.push(url.to_string());
    routes.extend(proxies.iter().map(|p| format!("{p}{url}")));
    routes
}

/// Parse a SHA-256 sidecar file (`<hex>  filename` is also accepted).
pub fn parse_sha256_text(text: &str) -> Option<String> {
    let token = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?
        .split_whitespace()
        .next()?;
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

mod check;
mod checksum;
mod download;
pub(crate) use check::*;
pub(crate) use checksum::*;
pub(crate) use download::*;
#[cfg(test)]
mod tests;
