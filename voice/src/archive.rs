//! 转写产物的 Obsidian 归档（`--archive`）：与 `tools/asr-sensevoice.py` 的模板
//! 逐字段对齐——设置窗（`poll_asr_status`）与 `meeting-record.ps1` 都按
//! `阶段|ISO时间戳` 的状态文件协议在轮询，换实现不换协议。
//!
//! 状态文件一行一条，设置窗只读最后一条：
//!   加载模型|2026-12-02T14:30:01
//!   推理中（1800 秒音频）|…
//!   完成|C:\Notes\会议记录\2026-12-01-新入网.md   ← 终态，带真实落点
//!   失败：原因|…                                  ← 终态

use crate::engine::Segment;
use std::io::Write;
use std::path::{Path, PathBuf};

/// 写一行状态。status 文件每次转写从头写（截断），防上一次的终态串台。
pub fn stage(status: Option<&Path>, text: &str) {
    let Some(p) = status else { return };
    if let Ok(mut f) = std::fs::File::create(p) {
        let now = chrono_now();
        let _ = writeln!(f, "{text}|{now}");
    }
}

/// 失败也走状态文件：设置窗停在"推理中"永远不动是最坏的体验。
pub fn stage_fail(status: Option<&Path>, why: &str) {
    let Some(p) = status else { return };
    // 追加而不是截断：保留已写的阶段行，最后一条才是失败
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(p)
    {
        let _ = writeln!(f, "失败：{why}|{}", chrono_now());
    }
}

/// 无依赖的本地时间戳（ISO，与 Python 版 time.strftime %Y-%m-%dT%H:%M:%S 对齐）。
fn chrono_now() -> String {
    // 不引 chrono：从 FILETIME 转。116444736000000000 = 1601→1970 的 100ns 差。
    unsafe {
        extern "system" {
            fn GetLocalTime(lpsystime: *mut u16);
        }
        #[repr(C)]
        struct ST {
            y: u16,
            mo: u16,
            dow: u16,
            d: u16,
            h: u16,
            mi: u16,
            s: u16,
            ms: u16,
        }
        let mut st = ST {
            y: 0,
            mo: 0,
            dow: 0,
            d: 0,
            h: 0,
            mi: 0,
            s: 0,
            ms: 0,
        };
        GetLocalTime(&mut st as *mut ST as *mut u16);
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            st.y, st.mo, st.d, st.h, st.mi, st.s
        )
    }
}

/// 本地日期（文件名用）：取 wav 的修改时间，与 Python 版一致。
fn date_of(p: &Path) -> String {
    let t = std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() + 8 * 3600) // UTC+8，无 chrono 的最简本地化
        .unwrap_or(0);
    let days = t / 86400;
    let (y, m, d) = civil_from_days(days as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 开始时间（"YYYY-MM-DD HH:MM"）：同样取 wav 修改时间。
fn started_of(p: &Path) -> String {
    // 优先创建时间：录音文件在录制期间一直被写，modified 是**结束**时刻；
    // created 才是"按下开始录"的那一刻（2026-12-03 纪要里「开始：09:36」
    // 而实际 08:56 开始录的，就是这个坑）。
    let t = std::fs::metadata(p)
        .and_then(|m| m.created().or_else(|_| m.modified()))
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() + 8 * 3600)
        .unwrap_or(0);
    let days = (t / 86400) as i64;
    let sec = t % 86400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        sec / 3600,
        sec % 3600 / 60
    )
}

