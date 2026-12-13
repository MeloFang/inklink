//! 最小 WinHTTP 客户端：只做一件事——把一个文件从 https 拉到本地，断了能接着拉。
//!
//! 为什么不引 reqwest：voice 栈的铁律是不进重依赖（reqwest 会带进 hyper / tokio /
//! rustls，几 MB 二进制加一长串供应链），而我们要的功能只有 Range 续传 + 进度回调。
//!
//! 为什么不用 curl.exe 子进程：Win10 1803 起系统自带 curl，但不是所有机器都有
//! （LTSC 精简版、Win7 兼容机），而且子进程的进度只能靠数文件大小猜。
//! WinHTTP 是系统组件（winhttp.dll 从 Win7 就有），TLS、系统代理、重定向全归它管。
//!
//! 断点续传的坑（这里都处理了）：
//!   · 服务器忽略 Range 直接回 200 —— 必须先把 .part 删掉重来，否则会把新内容追加到
//!     旧内容后面，得到一个大小翻倍的坏文件（python 的 http.server 就是这样）。
//!   · 206 响应里没有 Content-Length —— 总大小要从 Content-Range 的 `bytes a-b/total` 里抠。
//!   · 下到一半断网 —— .part 留在原地，下次从它的长度继续。

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_CONTENT_RANGE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};

/// 单次读缓冲：256 KB。太小会让进度回调太密，太大会让内存显得可疑。
const CHUNK: usize = 256 * 1024;
/// 每个文件最多试几轮（每轮都是一次完整的「从 .part 接着拉」）。
const ATTEMPTS: u32 = 3;

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// WinHTTP 句柄。Drop 时关掉——中途 return / panic 都不会漏句柄。
struct Handle(*mut c_void);

impl Handle {
    fn get(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn last_os_error(what: &str) -> String {
    format!(
        "{what} 失败（Win32 错误 {}）",
        std::io::Error::last_os_error()
    )
}

/// 拆 URL。只支持 http / https，够用了——模型只在这两个协议上。
#[derive(Debug, PartialEq)]
pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

pub fn parse_url(u: &str) -> Result<Url, String> {
    let (secure, rest) = if let Some(r) = u.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = u.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!("地址要以 http:// 或 https:// 开头：{u}"));
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
            let port = p.parse::<u16>().map_err(|_| format!("端口不对：{p}"))?;
            (h.to_string(), port)
        }
        _ => (authority.to_string(), if secure { 443 } else { 80 }),
    };
    if host.is_empty() {
        return Err(format!("地址里没有主机名：{u}"));
    }
    Ok(Url {
        secure,
        host,
        port,
        path: path.to_string(),
    })
}

/// 下载 `url` 到 `dst`：先写 `dst.part`，校验通过才改名成 `dst`。
///
/// `expect`：已知的完整字节数（模型文件都写死在这里，下坏了当场能发现）；
/// 传 None 时退化成「按服务器报的 Content-Length 校验」。
/// `progress`：每读到一块回调一次 (已下载, 已知总量)。
pub fn download(
    url: &str,
    dst: &Path,
    expect: Option<u64>,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    let u = parse_url(url)?;
    let part = part_path(dst);
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败 {}：{e}", dir.display()))?;
    }
    let mut first = String::new();
    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        match once(&u, &part, expect, progress) {
            Ok(n) => {
                std::fs::rename(&part, dst)
                    .map_err(|e| format!("改名失败 {}：{e}", dst.display()))?;
                return Ok(n);
            }
            Err(e) => {
                if first.is_empty() {
                    first = e.clone();
                }
                last = e;
                if attempt < ATTEMPTS {
                    std::thread::sleep(std::time::Duration::from_millis(800 * attempt as u64));
                }
            }
        }
    }
    // 报第一次的原因：重试常常只是把「大小不符」变成「416 分片越界」，后者看着更玄，
    // 前者才是用户能理解的那句话。
    if first == last {
        Err(format!("{first}（试了 {ATTEMPTS} 次）"))
    } else {
        Err(format!("{first}；重试后：{last}"))
    }
}

