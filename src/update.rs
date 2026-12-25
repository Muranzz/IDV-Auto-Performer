//! Auto-update + self-update helper.
//!
//! Port of `update.ahk` / `updater.c`, extended with GitHub Releases:
//! * once per day, check for a newer version — by default from the public
//!   GitHub Releases API (`/releases/latest`), or from the semicolon-separated
//!   `setting.ini` `[update] feed=...` base URLs when configured;
//! * ask the user before downloading when a newer semantic version exists;
//! * download `IdentityVAutoPerformer.zip` — for GitHub releases the
//!   download tries a direct connection first and then falls back to the
//!   community proxy prefixes in order — verify its SHA-256 (the asset digest
//!   from the GitHub API, or the `.sha256` sidecar), then run the same
//!   executable in updater mode (`___ORIGIN_ME___`) from a temporary copy:
//!   wait for the parent to exit, extract the zip over the install directory,
//!   start the new binary and delete the temporary helper.
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::meta;
use crate::settings::{IniFile, Settings};
use crate::win;

const WAIT_INFINITE: u32 = 0xFFFF_FFFF;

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
/// fetch the release archive. A `[update] proxy=...` entry in `setting.ini`
/// (semicolon separated) replaces this list.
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
    /// Manifest-style feed: `<base>/version.txt`, `<base>/<zip>` and
    /// `<base>/<zip>.sha256`.
    Feed { base_url: String },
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

/// Split a semicolon-separated base URL list into normalized entries, each
/// guaranteed to end with `/`.
fn parse_base_urls(raw: &str) -> Vec<String> {
    raw.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            if s.ends_with('/') {
                s.to_string()
            } else {
                format!("{s}/")
            }
        })
        .collect()
}

/// Split `[update] feed` into normalized base URLs. Each entry is trimmed
/// and guaranteed to end with `/`.
pub fn parse_feeds(raw: &str) -> Vec<String> {
    parse_base_urls(raw)
}

/// Split `[update] proxy` into normalized proxy prefixes.
pub fn parse_proxies(raw: &str) -> Vec<String> {
    parse_base_urls(raw)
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

/// SHA-256 (FIPS 180-4), used to verify downloaded update archives without
/// adding a third-party dependency.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for part in h {
        out.push_str(&format!("{part:08x}"));
    }
    out
}

fn mark_checked(ini_path: &Path) {
    let mut ini = IniFile::load(ini_path);
    ini.set("update", "last", &today_mmdd());
    let _ = ini.save(ini_path);
}

/// Spawn the background update check (no-op in non-admin builds is not
/// required; the check itself never needs elevation).
pub fn check_in_background(settings: Settings, ini_path: PathBuf, tx: Sender<UpdateEvent>) {
    std::thread::spawn(move || {
        let today = today_mmdd();
        if !settings.auto_update {
            crate::logging::write("已关闭自动更新，跳过检查", 0);
            if settings.last_update != today {
                mark_checked(&ini_path);
            }
            return;
        }
        if settings.last_update == today {
            return;
        }
        crate::logging::write("正在检查更新", 0);

        // A manually configured feed takes precedence in Auto mode over the
        // default GitHub Releases route. Explicit non-Auto mirror choices win.
        let mirror = normalize_mirror(settings.mirror);
        let feeds = if mirror == MIRROR_AUTO {
            parse_feeds(&settings.update_feed)
        } else {
            Vec::new()
        };
        if !feeds.is_empty() {
            check_feeds(&feeds, &ini_path, &tx);
            return;
        }
        match mirror {
            MIRROR_GITEE => check_gitee_release(&ini_path, &tx),
            MIRROR_PROXY_BASE.. if mirror >= MIRROR_PROXY_BASE => {
                check_proxy_release(mirror, &ini_path, &tx)
            }
            _ => check_github_release(&settings, &ini_path, &tx),
        }
    });
}

