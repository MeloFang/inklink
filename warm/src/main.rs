//! 开机预热器：登录时把输入法引擎在后台热好，然后立刻退出。
//!
//! **为什么需要这个 exe**：`rime-server.exe` 是 console 子系统，直接挂到
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 上，登录时系统会给它开一个终端
//! 窗口并常驻——2026-12-01 实测：引擎父进程是 explorer，同一秒冒出 `conhost.exe` +
//! `WindowsTerminal.exe`，用户桌面上多一个 PowerShell 样子的黑窗。
//!
//! **做法**：本程序编成 GUI 子系统（下面的 `windows_subsystem`），自己不出窗口；用
//! `CREATE_NO_WINDOW` 拉起引擎后立刻退出。这条拉起路径和 TSF DLL 第一次打字时的
//! 做法完全一致（`tsf\src\ipc.rs`），已经在真机上跑了几个月，稳。
//!
//! **为什么不改引擎的子系统**：改成 `/SUBSYSTEM:WINDOWS` 会让 `rime-server.exe --selftest`
//! 在 PowerShell 里不再被等待、输出也会丢，CI 和手工验证全受影响。
//!
//! **为什么不走计划任务**：实测过——任务拉起的引擎会以 `0xC000013A`
//! （STATUS_CONTROL_C_EXIT，控制台被回收）退出，跑十几分钟就没了。见 PLAN.md 那一节。
//!
//! 行为约定：
//! - 引擎已经在跑（管道连得上）→ 什么都不做，直接退出。绝不能起第二个引擎。
//! - 引擎不在 → 拉起来，把一行诊断写进 `%LOCALAPPDATA%\inklink\warm.log`，退出。
//! - 任何一步失败都静默退出：预热失败只代表"首次打字慢几秒"，不是错误。
#![windows_subsystem = "windows"]

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

/// 引擎的命名管道（与 `tsf\src\ipc.rs`、`rime-server.cc` 保持一致）。
const PIPE: &str = r"\\.\pipe\inklink-engine";
/// 注册表里的引擎路径（安装器写，DLL 也读这里）。
const ENGINE_KEY: &str = r"SOFTWARE\inklink";
/// 注册表没写时用默认安装位置。
const FALLBACK_ENGINE: &str = r"C:\inklink-engine\rime-server.exe";
/// 不弹控制台窗口（值同 Win32 `CREATE_NO_WINDOW`）。
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    OsString::from(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// 管道连得上 = 引擎活着。连不上就当作没起。
///
/// 直接按路径打开命名管道（`std::fs` 能打开管道），不引入整套客户端：
/// 这里只关心"有没有人在听"，读完立刻关掉，不打扰引擎。
fn engine_alive() -> bool {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(PIPE)
        .is_ok()
}

fn engine_path() -> PathBuf {
    unsafe {
        let sub = wide(ENGINE_KEY);
        let val = wide("EnginePath");
        let mut buf = [0u16; 512];
        let mut len = (buf.len() * 2) as u32;
        let rc = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut len,
        );
        if rc == 0 {
            let chars = (len as usize / 2).saturating_sub(1);
            let s = OsString::from_wide(&buf[..chars])
                .to_string_lossy()
                .into_owned();
            if !s.is_empty() && PathBuf::from(&s).exists() {
                return PathBuf::from(s);
            }
        }
    }
    PathBuf::from(FALLBACK_ENGINE)
}

/// 一行诊断，方便事后确认"到底预热成没成"。失败就算了，不重试。
fn log(msg: &str) {
    let dir = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    if let Some(mut p) = dir {
        p.push("inklink");
        let _ = std::fs::create_dir_all(&p);
        p.push("warm.log");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
        {
            use std::io::Write;
            let _ = writeln!(f, "{msg}");
        }
    }
}

fn main() {
    if engine_alive() {
        return; // 已经在跑，别起第二个
    }

    let exe = engine_path();
    if !exe.exists() {
        log(&format!("skip: 找不到引擎 {}", exe.display()));
        return;
    }

    let ok = Command::new(&exe)
        .current_dir(exe.parent().unwrap_or(std::path::Path::new("C:\\")))
        .creation_flags(CREATE_NO_WINDOW)
        // 三个标准流都丢到 NUL：不继承预热器的句柄。否则引擎的 stdout 会挂在
        // 拉起它的进程上——父进程一退出/被清理，引擎就跟着收到控制台关闭事件
        // （实测就是 0xC000013A）。
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();

    log(&format!(
        "warm: {} -> {}",
        if ok { "spawned" } else { "failed" },
        exe.display()
    ));
}
