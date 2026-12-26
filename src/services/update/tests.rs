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
fn proxy_list_and_route_order() {
    let proxies = DEFAULT_GITHUB_PROXIES[..2]
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    let routes = proxy_routes_for(
        "https://github.com/o/r/releases/download/v1/a.zip",
        &proxies,
    );
    assert_eq!(
        routes,
        vec![
            "https://github.com/o/r/releases/download/v1/a.zip".to_string(),
            "https://gh-proxy.com/https://github.com/o/r/releases/download/v1/a.zip".to_string(),
            "https://gh-proxy.org/https://github.com/o/r/releases/download/v1/a.zip".to_string(),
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
        sha256_url: Some("https://github.com/o/r/releases/download/v1/a.zip.sha256".to_string()),
    };
    assert_eq!(
        download_routes(&pinned),
        vec!["https://gh-proxy.org/https://github.com/o/r/releases/download/v1/a.zip".to_string()]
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
