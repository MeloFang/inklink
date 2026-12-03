//! `inklink-meeting`：把一段会议邀请（文本或链接）解析出来，看看会怎么唤起客户端。
//!
//! ```powershell
//! # 只看解析结果（不启动任何东西）
//! inklink-meeting.exe .\invite.txt
//! inklink-meeting.exe "https://yunshixun.125339.com.cn/share/376285390?xlocation=PROD"
//!
//! # 真的唤起客户端 / 打开邀请页
//! inklink-meeting.exe .\invite.txt --launch
//! ```
//!
//! 这个工具是 M5.5 的探针：先用真实邀请验证「解析对不对、唤起方式对不对」，
//! 再把同一套逻辑接进设置窗和听记流程。

use inklink_meeting::{parse, Invite, Launch};

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: *mut core::ffi::c_void,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show_cmd: i32,
    ) -> isize;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn shell_open(target: &str) -> Result<(), String> {
    let op = wide("open");
    let file = wide(target);
    // SAFETY: 三个指针都指向活到调用结束的 NUL 结尾宽字符串；hwnd/参数/目录传空是合法的。
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        )
    };
    // ShellExecuteW 的返回值 > 32 才算成功（历史约定）
    if rc > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW 返回 {rc}"))
    }
}

fn show(inv: &Invite) {
    println!("客户端  : {}", inv.client.label());
    println!(
        "会议号  : {}",
        inv.meeting_no.as_deref().unwrap_or("（没抽到）")
    );
    println!(
        "主题    : {}",
        inv.subject.as_deref().unwrap_or("（没抽到）")
    );
    println!(
        "时间    : {}",
        inv.time_text.as_deref().unwrap_or("（没抽到）")
    );
    println!(
        "发起人  : {}",
        inv.organizer.as_deref().unwrap_or("（没抽到）")
    );
    println!("链接    : {}", inv.url.as_deref().unwrap_or("（没抽到）"));
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let launch = args.iter().any(|a| a == "--launch");
    args.retain(|a| a != "--launch");

    let Some(input) = args.first() else {
        eprintln!("用法：inklink-meeting.exe <邀请文本 或 文本文件> [--launch]");
        eprintln!("  举例：inklink-meeting.exe invite.txt");
        eprintln!("        inklink-meeting.exe \"https://yunshixun.125339.com.cn/share/376285390\" --launch");
        std::process::exit(2);
    };

    // 参数是文件就读文件，否则当邀请文本
    let text = match std::fs::read_to_string(input) {
        Ok(t) => t,
        Err(_) => input.clone(),
    };

    let inv = parse(&text);
    show(&inv);

    match inv.launch() {
        Some(Launch::Protocol { target, why }) => {
            println!("唤起方式: 深链 —— {why}");
            println!("目标    : {target}");
        }
        Some(Launch::Url { target, why }) => {
            println!("唤起方式: 打开邀请页 —— {why}");
            println!("目标    : {target}");
        }
        Some(Launch::Manual {
            client,
            meeting_no,
            why,
        }) => {
            println!("唤起方式: 手动入会 —— {why}");
            println!(
                "目标    : 打开「{}」，输入会议号 {meeting_no}",
                client.label()
            );
        }
        None => {
            println!("唤起方式: 无法确定（既没有会议号也没有链接）");
            std::process::exit(1);
        }
    }

    if launch {
        let target = match inv.launch() {
            Some(Launch::Protocol { target, .. }) | Some(Launch::Url { target, .. }) => target,
            Some(Launch::Manual { .. }) => {
                println!("这种邀请没有链接，--launch 没东西可开：请手动打开客户端输入会议号");
                std::process::exit(0);
            }
            None => unreachable!(),
        };
        match shell_open(&target) {
            Ok(()) => println!("已唤起：{target}"),
            Err(e) => {
                println!("唤起失败：{e}");
                std::process::exit(1);
            }
        }
    } else {
        println!("（演练模式，没有真的唤起；加 --launch 才会执行）");
    }
}
