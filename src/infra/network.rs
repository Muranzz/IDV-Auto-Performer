use crate::infra::windows::*;
use std::ffi::c_void;
#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: LPCWSTR,
        access_type: DWORD,
        proxy: LPCWSTR,
        proxy_bypass: LPCWSTR,
        flags: DWORD,
    ) -> HANDLE;
    fn WinHttpConnect(session: HANDLE, server: LPCWSTR, port: u16, reserved: DWORD) -> HANDLE;
    fn WinHttpOpenRequest(
        connect: HANDLE,
        verb: LPCWSTR,
        object_name: LPCWSTR,
        version: LPCWSTR,
        referrer: LPCWSTR,
        accept_types: *const LPCWSTR,
        flags: DWORD,
    ) -> HANDLE;
    fn WinHttpSetTimeouts(
        internet: HANDLE,
        resolve_timeout: i32,
        connect_timeout: i32,
        send_timeout: i32,
        receive_timeout: i32,
    ) -> BOOL;
    fn WinHttpSendRequest(
        request: HANDLE,
        headers: LPCWSTR,
        headers_length: DWORD,
        optional: *const c_void,
        optional_length: DWORD,
        total_length: DWORD,
        context: usize,
    ) -> BOOL;
    fn WinHttpReceiveResponse(request: HANDLE, reserved: *mut c_void) -> BOOL;
    fn WinHttpQueryHeaders(
        request: HANDLE,
        info_level: DWORD,
        name: LPCWSTR,
        buffer: *mut c_void,
        buffer_length: *mut DWORD,
        index: *mut DWORD,
    ) -> BOOL;
    fn WinHttpQueryDataAvailable(request: HANDLE, number_of_bytes: *mut DWORD) -> BOOL;
    fn WinHttpReadData(
        request: HANDLE,
        buffer: *mut c_void,
        bytes_to_read: DWORD,
        bytes_read: *mut DWORD,
    ) -> BOOL;
    fn WinHttpCloseHandle(internet: HANDLE) -> BOOL;
}

// ---------------------------------------------------------------------------
// WinHTTP helpers
// ---------------------------------------------------------------------------

pub(crate) fn parse_http_url(url: &str) -> Option<(bool, String, String)> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else {
        (false, url.strip_prefix("http://")?)
    };
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    Some((secure, host.to_string(), path.to_string()))
}

/// Resolve an HTTP `Location` header against the request URL that produced it.
pub(crate) fn resolve_redirect_url(current: &str, location: &str) -> Option<String> {
    let location = location.trim();
    if location.is_empty() {
        return None;
    }
    if location.starts_with("http://") || location.starts_with("https://") {
        return Some(location.to_string());
    }
    let scheme = if current.starts_with("https://") {
        "https"
    } else {
        "http"
    };
    if let Some(rest) = location.strip_prefix("//") {
        return Some(format!("{scheme}://{rest}"));
    }
    let rest = current
        .strip_prefix("https://")
        .or_else(|| current.strip_prefix("http://"))?;
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    if location.starts_with('/') {
        return Some(format!("{scheme}://{host}{location}"));
    }
    let path = &rest[host.len()..];
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    Some(format!("{scheme}://{host}{dir}{location}"))
}

/// Query a single response header (e.g. `Location`) as text.
unsafe fn query_response_header(request: HANDLE, name: &str) -> Option<String> {
    const WINHTTP_QUERY_CUSTOM: DWORD = 0xFFFF;
    let name_w = to_wide(name);
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * std::mem::size_of::<u16>()) as DWORD;
    let ok = WinHttpQueryHeaders(
        request,
        WINHTTP_QUERY_CUSTOM,
        name_w.as_ptr(),
        buf.as_mut_ptr() as *mut c_void,
        &mut len,
        std::ptr::null_mut(),
    );
    if ok == 0 {
        return None;
    }
    let units = (len as usize / std::mem::size_of::<u16>()).min(buf.len());
    let text = String::from_utf16_lossy(&buf[..units]);
    Some(text.trim_matches('\0').trim().to_string())
}