fn check_feeds(feeds: &[String], ini_path: &Path, tx: &Sender<UpdateEvent>) {
    for (idx, base) in feeds.iter().enumerate() {
        let url = format!("{base}{}", meta::VERSION_FILENAME);
        match win::http_get(&url, 10_000) {
            Ok(body) => {
                let remote = String::from_utf8_lossy(&body).trim().to_string();
                crate::logging::write(&format!("更新请求成功，最新版本={remote}"), 1);
                if is_newer(&remote, meta::VERSION) {
                    let _ = tx.send(UpdateEvent::Available {
                        version: remote,
                        source: UpdateSource::Feed {
                            base_url: base.clone(),
                        },
                    });
                } else {
                    mark_checked(ini_path);
                    let _ = tx.send(UpdateEvent::UpToDate);
                }
                return;
            }
            Err(e) => {
                crate::logging::write(&format!("更新源 {} 请求失败：{e}", idx + 1), 1);
            }
        }
    }
    let _ = tx.send(UpdateEvent::Failed);
}

/// Check the public GitHub repository's latest release.
fn check_github_release(settings: &Settings, ini_path: &Path, tx: &Sender<UpdateEvent>) {
    crate::logging::write("正在从 GitHub Releases 检查更新", 0);
    let body = match win::http_get(GITHUB_LATEST_RELEASE_API, 15_000) {
        Ok(b) => b,
        Err(e) => {
            if e.contains("404") {
                // The repository exists but no release has been published yet.
                crate::logging::write("GitHub 仓库尚未发布任何 Release，跳过更新检查", 0);
                mark_checked(ini_path);
                let _ = tx.send(UpdateEvent::UpToDate);
            } else {
                crate::logging::write(&format!("GitHub Releases 请求失败：{e}"), 1);
                let _ = tx.send(UpdateEvent::Failed);
            }
            return;
        }
    };
    let text = String::from_utf8_lossy(&body);
    let Some(release) = parse_github_release(&text) else {
        crate::logging::write("GitHub Releases 响应无法解析或缺少更新包附件", 1);
        let _ = tx.send(UpdateEvent::Failed);
        return;
    };
    crate::logging::write(&format!("GitHub Releases 最新版本={}", release.version), 1);
    if !is_newer(&release.version, meta::VERSION) {
        mark_checked(ini_path);
        let _ = tx.send(UpdateEvent::UpToDate);
        return;
    }
    let proxies: Vec<String> = if normalize_mirror(settings.mirror) == MIRROR_GITHUB {
        // Pinned GitHub direct: never fall back to proxy routes.
        Vec::new()
    } else if settings.update_proxy.trim().is_empty() {
        DEFAULT_GITHUB_PROXIES
            .iter()
            .map(|s| s.to_string())
            .collect()
    } else {
        parse_proxies(&settings.update_proxy)
    };
    let _ = tx.send(UpdateEvent::Available {
        version: release.version,
        source: UpdateSource::GitHub {
            zip_url: release.zip.url,
            sha256: release.zip.sha256,
            sha256_url: release.sha256_asset_url,
            proxies,
        },
    });
}

fn check_gitee_release(ini_path: &Path, tx: &Sender<UpdateEvent>) {
    crate::logging::write("正在从 Gitee 镜像检查更新", 0);
    let body = match win::http_get(GITEE_LATEST_RELEASE_API, 15_000) {
        Ok(b) => b,
        Err(e) => {
            if e.contains("404") {
                crate::logging::write("Gitee 镜像尚未发布 Release，跳过更新检查", 0);
                mark_checked(ini_path);
                let _ = tx.send(UpdateEvent::UpToDate);
            } else {
                crate::logging::write(&format!("Gitee 镜像请求失败：{e}"), 1);
                let _ = tx.send(UpdateEvent::Failed);
            }
            return;
        }
    };
    let text = String::from_utf8_lossy(&body);
    // Gitee API v5 shares tag_name / assets[].name / browser_download_url.
    let Some(release) = parse_github_release(&text) else {
        crate::logging::write("Gitee 发行信息无法解析或缺少更新包附件", 1);
        let _ = tx.send(UpdateEvent::Failed);
        return;
    };
    crate::logging::write(&format!("Gitee 镜像最新版本={}", release.version), 1);
    if !is_newer(&release.version, meta::VERSION) {
        mark_checked(ini_path);
        let _ = tx.send(UpdateEvent::UpToDate);
        return;
    }
    let _ = tx.send(UpdateEvent::Available {
        version: release.version,
        source: UpdateSource::GitHub {
            zip_url: release.zip.url,
            sha256: release.zip.sha256,
            sha256_url: release.sha256_asset_url,
            // Gitee URLs are fetched directly, never via GitHub proxies.
            proxies: Vec::new(),
        },
    });
}

