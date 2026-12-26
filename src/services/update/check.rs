use super::*;
pub fn mark_checked(ini_path: &Path) {
    let _ = crate::services::preferences::save_changes(ini_path, |ini| {
        ini.set("update", "last", &today_mmdd())
    });
}

/// 启动时由调用方判断检查周期。手动检查直接使用当前选中的内置线路。
pub fn check_in_background(mirror: i32, tx: Sender<UpdateEvent>) {
    std::thread::spawn(move || {
        let mirror = normalize_mirror(mirror);
        match mirror {
            MIRROR_GITEE => check_gitee_release(&tx),
            MIRROR_PROXY_BASE.. => check_proxy_release(mirror, &tx),
            _ => check_github_release(mirror, &tx),
        }
    });
}

/// Check the public GitHub repository's latest release.
pub(super) fn check_github_release(mirror: i32, tx: &Sender<UpdateEvent>) {
    crate::infra::logging::write("正在从 GitHub Releases 检查更新", 0);
    let body = match crate::infra::network::http_get(GITHUB_LATEST_RELEASE_API, 15_000) {
        Ok(b) => b,
        Err(e) => {
            if e.contains("404") {
                // The repository exists but no release has been published yet.
                crate::infra::logging::write("GitHub 仓库尚未发布任何 Release，跳过更新检查", 0);
                let _ = tx.send(UpdateEvent::UpToDate);
            } else {
                crate::infra::logging::write(&format!("GitHub Releases 请求失败：{e}"), 1);
                let _ = tx.send(UpdateEvent::Failed);
            }
            return;
        }
    };
    let text = String::from_utf8_lossy(&body);
    let Some(release) = parse_github_release(&text) else {
        crate::infra::logging::write("GitHub Releases 响应无法解析或缺少更新包附件", 1);
        let _ = tx.send(UpdateEvent::Failed);
        return;
    };
    crate::infra::logging::write(&format!("GitHub Releases 最新版本={}", release.version), 1);
    if !is_newer(&release.version, meta::VERSION) {
        let _ = tx.send(UpdateEvent::UpToDate);
        return;
    }
    let proxies: Vec<String> = if mirror == MIRROR_GITHUB {
        // Pinned GitHub direct: never fall back to proxy routes.
        Vec::new()
    } else {
        DEFAULT_GITHUB_PROXIES
            .iter()
            .map(|s| s.to_string())
            .collect()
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

pub(super) fn check_gitee_release(tx: &Sender<UpdateEvent>) {
    crate::infra::logging::write("正在从 Gitee 镜像检查更新", 0);
    let body = match crate::infra::network::http_get(GITEE_LATEST_RELEASE_API, 15_000) {
        Ok(b) => b,
        Err(e) => {
            if e.contains("404") {
                crate::infra::logging::write("Gitee 镜像尚未发布 Release，跳过更新检查", 0);
                let _ = tx.send(UpdateEvent::UpToDate);
            } else {
                crate::infra::logging::write(&format!("Gitee 镜像请求失败：{e}"), 1);
                let _ = tx.send(UpdateEvent::Failed);
            }
            return;
        }
    };
    let text = String::from_utf8_lossy(&body);
    // Gitee API v5 shares tag_name / assets[].name / browser_download_url.
    let Some(release) = parse_github_release(&text) else {
        crate::infra::logging::write("Gitee 发行信息无法解析或缺少更新包附件", 1);
        let _ = tx.send(UpdateEvent::Failed);
        return;
    };
    crate::infra::logging::write(&format!("Gitee 镜像最新版本={}", release.version), 1);
    if !is_newer(&release.version, meta::VERSION) {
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

pub(super) fn check_proxy_release(mirror: i32, tx: &Sender<UpdateEvent>) {
    let idx = (mirror - MIRROR_PROXY_BASE) as usize;
    if idx >= DEFAULT_GITHUB_PROXIES.len() {
        crate::infra::logging::write(&format!("未知代理镜像编号 {mirror}"), 1);
        let _ = tx.send(UpdateEvent::Failed);
        return;
    }
    let proxy = DEFAULT_GITHUB_PROXIES[idx];
    let proxied_api = format!("{proxy}{GITHUB_LATEST_RELEASE_API}");
    crate::infra::logging::write(&format!("正在通过指定代理镜像检查更新：{proxy}"), 0);
    let body = match crate::infra::network::http_get(&proxied_api, 12_000) {
        Ok(b) => Some(b),
        Err(e) => {
            crate::infra::logging::write(
                &format!("代理 API 请求失败（{e}），尝试直连 GitHub API 获取版本元数据"),
                1,
            );
            match crate::infra::network::http_get(GITHUB_LATEST_RELEASE_API, 15_000) {
                Ok(b) => Some(b),
                Err(e2) => {
                    if e2.contains("404") {
                        let _ = tx.send(UpdateEvent::UpToDate);
                    } else {
                        crate::infra::logging::write(&format!("GitHub API 请求失败：{e2}"), 1);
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
        crate::infra::logging::write("GitHub Releases 响应无法解析或缺少更新包附件", 1);
        let _ = tx.send(UpdateEvent::Failed);
        return;
    };
    crate::infra::logging::write(
        &format!("指定代理镜像检查完成，最新版本={}", release.version),
        1,
    );
    if !is_newer(&release.version, meta::VERSION) {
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