/// 天数→年月日（Howard Hinnant 的 civil_from_days，标准算法）。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 笔记目录：--notes 优先，其次注册表 NotesDir，最后空（落录音旁边）。
fn notes_root(override_notes: &str) -> String {
    if !override_notes.trim().is_empty() {
        return override_notes.trim().to_string();
    }
    // 注册表读会议归档目录：先 MeetingDir（专用），再 NotesDir（笔记目录=词库导入源）。
    // 2026-12-02 教训：以前只有 NotesDir，用户改会议归档位置会把词库导入源一起改掉。
    unsafe {
        use std::os::raw::c_void;
        extern "system" {
            fn RegGetValueW(
                hkey: *mut c_void,
                lpsubkey: *const u16,
                lpvalue: *const u16,
                dwflags: u32,
                pdwtype: *mut u32,
                pdata: *mut c_void,
                pcbdata: *mut u32,
            ) -> i32;
        }
        let sub: Vec<u16> = "Software\\inklink\\Config"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        for name in ["MeetingDir", "NotesDir"] {
            let val: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            let mut buf = [0u16; 512];
            let mut len = (buf.len() * 2) as u32;
            let rc = RegGetValueW(
                0x8000_0001 as *mut c_void, // HKEY_CURRENT_USER
                sub.as_ptr(),
                val.as_ptr(),
                0x0000_0002, // RRF_RT_REG_SZ
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut c_void,
                &mut len,
            );
            if rc == 0 {
                let chars = (len as usize / 2).saturating_sub(1);
                let s = String::from_utf16_lossy(&buf[..chars]);
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
        }
    }
    String::new()
}

/// 归档路径：<笔记>/会议记录/YYYY-MM-DD-主题.md；无笔记目录落录音旁。
fn archive_target(wav: &Path, title: &str, notes: &str) -> PathBuf {
    let base = if notes.is_empty() {
        wav.parent().unwrap_or(Path::new(".")).to_path_buf()
    } else {
        PathBuf::from(notes)
    };
    let folder = base.join("会议记录");
    let _ = std::fs::create_dir_all(&folder);
    let date = date_of(wav);
    let stem = if title.trim().is_empty() {
        wav.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        title.trim().to_string()
    };
    let mut safe: String = stem
        .chars()
        .filter(|c| !"\\/:*?\"<>|".contains(*c))
        .collect();
    safe = safe.trim().to_string();
    if safe.is_empty() {
        safe = "会议".into();
    }
    if safe.to_lowercase().starts_with("rec-") {
        safe = format!("会议-{safe}");
    }
    folder.join(format!("{date}-{safe}.md"))
}

/// 渲染 Markdown（与 Python 版 render_markdown 同构）。
fn render_markdown(title: &str, wav: &Path, client: &str, dur: f64, segs: &[Segment]) -> String {
    let started = started_of(wav);
    let hh = dur as u64 / 3600;
    let mm = (dur as u64 % 3600) / 60;
    let ss = dur as u64 % 60;
    let length = if hh > 0 {
        format!("{hh}:{mm:02}:{ss:02}")
    } else {
        format!("{mm}:{ss:02}")
    };
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str("type: meeting\n");
    out.push_str(&format!("date: {}\n", &started[..10]));
    out.push_str(&format!("title: \"{}\"\n", title.replace('"', "'")));
    out.push_str(&format!("duration: {length}\n"));
    out.push_str(&format!("client: \"{}\"\n", client.replace('"', "'")));
    out.push_str("source: inklink 本地转写（SenseVoice，未联网）\n");
    out.push_str("tags: [会议记录]\n");
    out.push_str("---\n\n");
    out.push_str(&format!("# {title}\n\n"));
    out.push_str(&format!("- 开始：{started}\n"));
    out.push_str(&format!("- 时长：{length}\n"));
    out.push_str(&format!(
        "- 录音：`{}`\n",
        wav.file_name().unwrap_or_default().to_string_lossy()
    ));
    out.push_str("- 转写：SenseVoiceSmall（本地）\n\n");
    out.push_str("## 逐句转写\n\n");
    let mut plain = String::new();
    for s in segs {
        let m = (s.start as u64) / 60;
        let sec = s.start as f64 - (m as f64) * 60.0;
        out.push_str(&format!("[{m}:{sec:05.2}] {}\n", s.text));
        plain.push_str(&s.text);
    }
    out.push_str("\n## 纯文本\n\n");
    out.push_str(&plain);
    out.push('\n');
    out
}

/// 归档并返回落点。title 空时用归档文件名（与 Python 版一致）。
pub fn archive(
    wav: &Path,
    title: &str,
    client: &str,
    notes_override: &str,
    dur: f64,
    segs: &[Segment],
) -> Result<PathBuf, String> {
    let md = {
        let t_probe = if title.trim().is_empty() {
            wav.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            title.to_string()
        };
        // 先渲染一次拿标题（target 的文件名部分可能补了日期前缀）
        let notes = notes_root(notes_override);
        let target = archive_target(wav, title, &notes);
        let t = if title.trim().is_empty() {
            target
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            title.to_string()
        };
        let _ = t_probe;
        (target, render_markdown(&t, wav, client, dur, segs))
    };
    let (target, md) = md;
    match std::fs::write(&target, &md) {
        Ok(()) => Ok(target),
        Err(first_err) => {
            // 降级：笔记目录写不进（公司安全驱动把未签名新 exe 挡在受保护盘外——
            // 2026-12-02 实测本机 E: 盘 difile 过滤器，python 在白名单而本 exe 不在），
            // 就落到录音旁边，别让用户丢了转写稿。
            let fallback = wav.with_extension("md");
            std::fs::write(&fallback, &md)
                .map_err(|_| format!("写入 {} 失败：{first_err}", target.display()))?;
            Ok(fallback)
        }
    }
}