fn check_proxy_release(mirror: i32, ini_path: &Path, tx: &Sender<UpdateEvent>) {
    let idx = (mirror - MIRROR_PROXY_BASE) as usize;
    if idx >= DEFAULT_GITHUB_PROXIES.len() {
        crate::logging::write(&format!("未知代理镜像编号 {mirror}"), 1);
        let _ = tx.send(UpdateEvent::Failed);
        return;
    }
    let proxy = DEFAULT_GITHUB_PROXIES[idx];
    let proxied_api = format!("{proxy}{GITHUB_LATEST_RELEASE_API}");
    crate::logging::write(&format!("正在通过指定代理镜像检查更新：{proxy}"), 0);
    let body = match win::http_get(&proxied_api, 12_000) {
        Ok(b) => Some(b),
        Err(e) => {
            crate::logging::write(
                &format!("代理 API 请求失败（{e}），尝试直连 GitHub API 获取版本元数据"),
                1,
            );
            match win::http_get(GITHUB_LATEST_RELEASE_API, 15_000) {
                Ok(b) => Some(b),
                Err(e2) => {
                    if e2.contains("404") {
                        mark_checked(ini_path);
                        let _ = tx.send(UpdateEvent::UpToDate);
                    } else {
                        crate::logging::write(&format!("GitHub API 请求失败：{e2}"), 1);
                        let _ = tx.send(UpdateEvent::Failed);
                    }
                    None
                }
            }
        }
    };
    let Some(body) = body else {
        return;
    };
    let text = String::from_utf8_lossy(&body);
    let Some(release) = parse_github_release(&text) else {
        crate::logging::write("GitHub Releases 响应无法解析或缺少更新包附件", 1);
        let _ = tx.send(UpdateEvent::Failed);
        return;
    };
    crate::logging::write(
        &format!("指定代理镜像检查完成，最新版本={}", release.version),
        1,
    );
    if !is_newer(&release.version, meta::VERSION) {
        mark_checked(ini_path);
        let _ = tx.send(UpdateEvent::UpToDate);
        return;
    }
    let _ = tx.send(UpdateEvent::Available {
        version: release.version,
        source: UpdateSource::ProxiedGitHub {
            zip_url: release.zip.url,
            proxy: proxy.to_string(),
            sha256: release.zip.sha256,
            sha256_url: release.sha256_asset_url,
        },
    });
}

/// Candidate URLs for the update archive: a direct URL first, then proxies.
fn download_routes(source: &UpdateSource) -> Vec<String> {
    match source {
        UpdateSource::Feed { base_url } => {
            vec![format!("{base_url}{}", meta::DOWNLOAD_FILENAME)]
        }
        UpdateSource::GitHub {
            zip_url, proxies, ..
        } => proxy_routes_for(zip_url, proxies),
        UpdateSource::ProxiedGitHub { zip_url, proxy, .. } => {
            vec![format!("{proxy}{zip_url}")]
        }
    }
}