fn part_path(dst: &Path) -> PathBuf {
    let mut s = dst.as_os_str().to_os_string();
    s.push(".part");
    PathBuf::from(s)
}

fn once(
    u: &Url,
    part: &Path,
    expect: Option<u64>,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    let mut have = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    if let Some(e) = expect {
        if have == e {
            // 上次已经下完了，只是没改名成功
            return Ok(have);
        }
        if have > e {
            // 比预期还大，说明这个 .part 是垃圾（换个模型 / 服务器换了文件）
            let _ = std::fs::remove_file(part);
            have = 0;
        }
    }

    // 先试「跟随系统代理」；老系统上 WinHttpOpen 可能不认这个 access type，退回默认。
    let agent = wide("inklink-voice");
    let mut session = unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    };
    if session.is_null() {
        session = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
    }
    if session.is_null() {
        return Err(last_os_error("WinHttpOpen"));
    }
    let session = Handle(session);
    // 15s 解析/连接、60s 收发：慢网也能过，但挂死的连接不会永远等下去。
    unsafe { WinHttpSetTimeouts(session.get(), 15000, 15000, 60000, 60000) };

    let host = wide(&u.host);
    let connect = unsafe { WinHttpConnect(session.get(), host.as_ptr(), u.port, 0) };
    if connect.is_null() {
        return Err(last_os_error("WinHttpConnect"));
    }
    let connect = Handle(connect);

    let verb = wide("GET");
    let path = wide(&u.path);
    let flags = if u.secure { WINHTTP_FLAG_SECURE } else { 0 };
    let req = unsafe {
        WinHttpOpenRequest(
            connect.get(),
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        )
    };
    if req.is_null() {
        return Err(last_os_error("WinHttpOpenRequest"));
    }
    let req = Handle(req);

    let hdr = if have > 0 {
        wide(&format!("Range: bytes={have}-"))
    } else {
        Vec::new()
    };
    let hdr_len = if hdr.is_empty() {
        0
    } else {
        (hdr.len() - 1) as u32 // 去掉结尾的 NUL，显式给长度
    };
    let ok = unsafe {
        WinHttpSendRequest(
            req.get(),
            if hdr.is_empty() {
                std::ptr::null()
            } else {
                hdr.as_ptr()
            },
            hdr_len,
            std::ptr::null(),
            0,
            0,
            0,
        )
    };
    if ok == 0 {
        return Err(last_os_error("WinHttpSendRequest"));
    }
    if unsafe { WinHttpReceiveResponse(req.get(), std::ptr::null_mut()) } == 0 {
        return Err(last_os_error("WinHttpReceiveResponse"));
    }

    let status = query_u32(req.get(), WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
    let mut total = if status == 206 {
        query_str(req.get(), WINHTTP_QUERY_CONTENT_RANGE).and_then(|s| parse_total(&s))
    } else {
        query_u32(req.get(), WINHTTP_QUERY_CONTENT_LENGTH).map(|v| v as u64)
    };
    // 总长只信两种：我们自己写死的 expect，或者服务器给的、且比已下载量大的数。
    // 实测踩到过：续传请求回来后 Content-Range 里抠出一个比 expect 小一位的数，
    // 进度条就会显示成 900%+。宁可显示"不知道总长"也不能显示错的。
    match (expect, total) {
        (Some(e), _) if total != Some(e) => total = Some(e),
        (None, Some(t)) if t < have => total = None,
        _ => {}
    }
    if total.is_none() {
        total = expect;
    }

    if status == 200 && have > 0 {
        // 服务器不认 Range：把这半截扔掉，从头下。留着会拼出坏文件。
        let _ = std::fs::remove_file(part);
        have = 0;
        progress(0, total);
    }
    if status == 416 {
        // 残留的 .part 比服务器上的文件还长（服务器换了文件 / 上次写坏了）：
        // 扔掉重来，下一轮就是干净的从头下载。
        let _ = std::fs::remove_file(part);
        return Err(format!("残留分片和服务器对不上（416），已丢弃重下"));
    }
    if status != 200 && status != 206 {
        return Err(match status {
            404 => "服务器上没有这个文件（404）—— 模型仓库改过名？".to_string(),
            0 => "没拿到 HTTP 状态码".to_string(),
            s => format!("HTTP {s}"),
        });
    }

    {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(part)
            .map_err(|e| format!("打不开 {}：{e}", part.display()))?;
        let mut buf = vec![0u8; CHUNK];
        loop {
            let mut n: u32 = 0;
            let ok = unsafe {
                WinHttpReadData(
                    req.get(),
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut n,
                )
            };
            if ok == 0 {
                return Err(last_os_error("WinHttpReadData"));
            }
            if n == 0 {
                break;
            }
            f.write_all(&buf[..n as usize])
                .map_err(|e| format!("写 {} 失败：{e}", part.display()))?;
            have += n as u64;
            progress(have, total);
        }
        f.flush().map_err(|e| format!("刷盘失败：{e}"))?;
    }

    if let Some(e) = expect {
        if have != e {
            return Err(format!("大小不符：下到 {have} 字节，应该是 {e}"));
        }
    } else if let Some(t) = total {
        if have != t {
            return Err(format!("大小不符：下到 {have} 字节，服务器说 {t}"));
        }
    }
    Ok(have)
}