/// Perform one HTTP(S) GET hop. Returns `(status, location, body)`; the body
/// is only read for `200 OK` responses.
unsafe fn http_get_once(
    url: &str,
    timeout_ms: i32,
) -> Result<(u32, Option<String>, Vec<u8>), String> {
    const WINHTTP_QUERY_STATUS_CODE: DWORD = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: DWORD = 0x2000_0000;

    let (secure, host, path) = parse_http_url(url).ok_or_else(|| format!("网址格式无效：{url}"))?;
    let agent = to_wide("IdentityVAssistant/1.1");
    let session = WinHttpOpen(
        agent.as_ptr(),
        4, /* WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY */
        std::ptr::null(),
        std::ptr::null(),
        0,
    );
    let session = if session.is_null() {
        WinHttpOpen(
            agent.as_ptr(),
            0, /* WINHTTP_ACCESS_TYPE_DEFAULT_PROXY */
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    } else {
        session
    };
    if session.is_null() {
        return Err("初始化网络会话失败".into());
    }
    let result = (|| -> Result<(u32, Option<String>, Vec<u8>), String> {
        WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);
        let host_w = to_wide(&host);
        let port = if secure { 443 } else { 80 };
        let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if connect.is_null() {
            return Err("连接更新服务器失败".into());
        }
        let verb_w = to_wide("GET");
        let path_w = to_wide(&path);
        let flags = if secure { 0x0080_0000 } else { 0 };
        let request = WinHttpOpenRequest(
            connect,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        );
        if request.is_null() {
            WinHttpCloseHandle(connect);
            return Err("创建下载请求失败".into());
        }
        let out = (|| -> Result<(u32, Option<String>, Vec<u8>), String> {
            if WinHttpSendRequest(request, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0 {
                return Err("发送下载请求失败".into());
            }
            if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
                return Err("接收服务器响应失败".into());
            }
            // HTTP status code
            let mut status: u32 = 0;
            let mut len = std::mem::size_of::<u32>() as u32;
            let ok = WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut status as *mut u32 as *mut c_void,
                &mut len,
                std::ptr::null_mut(),
            );
            if ok == 0 {
                status = 200;
            }
            if status != 200 {
                let location = query_response_header(request, "Location");
                return Ok((status, location, Vec::new()));
            }
            let mut body = Vec::new();
            loop {
                let mut available: u32 = 0;
                if WinHttpQueryDataAvailable(request, &mut available) == 0 {
                    return Err("读取下载数据失败".into());
                }
                if available == 0 {
                    break;
                }
                let mut buf = vec![0u8; available.min(64 * 1024) as usize];
                let mut read: u32 = 0;
                if WinHttpReadData(
                    request,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut read,
                ) == 0
                {
                    return Err("读取响应内容失败".into());
                }
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&buf[..read as usize]);
            }
            Ok((status, None, body))
        })();
        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connect);
        out
    })();
    WinHttpCloseHandle(session);
    result
}

/// Blocking HTTP(S) GET implemented with WinHTTP. Returns the body bytes;
/// redirects (301/302/303/307/308) are followed up to 5 times and non-200
/// responses are reported as errors.
pub fn http_get(url: &str, timeout_ms: i32) -> Result<Vec<u8>, String> {
    let mut current = url.to_string();
    for _hop in 0..6 {
        let (status, location, body) = unsafe { http_get_once(&current, timeout_ms) }?;
        if status == 200 {
            return Ok(body);
        }
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(next) = location
                .as_deref()
                .and_then(|loc| resolve_redirect_url(&current, loc))
            {
                current = next;
                continue;
            }
            return Err(format!("重定向缺少有效地址（状态码 {status}）"));
        }
        return Err(format!("服务器返回状态码 {status}"));
    }
    Err("重定向次数过多".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_parsing() {
        assert_eq!(
            parse_http_url("https://github.com/a/b.txt"),
            Some((true, "github.com".into(), "/a/b.txt".into()))
        );
        assert_eq!(
            parse_http_url("http://example.com"),
            Some((false, "example.com".into(), "/".into()))
        );
        assert_eq!(parse_http_url("ftp://x"), None);
    }

    #[test]
    fn redirect_location_resolution() {
        // Absolute URL is kept as-is.
        assert_eq!(
            resolve_redirect_url(
                "https://github.com/o/r/releases/download/v1/a.zip",
                "https://objects.githubusercontent.com/x/y?sig=1"
            ),
            Some("https://objects.githubusercontent.com/x/y?sig=1".into())
        );
        // Scheme-relative and root-relative paths reuse the original scheme/host.
        assert_eq!(
            resolve_redirect_url("https://github.com/a/b", "//cdn.example.com/c"),
            Some("https://cdn.example.com/c".into())
        );
        assert_eq!(
            resolve_redirect_url("https://github.com/a/b", "/new/path"),
            Some("https://github.com/new/path".into())
        );
        // Relative path resolves against the current directory.
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b/c.zip", "d.zip"),
            Some("https://example.com/a/b/d.zip".into())
        );
        assert_eq!(resolve_redirect_url("https://example.com/a", ""), None);
    }
}