/// Resolve the expected SHA-256 of the update archive.
///
/// Prefers the digest embedded in the GitHub Release API response; otherwise
/// fetches the small `.sha256` sidecar (direct URL first, then proxies).
fn resolve_expected_sha256(source: &UpdateSource) -> Result<String, String> {
    let checksum_routes: Vec<String> = match source {
        UpdateSource::Feed { base_url } => {
            vec![format!("{base_url}{}", meta::CHECKSUM_FILENAME)]
        }
        UpdateSource::ProxiedGitHub {
            sha256,
            sha256_url,
            proxy,
            ..
        } => {
            if let Some(hash) = sha256 {
                if is_sha256_hex(hash) {
                    return Ok(hash.clone());
                }
            }
            match sha256_url {
                Some(url) => vec![format!("{proxy}{url}")],
                None => {
                    return Err(
                        "所选代理线路的 GitHub Release 缺少校验值（digest 与 .sha256 附件）"
                            .to_string(),
                    );
                }
            }
        }
        UpdateSource::GitHub {
            sha256,
            sha256_url,
            proxies,
            ..
        } => {
            if let Some(hash) = sha256 {
                if is_sha256_hex(hash) {
                    return Ok(hash.clone());
                }
            }
            match sha256_url {
                Some(url) => proxy_routes_for(url, proxies),
                None => {
                    return Err(
                        "GitHub Release 未提供更新包校验值（缺少 digest 与 .sha256 附件）"
                            .to_string(),
                    );
                }
            }
        }
    };
    let mut errors: Vec<String> = Vec::new();
    for (i, url) in checksum_routes.iter().enumerate() {
        match win::http_get(url, 30_000) {
            Ok(body) => match parse_sha256_text(&String::from_utf8_lossy(&body)) {
                Some(v) => {
                    if i > 0 {
                        crate::logging::write(&format!("校验文件通过备用线路 {} 获取", i), 1);
                    }
                    return Ok(v);
                }
                None => errors.push(format!("线路 {} 校验文件格式无效", i + 1)),
            },
            Err(e) => errors.push(format!("线路 {} 获取校验文件失败：{e}", i + 1)),
        }
    }
    Err(format!("无法获取更新包校验文件：{}", errors.join("；")))
}

fn route_label(index: usize, source: &UpdateSource) -> String {
    if index == 0 {
        return match source {
            UpdateSource::GitHub { zip_url, .. } => {
                if zip_url.contains("gitee.com/") {
                    "Gitee 镜像".to_string()
                } else {
                    "GitHub 直连".to_string()
                }
            }
            UpdateSource::Feed { .. } => "更新源".to_string(),
            UpdateSource::ProxiedGitHub { proxy, .. } => {
                let host = proxy
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .split('/')
                    .next()
                    .unwrap_or(proxy.as_str());
                format!("指定代理 {host}")
            }
        };
    }
    format!("代理线路 {index}")
}

