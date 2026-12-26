/// Candidate URLs for the update archive: a direct URL first, then proxies.
use super::*;
pub(super) fn download_routes(source: &UpdateSource) -> Vec<String> {
    match source {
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
pub(super) fn resolve_expected_sha256(source: &UpdateSource) -> Result<String, String> {
    let checksum_routes: Vec<String> = match source {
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
        match crate::infra::network::http_get(url, 30_000) {
            Ok(body) => match parse_sha256_text(&String::from_utf8_lossy(&body)) {
                Some(v) => {
                    if i > 0 {
                        crate::infra::logging::write(
                            &format!("校验文件通过备用线路 {} 获取", i),
                            1,
                        );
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

pub(super) fn route_label(index: usize, source: &UpdateSource) -> String {
    if index == 0 {
        return match source {
            UpdateSource::GitHub { zip_url, .. } => {
                if zip_url.contains("gitee.com/") {
                    "Gitee 镜像".to_string()
                } else {
                    "GitHub 直连".to_string()
                }
            }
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
            match crate::infra::network::http_get(url, timeout_ms) {
                Ok(body) => {
                    let actual = sha256_hex(&body);
                    if actual.eq_ignore_ascii_case(&expected) {
                        crate::infra::logging::write(
                            &format!("更新包下载成功（线路：{label}）"),
                            0,
                        );
                        downloaded = Some(body);
                        break;
                    }
                    let msg =
                        format!("{label} 下载内容校验失败：期望 SHA-256 {expected}，实际 {actual}");
                    crate::infra::logging::write(&msg, 1);
                    errors.push(msg);
                }
                Err(e) => {
                    crate::infra::logging::write(&format!("{label} 下载失败：{e}"), 1);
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
