//! Windows 平台能力：全局光标、点击音效、前台归属判定、WinHTTP 下载、打开外部链接。

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    type Handle = *mut c_void;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn GetForegroundWindow() -> Handle;
        fn GetWindowThreadProcessId(hwnd: Handle, lpdw_process_id: *mut u32) -> u32;
        fn ShowWindow(hwnd: Handle, n_cmd: i32) -> i32;
    }

    /// 自定义标题栏的最小化按钮：用原生 hwnd 调 ShowWindow(SW_MINIMIZE)。
    pub fn minimize_window(hwnd: isize) {
        const SW_MINIMIZE: i32 = 6;
        if hwnd != 0 {
            unsafe {
                ShowWindow(hwnd as Handle, SW_MINIMIZE);
            }
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(psz_sound: *const u16, hmod: Handle, fdw_sound: u32) -> i32;
    }

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            psz_agent: *const u16,
            dw_access_type: u32,
            psz_proxy: *const u16,
            psz_proxy_bypass: *const u16,
            dw_flags: u32,
        ) -> Handle;
        fn WinHttpConnect(
            h_session: Handle,
            psz_server_name: *const u16,
            n_server_port: u16,
            dw_reserved: u32,
        ) -> Handle;
        fn WinHttpOpenRequest(
            h_connect: Handle,
            psz_verb: *const u16,
            psz_object_name: *const u16,
            psz_version: *const u16,
            psz_referrer: *const u16,
            ppwsz_accept_types: *const *const u16,
            dw_flags: u32,
        ) -> Handle;
        fn WinHttpSetTimeouts(
            h_internet: Handle,
            n_resolve_timeout: i32,
            n_connect_timeout: i32,
            n_send_timeout: i32,
            n_receive_timeout: i32,
        ) -> i32;
        fn WinHttpSendRequest(
            h_request: Handle,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            lp_optional: *mut c_void,
            dw_optional_length: u32,
            dw_total_length: u32,
            dw_context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(h_request: Handle, lp_reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            h_request: Handle,
            dw_info_level: u32,
            pwsz_name: *const u16,
            lp_buffer: *mut c_void,
            lpdw_buffer_length: *mut u32,
            lpdw_index: *mut u32,
        ) -> i32;
        fn WinHttpQueryDataAvailable(h_request: Handle, lpdw_bytes_available: *mut u32) -> i32;
        fn WinHttpReadData(
            h_request: Handle,
            lp_buffer: *mut c_void,
            dw_bytes_to_read: u32,
            lpdw_bytes_read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(h_internet: Handle) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn cursor_position() -> Option<(i32, i32)> {
        let mut p = Point { x: 0, y: 0 };
        let ok = unsafe { GetCursorPos(&mut p) };
        (ok != 0).then_some((p.x, p.y))
    }

    pub fn foreground_is_self() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            pid == GetCurrentProcessId()
        }
    }

    pub fn play_sound(path: &Path) {
        const SND_ASYNC: u32 = 0x0001;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_FILENAME: u32 = 0x0002_0000;
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            PlaySoundW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }

    struct UrlParts {
        secure: bool,
        host: String,
        port: u16,
        path: String,
    }

    fn parse_url(url: &str) -> Result<UrlParts, String> {
        let url = url.trim();
        let (scheme, rest) = url
            .split_once("://")
            .ok_or_else(|| "无效 URL".to_string())?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "http" => false,
            "https" => true,
            _ => return Err("只支持 HTTP / HTTPS URL".into()),
        };
        let (authority, path) = match rest.find(['/', '?', '#']) {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        if authority.is_empty() {
            return Err("URL 缺少主机名".into());
        }
        let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
            let end = stripped
                .find(']')
                .ok_or_else(|| "无效的 IPv6 主机".to_string())?;
            let host = &stripped[..end];
            let after = &stripped[end + 1..];
            let port = after
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(if secure { 443 } else { 80 });
            (host.to_string(), port)
        } else if let Some((h, p)) = authority.rsplit_once(':') {
            if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() {
                (
                    h.to_string(),
                    p.parse::<u16>().map_err(|_| "无效端口".to_string())?,
                )
            } else {
                (authority.to_string(), if secure { 443 } else { 80 })
            }
        } else {
            (authority.to_string(), if secure { 443 } else { 80 })
        };
        let mut path = path.to_string();
        if let Some(hash) = path.find('#') {
            path.truncate(hash);
        }
        if path.is_empty() {
            path.push('/');
        }
        Ok(UrlParts {
            secure,
            host,
            port,
            path,
        })
    }

    fn resolve_redirect(base: &str, location: &str) -> String {
        let loc = location.trim();
        if loc.starts_with("http://") || loc.starts_with("https://") {
            return loc.to_string();
        }
        if let Ok(parts) = parse_url(base) {
            let scheme = if parts.secure { "https" } else { "http" };
            if loc.starts_with('/') {
                return format!("{scheme}://{}:{}{}", parts.host, parts.port, loc);
            }
            let dir = match parts.path.rfind('/') {
                Some(i) => &parts.path[..=i],
                None => "/",
            };
            return format!("{scheme}://{}:{}{dir}{loc}", parts.host, parts.port);
        }
        loc.to_string()
    }

    fn http_get_once(url: &str) -> Result<(u16, Vec<u8>, Option<String>), String> {
        let parts = parse_url(url)?;
        let agent = wide("oc-pet/0.1");
        let session =
            unsafe { WinHttpOpen(agent.as_ptr(), 0, std::ptr::null(), std::ptr::null(), 0) };
        if session.is_null() {
            return Err(format!(
                "WinHttpOpen 失败: {}",
                std::io::Error::last_os_error()
            ));
        }
        unsafe {
            WinHttpSetTimeouts(session, 5000, 8000, 8000, 12000);
        }
        let host = wide(&parts.host);
        let connect = unsafe { WinHttpConnect(session, host.as_ptr(), parts.port, 0) };
        if connect.is_null() {
            let err = std::io::Error::last_os_error();
            unsafe { WinHttpCloseHandle(session) };
            return Err(format!("WinHttpConnect 失败: {err}"));
        }
        let verb = wide("GET");
        let path = wide(&parts.path);
        let flags = if parts.secure { 0x0080_0000 } else { 0 };
        let request = unsafe {
            WinHttpOpenRequest(
                connect,
                verb.as_ptr(),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                flags,
            )
        };
        if request.is_null() {
            let err = std::io::Error::last_os_error();
            unsafe {
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
            }
            return Err(format!("WinHttpOpenRequest 失败: {err}"));
        }
        let headers = wide("Accept: */*\r\n");
        let sent = unsafe {
            WinHttpSendRequest(
                request,
                headers.as_ptr(),
                u32::MAX,
                std::ptr::null_mut(),
                0,
                0,
                0,
            )
        };
        if sent == 0 {
            let err = std::io::Error::last_os_error();
            unsafe {
                WinHttpCloseHandle(request);
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
            }
            return Err(format!("WinHttpSendRequest 失败: {err}"));
        }
        let received = unsafe { WinHttpReceiveResponse(request, std::ptr::null_mut()) };
        if received == 0 {
            let err = std::io::Error::last_os_error();
            unsafe {
                WinHttpCloseHandle(request);
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
            }
            return Err(format!("WinHttpReceiveResponse 失败: {err}"));
        }
        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let ok_status = unsafe {
            WinHttpQueryHeaders(
                request,
                0x2000_0000 | 19,
                std::ptr::null(),
                (&mut status as *mut u32).cast(),
                &mut status_len,
                std::ptr::null_mut(),
            )
        };
        if ok_status == 0 {
            status = 200;
        }
        let mut location = None;
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let mut buf = vec![0u16; 2048];
            let mut len = (buf.len() * 2) as u32;
            let ok = unsafe {
                WinHttpQueryHeaders(
                    request,
                    33,
                    std::ptr::null(),
                    buf.as_mut_ptr().cast(),
                    &mut len,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 {
                let mut chars = (len as usize / 2).min(buf.len());
                while chars > 0 && buf[chars - 1] == 0 {
                    chars -= 1;
                }
                location = Some(String::from_utf16_lossy(&buf[..chars]));
            }
        }
        let mut body = Vec::new();
        if !matches!(status, 300..=399) {
            loop {
                let mut avail = 0u32;
                if unsafe { WinHttpQueryDataAvailable(request, &mut avail) } == 0 {
                    break;
                }
                if avail == 0 {
                    break;
                }
                let take = avail.min(64 * 1024);
                let mut chunk = vec![0u8; take as usize];
                let mut read = 0u32;
                if unsafe { WinHttpReadData(request, chunk.as_mut_ptr().cast(), take, &mut read) }
                    == 0
                {
                    break;
                }
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..read as usize]);
                if body.len() > 32 * 1024 * 1024 {
                    break;
                }
            }
        }
        unsafe {
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
        }
        Ok((status as u16, body, location))
    }

    pub fn http_get(url: &str) -> Result<Vec<u8>, String> {
        let mut current = url.trim().to_string();
        for _ in 0..5 {
            let (status, body, location) = http_get_once(&current)?;
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if let Some(loc) = location {
                    current = resolve_redirect(&current, &loc);
                    continue;
                }
                return Err(format!("HTTP {status} 缺少跳转地址"));
            }
            if !(200..300).contains(&status) {
                return Err(format!("HTTP {status}"));
            }
            return Ok(body);
        }
        Err("重定向次数过多".into())
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::path::Path;

    pub fn cursor_position() -> Option<(i32, i32)> {
        None
    }
    pub fn foreground_is_self() -> bool {
        false
    }
    pub fn play_sound(_path: &Path) {}
    pub fn minimize_window(_hwnd: isize) {}
    pub fn http_get(_url: &str) -> Result<Vec<u8>, String> {
        Err("仅支持 Windows 平台网络下载".into())
    }
}

pub use imp::{cursor_position, foreground_is_self, http_get, minimize_window, play_sound};