/// Download the release zip and launch the temporary updater helper.
pub fn download_in_background(source: UpdateSource, ini_path: PathBuf, tx: Sender<UpdateEvent>) {
    std::thread::spawn(move || {
        let target_dir = win::current_exe()
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let zip_path = target_dir.join(meta::DOWNLOAD_FILENAME);
        if zip_path.exists() {
            let _ = std::fs::remove_file(&zip_path);
        }

        let expected = match resolve_expected_sha256(&source) {
            Ok(v) => v,
            Err(e) => {
                let _ = tx.send(UpdateEvent::DownloadFailed(e));
                return;
            }
        };

        // Try the direct connection first, then each proxy prefix in order.
        let mut errors: Vec<String> = Vec::new();
        let mut downloaded: Option<Vec<u8>> = None;
        for (i, url) in download_routes(&source).iter().enumerate() {
            let label = route_label(i, &source);
            // Give the direct GitHub attempt a shorter budget so a blocked
            // connection falls back to the proxies quickly.
            let timeout_ms = if i == 0 { 20_000 } else { 60_000 };
            match win::http_get(url, timeout_ms) {
                Ok(body) => {
                    let actual = sha256_hex(&body);
                    if actual.eq_ignore_ascii_case(&expected) {
                        crate::logging::write(&format!("更新包下载成功（线路：{label}）"), 0);
                        downloaded = Some(body);
                        break;
                    }
                    let msg =
                        format!("{label} 下载内容校验失败：期望 SHA-256 {expected}，实际 {actual}");
                    crate::logging::write(&msg, 1);
                    errors.push(msg);
                }
                Err(e) => {
                    crate::logging::write(&format!("{label} 下载失败：{e}"), 1);
                    errors.push(format!("{label}：{e}"));
                }
            }
        }
        let Some(body) = downloaded else {
            let _ = tx.send(UpdateEvent::DownloadFailed(format!(
                "更新包完整性校验失败或所有下载线路均不可用：{}",
                errors.join("；")
            )));
            return;
        };
        if let Err(e) = std::fs::write(&zip_path, &body) {
            let _ = tx.send(UpdateEvent::DownloadFailed(e.to_string()));
            return;
        }
        mark_checked(&ini_path);

        // Copy ourselves to a temp helper so the install dir binary isn't locked.
        let self_exe = win::current_exe();
        let helper =
            std::env::temp_dir().join(format!("idv_assistant_updater_{}.exe", std::process::id()));
        if let Err(e) = std::fs::copy(&self_exe, &helper) {
            let _ = tx.send(UpdateEvent::DownloadFailed(e.to_string()));
            return;
        }
        let spawned = std::process::Command::new(&helper)
            .arg("___ORIGIN_ME___")
            .arg(std::process::id().to_string())
            .arg(&zip_path)
            .arg(&target_dir)
            .arg(meta::BINARY_FILENAME)
            .spawn();
        match spawned {
            Ok(_) => {
                let _ = tx.send(UpdateEvent::DownloadReady);
            }
            Err(e) => {
                let _ = tx.send(UpdateEvent::DownloadFailed(e.to_string()));
            }
        }
    });
}