fn query_u32(h: *mut c_void, level: u32) -> Option<u32> {
    let mut v: u32 = 0;
    let mut len: u32 = 4;
    let ok = unsafe {
        WinHttpQueryHeaders(
            h,
            level | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut v as *mut u32 as *mut c_void,
            &mut len,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(v)
}

fn query_str(h: *mut c_void, level: u32) -> Option<String> {
    let mut len: u32 = 0;
    // 第一次只问长度（缓冲区传空）
    unsafe {
        WinHttpQueryHeaders(
            h,
            level,
            std::ptr::null(),
            std::ptr::null_mut(),
            &mut len,
            std::ptr::null_mut(),
        )
    };
    // WinHTTP 在这种情况下返回 FALSE 且 ERROR_INSUFFICIENT_BUFFER，属正常流程
    if len < 2 {
        return None;
    }
    let mut buf = vec![0u16; (len as usize / 2) + 1];
    let ok = unsafe {
        WinHttpQueryHeaders(
            h,
            level,
            std::ptr::null(),
            buf.as_mut_ptr() as *mut c_void,
            &mut len,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    let n = (len as usize / 2).saturating_sub(1); // 去掉结尾 NUL
    String::from_utf16(buf.get(..n)?).ok()
}

/// `bytes 1024-2047/4096` → `Some(4096)`；`bytes *` / 缺失 → None。
fn parse_total(content_range: &str) -> Option<u64> {
    let tail = content_range.rsplit('/').next()?.trim();
    tail.parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 拆_https_地址() {
        let u = parse_url("https://hf-mirror.com/a/b/c.onnx").unwrap();
        assert!(u.secure);
        assert_eq!(u.host, "hf-mirror.com");
        assert_eq!(u.port, 443);
        assert_eq!(u.path, "/a/b/c.onnx");
    }

    #[test]
    fn 拆_http_地址带端口() {
        let u = parse_url("http://127.0.0.1:8765/m/tokens.txt").unwrap();
        assert!(!u.secure);
        assert_eq!(u.host, "127.0.0.1");
        assert_eq!(u.port, 8765);
        assert_eq!(u.path, "/m/tokens.txt");
    }

    #[test]
    fn 没有路径就当根() {
        assert_eq!(parse_url("https://x.com").unwrap().path, "/");
    }

    #[test]
    fn 只认_http_系列() {
        assert!(parse_url("ftp://x.com/a").is_err());
        assert!(parse_url("hf-mirror.com/a").is_err());
    }

    #[test]
    fn content_range_抠总长() {
        assert_eq!(parse_total("bytes 1024-2047/4096"), Some(4096));
        assert_eq!(parse_total("bytes 0-0/*"), None);
        assert_eq!(parse_total("乱七八糟"), None);
    }

    #[test]
    fn part_文件是原文件名加后缀() {
        let p = part_path(Path::new(r"C:\x\model.onnx"));
        assert_eq!(p, PathBuf::from(r"C:\x\model.onnx.part"));
    }
}