/// Updater helper mode. Never returns.
///
/// Args: `___ORIGIN_ME___ <parent_pid> <zip_path> <target_dir> <binary_name>`
pub fn helper_main(args: &[String]) -> ! {
    let parent_pid: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let zip_path = PathBuf::from(args.get(3).cloned().unwrap_or_default());
    let target_dir = PathBuf::from(args.get(4).cloned().unwrap_or_default());
    let binary_name = args
        .get(5)
        .cloned()
        .unwrap_or_else(|| meta::BINARY_FILENAME.to_string());

    // 1. wait for the previous instance to exit. No fixed timeout: the update
    // dialog may stay open for a long time before the user clicks "立即重启",
    // and overwriting the running exe would fail.
    if parent_pid != 0 {
        unsafe {
            let handle = win::OpenProcess(0x0010_0000 /* SYNCHRONIZE */, 0, parent_pid);
            if !handle.is_null() {
                win::WaitForSingleObject(handle, WAIT_INFINITE);
                win::CloseHandle(handle);
            }
        }
    }

    // 2. extract the archive over the install directory
    let extract_result = extract_zip(&zip_path, &target_dir);
    let _ = std::fs::remove_file(&zip_path);

    if let Err(e) = &extract_result {
        // The main UI has already exited, so leave a diagnostic file next to
        // the app for troubleshooting instead of failing silently.
        let _ = std::fs::write(
            target_dir.join("update_error.log"),
            format!("更新解压失败：{e}\r\n"),
        );
    }

    if extract_result.is_ok() {
        // 3. start the new binary
        let exe = target_dir.join(&binary_name);
        let _ = std::process::Command::new(&exe)
            .current_dir(&target_dir)
            .spawn();
    }

    // 4. delete this temporary helper shortly after exit
    let self_path = win::current_exe();
    if let Ok(self_str) = self_path.into_os_string().into_string() {
        let _ = std::process::Command::new("cmd")
            .args([
                "/C",
                "ping -n 2 127.0.0.1 > NUL & del /f /q",
                &format!("\"{self_str}\""),
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    std::process::exit(extract_result.map(|_| 0).unwrap_or(1));
}

fn extract_zip(zip_path: &Path, target_dir: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let out_path = target_dir.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
            let _ = out_file.flush();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison() {
        assert!(is_newer("0.99.10", "0.99.9"));
        assert!(is_newer("1.0.0", "0.99.9"));
        assert!(!is_newer("0.99.9", "0.99.9"));
        assert!(!is_newer("0.99.8", "0.99.9"));
        assert!(!is_newer("garbage", "0.99.9"));
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"The quick brown fox jumps over the lazy dog"),
            "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
        );
    }

    #[test]
    fn sha256_sidecar_parsing() {
        let h = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        assert_eq!(parse_sha256_text(h), Some(h.to_ascii_lowercase()));
        assert_eq!(
            parse_sha256_text(&format!("{h}  IdentityVAutoPerformer.zip\n")),
            Some(h.to_ascii_lowercase())
        );
        assert_eq!(parse_sha256_text("not-a-hash"), None);
        assert_eq!(parse_sha256_text(""), None);
    }

    #[test]
    fn feed_list_parsing() {
        assert_eq!(
            parse_feeds(" https://example.com/releases/ ; ;https://mirror.example.com/rel "),
            vec![
                "https://example.com/releases/".to_string(),
                "https://mirror.example.com/rel/".to_string()
            ]
        );
        assert!(parse_feeds("  ").is_empty());
    }

    #[test]
    fn proxy_list_and_route_order() {
        let proxies = parse_proxies("https://gh-proxy.com; https://gh-proxy.org/");
        assert_eq!(
            proxies,
            vec![
                "https://gh-proxy.com/".to_string(),
                "https://gh-proxy.org/".to_string()
            ]
        );
        let routes = proxy_routes_for(
            "https://github.com/o/r/releases/download/v1/a.zip",
            &proxies,
        );
        assert_eq!(
            routes,
            vec![
                "https://github.com/o/r/releases/download/v1/a.zip".to_string(),
                "https://gh-proxy.com/https://github.com/o/r/releases/download/v1/a.zip"
                    .to_string(),
                "https://gh-proxy.org/https://github.com/o/r/releases/download/v1/a.zip"
                    .to_string(),
            ]
        );
    }

    #[test]
    fn github_release_json_parsing() {
        let digest = "3302ede09745d33ca2b287bf3c6434c54cb35c3b408a7d3a265939961add5a1a";
        let json = format!(
            r#"{{
              "tag_name": "v1.2.0",
              "assets": [
                {{ "name": "notes.txt", "browser_download_url": "https://example.com/notes.txt" }},
                {{
                  "name": "{}",
                  "browser_download_url": "https://github.com/o/r/releases/download/v1.2.0/{}",
                  "digest": "sha256:{digest}"
                }},
                {{
                  "name": "{}",
                  "browser_download_url": "https://github.com/o/r/releases/download/v1.2.0/{}"
                }}
              ]
            }}"#,
            meta::DOWNLOAD_FILENAME,
            meta::DOWNLOAD_FILENAME,
            meta::CHECKSUM_FILENAME,
            meta::CHECKSUM_FILENAME
        );
        let rel = parse_github_release(&json).expect("valid release json");
        assert_eq!(rel.version, "1.2.0");
        assert_eq!(rel.zip.name, meta::DOWNLOAD_FILENAME);
        assert_eq!(rel.zip.sha256.as_deref(), Some(digest));
        assert!(rel
            .sha256_asset_url
            .unwrap()
            .ends_with(meta::CHECKSUM_FILENAME));

        // Missing zip asset -> not an installable release.
        assert!(parse_github_release(r#"{"tag_name":"v1.2.0","assets":[]}"#).is_none());
        // Missing / invalid tag -> rejected.
        assert!(parse_github_release(r#"{"assets":[]}"#).is_none());
        assert!(parse_github_release(r#"{"tag_name":"latest","assets":[]}"#).is_none());
        // Plain tag without the "v" prefix is accepted.
        let plain = format!(
            r#"{{"tag_name":"1.0.0","assets":[{{"name":"{}","browser_download_url":"https://example.com/a.zip"}}]}}"#,
            meta::DOWNLOAD_FILENAME
        );
        let rel = parse_github_release(&plain).expect("plain tag");
        assert_eq!(rel.version, "1.0.0");
        assert_eq!(rel.zip.sha256, None);
        assert_eq!(rel.sha256_asset_url, None);
    }
    #[test]
    fn mirror_options_and_normalization() {
        assert_eq!(MIRROR_OPTIONS.len(), 8);
        assert_eq!(normalize_mirror(0), MIRROR_AUTO);
        assert_eq!(normalize_mirror(2), MIRROR_GITEE);
        assert_eq!(normalize_mirror(14), MIRROR_PROXY_BASE + 4);
        assert_eq!(normalize_mirror(-3), MIRROR_AUTO);
        assert_eq!(normalize_mirror(999), MIRROR_AUTO);
        assert_eq!(mirror_label(1), "GitHub 官方直连");
        assert_eq!(mirror_host_hint(11), "gh-proxy.org");
        assert!(mirror_route_hint(0).contains("自动回退"));
    }

    #[test]
    fn pinned_mirror_download_routes() {
        let zip = "https://github.com/o/r/releases/download/v1/a.zip";
        let auto_src = UpdateSource::GitHub {
            zip_url: zip.to_string(),
            sha256: None,
            sha256_url: None,
            proxies: DEFAULT_GITHUB_PROXIES
                .iter()
                .map(|s| s.to_string())
                .collect(),
        };
        let auto_routes = download_routes(&auto_src);
        assert_eq!(auto_routes.len(), 6);
        assert_eq!(auto_routes[0], zip);

        let gh_direct = UpdateSource::GitHub {
            zip_url: zip.to_string(),
            sha256: None,
            sha256_url: None,
            proxies: Vec::new(),
        };
        assert_eq!(download_routes(&gh_direct), vec![zip.to_string()]);

        let pinned = UpdateSource::ProxiedGitHub {
            zip_url: zip.to_string(),
            proxy: "https://gh-proxy.org/".to_string(),
            sha256: None,
            sha256_url: Some(
                "https://github.com/o/r/releases/download/v1/a.zip.sha256".to_string(),
            ),
        };
        assert_eq!(
            download_routes(&pinned),
            vec![
                "https://gh-proxy.org/https://github.com/o/r/releases/download/v1/a.zip"
                    .to_string()
            ]
        );
        assert_eq!(route_label(0, &pinned), "指定代理 gh-proxy.org");

        let gitee_zip = "https://gitee.com/muranzz/IDV-Auto-Performer/releases/download/v1/a.zip";
        let gitee_src = UpdateSource::GitHub {
            zip_url: gitee_zip.to_string(),
            sha256: None,
            sha256_url: None,
            proxies: Vec::new(),
        };
        assert_eq!(download_routes(&gitee_src), vec![gitee_zip.to_string()]);
        assert_eq!(route_label(0, &gitee_src), "Gitee 镜像");
    }

    #[test]
    fn gitee_release_json_parses_and_falls_back_to_sidecar() {
        let json = r#"{
          "tag_name": "v1.0.0",
          "assets": [
            {
              "name": "IdentityVAutoPerformer.zip",
              "browser_download_url": "https://gitee.com/muranzz/IDV-Auto-Performer/releases/download/v1.0.0/IdentityVAutoPerformer.zip"
            },
            {
              "name": "IdentityVAutoPerformer.zip.sha256",
              "browser_download_url": "https://gitee.com/muranzz/IDV-Auto-Performer/releases/download/v1.0.0/IdentityVAutoPerformer.zip.sha256"
            }
          ]
        }"#;
        let rel = parse_github_release(json).expect("gitee release json");
        assert_eq!(rel.version, "1.0.0");
        assert_eq!(rel.zip.sha256, None);
        assert!(rel
            .sha256_asset_url
            .as_deref()
            .unwrap_or("")
            .contains("gitee.com/"));
    }
}
