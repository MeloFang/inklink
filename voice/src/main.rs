//! inklink-voice.exe —— 本地语音转写（ADR-0011）。
//!
//! 定位：**重活在独立进程**（铁律一）。TSF DLL/设置窗/浮条按需拉起本 exe，
//! 通过 stdout（子进程）或命名管道拿结果。本进程挂掉时拼音输入完全不受影响。
//!
//! 用法：
//!   inklink-voice.exe transcribe <wav> [--model-dir D:\models\sherpa\sensevoice]
//!                                [--threads N] [--json]
//!   inklink-voice.exe fetch-model <dictation|meeting|all> [--dest 目录] [--mirror 镜像]
//!   inklink-voice.exe check-model [--dest 目录]
//!   inklink-voice.exe --version
//!
//! transcribe 输出（人类可读）：
//!   [00:00.00] 第一句……
//!   [00:12.34] 第二句……
//!   -- 统计: 音频 30.0 分钟 / 转写 62s / RTF 0.034 / 217 段
//! --json 输出与 tools/probe-asr-sherpa.py 同构（compare-asr.py 可直接吃）。

mod archive;
mod audio;
mod engine;
mod ffi;
mod mic;
mod models;
mod net;
mod stream;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn fmt_ts(sec: f64) -> String {
    let m = (sec / 60.0) as u64;
    let s = sec - m as f64 * 60.0;
    format!("{m:02}:{s:05.2}")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("--version") => {
            println!("inklink-voice {VERSION}");
        }
        Some("fetch-model") => {
            // 模型下载器（设置窗「语音」页 / 安装器调用）：
            //   inklink-voice.exe fetch-model meeting [--dest D] [--mirror URL]
            // 退出码 3 = 有档位没下成（设置窗按状态文件显示原因）。
            let mut key: Option<String> = None;
            let mut dest = models::dest_root();
            let mut mirror: Option<String> = None;
            let mut status: Option<PathBuf> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--dest" if i + 1 < args.len() => {
                        dest = PathBuf::from(&args[i + 1]);
                        i += 2;
                    }
                    "--mirror" if i + 1 < args.len() => {
                        mirror = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--status" if i + 1 < args.len() => {
                        status = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    s if !s.starts_with("--") && key.is_none() => {
                        key = Some(s.to_string());
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let keys: Vec<&str> = match key.as_deref() {
                Some("all") => models::TIERS.iter().map(|t| t.key).collect(),
                Some(k) if models::tier(k).is_some() => vec![k],
                _ => {
                    eprintln!(
                        "voice: 用法 inklink-voice.exe fetch-model <dictation|meeting|all> [--dest 目录] [--mirror 镜像] [--status 进度文件]"
                    );
                    std::process::exit(2);
                }
            };
            let mut failed = false;
            for k in keys {
                let t = match models::tier(k) {
                    Some(t) => t,
                    None => continue,
                };
                println!("{} → {}", t.title, models::tier_dir(t, &dest).display());
                match models::fetch(t, &dest, mirror.as_deref(), status.as_deref(), true) {
                    Ok(()) => println!("  就绪"),
                    Err(e) => {
                        eprintln!("voice: {e}");
                        failed = true;
                    }
                }
            }
            if failed {
                std::process::exit(3);
            }
        }
        Some("check-model") => {
            // 就绪检查（设置窗打开「语音」页时调）：每个档位一行机器可读结果
            //   ready|<档位>|<已有字节>
            //   missing|<档位>|<缺的文件,用逗号隔开>
            let mut dest = models::dest_root();
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--dest" && i + 1 < args.len() {
                    dest = PathBuf::from(&args[i + 1]);
                    i += 2;
                } else {
                    i += 1;
                }
            }
            for t in models::TIERS {
                if models::is_ready(t, &dest) {
                    println!("ready|{}|{}", t.key, models::have_bytes(t, &dest));
                } else {
                    println!("missing|{}|{}", t.key, models::lacking(t, &dest).join(","));
                }
            }
        }
        Some("--selftest-vad") => {
            // 分步自检：VAD 切段（不碰识别器）——定位崩溃用
            if args.len() < 2 {
                std::process::exit(2);
            }
            let wav = args[1].clone();
            match selftest_vad(&wav) {
                Ok(n) => println!("vad ok: {n} 段"),
                Err(e) => {
                    eprintln!("voice: {e}");
                    std::process::exit(3);
                }
            }
        }
        Some("--selftest-rec") => {
            // 分步自检：建识别器（不碰 VAD）+ 识别前 3 秒——定位崩溃用
            if args.len() < 2 {
                std::process::exit(2);
            }
            let wav = args[1].clone();
            match selftest_rec(&wav) {
                Ok(t) => println!("rec ok: {t}"),
                Err(e) => {
                    eprintln!("voice: {e}");
                    std::process::exit(3);
                }
            }
        }
        Some("--selftest-new") => {
            // 只 Engine::new，不转写。区分"构造崩"还是"解码崩"
            let d = default_model_dir();
            match engine::Engine::new(&d, 1) {
                Ok(_) => println!("new ok"),
                Err(e) => {
                    eprintln!("voice: {e}");
                    std::process::exit(3);
                }
            }
        }
        Some("listen") => {
            // M5.1 说话上屏内核：stdin PCM → stdout 行式 JSON（partial/final）
            let mut model_dir = mic_model_dir();
            let mut threads = 2i32;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--model-dir" if i + 1 < args.len() => {
                        model_dir = PathBuf::from(&args[i + 1]);
                        i += 2;
                    }
                    "--threads" if i + 1 < args.len() => {
                        threads = args[i + 1].parse().unwrap_or(2);
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            if let Err(e) = stream::listen_loop(&model_dir, threads) {
                eprintln!("voice: {e}");
                std::process::exit(3);
            }
        }
        Some("hold") => {
            // 与浮条的一次听写共用一对匿名管道。不接收任意普通键。
            let key = args.get(1).and_then(|s| s.parse::<i32>().ok());
            let Some(vk @ (0x70..=0x7a | 0x7c..=0x87)) = key else {
                eprintln!("用法: inklink-voice hold <功能键虚拟键码>");
                std::process::exit(2);
            };
            if let Err(e) = mic::hold(&mic_model_dir(), vk) {
                eprintln!("hold: {e}");
                std::process::exit(3);
            }
        }
        Some("mic") => {
            // M5.1「按住说话上屏」的采集端：本进程开麦，stdout 出 partial/final。
            // 停止 = 调用方 kill 本进程（音频无持久状态，强杀无害）。
            let mut model_dir = mic_model_dir();
            let mut threads = 2i32;
            let mut out_file: Option<PathBuf> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--model-dir" if i + 1 < args.len() => {
                        model_dir = PathBuf::from(&args[i + 1]);
                        i += 2;
                    }
                    "--threads" if i + 1 < args.len() => {
                        threads = args[i + 1].parse().unwrap_or(2);
                        i += 2;
                    }
                    // 跨进程状态文件：DLL 浮条轮询 partial|/final|/gone（bar.rs）
                    "--out-file" if i + 1 < args.len() => {
                        out_file = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            if let Err(e) = mic::mic_loop(&model_dir, threads, out_file.as_deref()) {
                eprintln!("voice: {e}");
                std::process::exit(3);
            }
        }
        Some("transcribe") => {
            if args.len() < 2 {
                eprintln!("用法: inklink-voice transcribe <wav> [--model-dir DIR] [--threads N] [--json] [--archive] [--status FILE] [--notes DIR] [--title S] [--client S]");
                std::process::exit(2);
            }
            let wav = args[1].clone();
            let mut model_dir = default_model_dir();
            let mut threads = 4i32;
            let mut json = false;
            let mut do_archive = false;
            let mut status: Option<PathBuf> = None;
            let mut notes = String::new();
            let mut title = String::new();
            let mut client = String::new();
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--model-dir" if i + 1 < args.len() => {
                        model_dir = PathBuf::from(&args[i + 1]);
                        i += 2;
                    }
                    "--threads" if i + 1 < args.len() => {
                        threads = args[i + 1].parse().unwrap_or(4);
                        i += 2;
                    }
                    "--json" => {
                        json = true;
                        i += 1;
                    }
                    "--archive" => {
                        do_archive = true;
                        i += 1;
                    }
                    "--status" if i + 1 < args.len() => {
                        status = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    "--notes" if i + 1 < args.len() => {
                        notes = args[i + 1].clone();
                        i += 2;
                    }
                    "--title" if i + 1 < args.len() => {
                        title = args[i + 1].clone();
                        i += 2;
                    }
                    "--client" if i + 1 < args.len() => {
                        client = args[i + 1].clone();
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            // 阶段状态：设置窗轮询的协议（tools/asr-sensevoice.py 同款）
            STATUS_FILE.with(|c| *c.borrow_mut() = status.clone());
            archive::stage(status.as_deref(), "加载模型");
            match run_transcribe(&wav, &model_dir, threads, json) {
                Ok(()) => {
                    if do_archive {
                        if let Err(e) = finish_archive(&wav, &title, &client, &notes, &status) {
                            archive::stage_fail(status.as_deref(), &e);
                            eprintln!("voice: {e}");
                            std::process::exit(3);
                        }
                    }
                }
                Err(e) => {
                    archive::stage_fail(status.as_deref(), &e);
                    eprintln!("voice: {e}");
                    std::process::exit(3);
                }
            }
        }
        _ => {
            eprintln!("用法: inklink-voice transcribe <wav> | --version");
            std::process::exit(2);
        }
    }
}

/// 模型目录解析顺序（ADR-0011）：
/// 1. %LOCALAPPDATA%\inklink\models\sensevoice —— 用户机器的标准位置
/// 2. exe 同目录的 models\ —— 绿色版/便携布局
/// 3. C:\dsh\work\models\sherpa\sensevoice —— 开发机（打样期）
fn default_model_dir() -> PathBuf {
    let std = std::env::var_os("LOCALAPPDATA").map(|la| {
        let mut p = PathBuf::from(la);
        p.push("inklink");
        p.push("models");
        p.push("sensevoice");
        p
    });
    if let Some(p) = std {
        if p.join("model.int8.onnx").exists() {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let beside = exe.parent().map(|d| d.join("models"));
        if let Some(b) = beside {
            if b.join("model.int8.onnx").exists() {
                return b;
            }
        }
    }
    PathBuf::from(r"C:\dsh\work\models\sherpa\sensevoice")
}

/// 流式模型目录（mic/listen 用）。三处找，全失败给开发机路径让报错可读：
/// 1. %LOCALAPPDATA%\inklink\models\streaming-zh-14m（用户机器标准位置）
/// 2. exe 同目录 models\streaming-zh-14m（随包布局）
/// 3. 开发机（打样期）
/// 教训（2026-12-02 抓的）：别用 default_model_dir().parent().join() 拼——
/// parent() 会把 models 这层剥掉，拼出 "安装目录\streaming-zh-14m" 的错路径。
fn mic_model_dir() -> PathBuf {
    let name = "streaming-zh-14m";
    if let Some(la) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(la).join("inklink").join("models").join(name);
        if p.join("tokens.txt").exists() {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            let p = d.join("models").join(name);
            if p.join("tokens.txt").exists() {
                return p;
            }
        }
    }
    PathBuf::from(r"C:\dsh\work\models\sherpa\streaming-zh-14m")
}

fn run_transcribe(
    wav: &str,
    model_dir: &std::path::Path,
    threads: i32,
    json: bool,
) -> Result<(), String> {
    // 段落数据存在 TRANScribed 里供 finish_archive 二次消费（见下）。
    // 不优雅但零重构：run 打印 + 存全局，archive 只在 --archive 时再读。
    LAST_SEGS.with(|c| c.borrow_mut().clear());
    let t0 = Instant::now();
    let (samples, _sr, dur) = audio::read_wav_mono16k(wav)?;
    let t_read = t0.elapsed();

    let t1 = Instant::now();
    let eng = engine::Engine::new(model_dir, threads)?;
    let t_load = t1.elapsed();

    archive::stage(
        status_arg().as_deref(),
        &format!("推理中（{:.0} 秒音频）", dur),
    );
    let t2 = Instant::now();
    let segs = eng.transcribe(&samples)?;
    let t_decode = t2.elapsed();
    LAST_SEGS.with(|c| *c.borrow_mut() = segs.clone());
    LAST_DUR.with(|c| *c.borrow_mut() = dur);

    let chars: usize = segs.iter().map(|s| s.text.chars().count()).sum();
    let rtf = t_decode.as_secs_f64() / dur;

    let mut out = std::io::stdout();
    if json {
        writeln!(out, "{{").map_err(|e| e.to_string())?;
        writeln!(out, "  \"wav\": {},", jstr(wav)).map_err(|e| e.to_string())?;
        writeln!(out, "  \"audio_sec\": {:.1},", dur).map_err(|e| e.to_string())?;
        writeln!(out, "  \"read_sec\": {:.2},", t_read.as_secs_f64()).map_err(|e| e.to_string())?;
        writeln!(out, "  \"model_load_sec\": {:.2},", t_load.as_secs_f64())
            .map_err(|e| e.to_string())?;
        writeln!(out, "  \"decode_sec\": {:.1},", t_decode.as_secs_f64())
            .map_err(|e| e.to_string())?;
        writeln!(out, "  \"rtf\": {:.3},", rtf).map_err(|e| e.to_string())?;
        writeln!(out, "  \"segments\": {},", segs.len()).map_err(|e| e.to_string())?;
        writeln!(out, "  \"chars\": {},", chars).map_err(|e| e.to_string())?;
        writeln!(out, "  \"lines\": [").map_err(|e| e.to_string())?;
        for (i, s) in segs.iter().enumerate() {
            writeln!(
                out,
                "    {{\"start\": {:.2}, \"end\": {:.2}, \"text\": {}}}",
                s.start,
                s.end,
                jstr(&s.text)
            )
            .map_err(|e| e.to_string())?;
            if i + 1 < segs.len() {
                writeln!(out, ",").map_err(|e| e.to_string())?;
            }
        }
        writeln!(out, "  ]").map_err(|e| e.to_string())?;
        writeln!(out, "}}").map_err(|e| e.to_string())?;
    } else {
        for s in &segs {
            writeln!(out, "[{}] {}", fmt_ts(s.start), s.text).map_err(|e| e.to_string())?;
        }
        writeln!(
            out,
            "-- 统计: 音频 {:.1} 分钟 / 读文件 {:.1}s / 模型加载 {:.1}s / 转写 {:.1}s / RTF {:.3} / {} 段 / {} 字",
            dur / 60.0,
            t_read.as_secs_f64(),
            t_load.as_secs_f64(),
            t_decode.as_secs_f64(),
            rtf,
            segs.len(),
            chars
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn jstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 只走 VAD 切段，不建识别器。崩溃定位分步用。
fn selftest_vad(wav: &str) -> Result<usize, String> {
    let (samples, _, _) = audio::read_wav_mono16k(wav)?;
    let api = ffi::Api::load()?;
    let d = default_model_dir();
    let m = d.join("silero_vad.onnx");
    let cm = std::ffi::CString::new(m.to_string_lossy().into_owned()).map_err(|_| "nul")?;
    let svc = ffi::SileroVadModelConfig {
        model: cm.as_ptr(),
        threshold: 0.5,
        min_silence_duration: 0.8,
        min_speech_duration: 0.25,
        window_size: 512,
        max_speech_duration: 20.0,
    };
    let vcfg = ffi::VadModelConfig {
        silero_vad: svc,
        sample_rate: 16000,
        num_threads: 1,
        provider: std::ptr::null(),
        debug: 0,
        ten_vad: ffi::TenVadModelConfig::default(),
    };
    let vad = unsafe { (api.vad_create)(&vcfg, 60.0) };
    if vad.is_null() {
        return Err("vad null".into());
    }
    let mut segs = 0usize;
    unsafe {
        for chunk in samples.chunks(512) {
            (api.vad_accept)(vad, chunk.as_ptr(), chunk.len() as i32);
            while (api.vad_empty)(vad) == 0 {
                let seg = (api.vad_front)(vad);
                if !seg.is_null() {
                    segs += 1;
                    let n = (*seg).n as usize;
                    std::hint::black_box(std::slice::from_raw_parts((*seg).samples, n));
                    (api.destroy_speech_segment)(seg);
                }
                (api.vad_pop)(vad);
            }
        }
        (api.vad_flush)(vad);
        while (api.vad_empty)(vad) == 0 {
            let seg = (api.vad_front)(vad);
            if !seg.is_null() {
                segs += 1;
                (api.destroy_speech_segment)(seg);
            }
            (api.vad_pop)(vad);
        }
        (api.destroy_vad)(vad);
    }
    Ok(segs)
}

/// 只建识别器并识别前 3 秒。
fn selftest_rec(wav: &str) -> Result<String, String> {
    let (samples, _, _) = audio::read_wav_mono16k(wav)?;
    let d = default_model_dir();
    let eng = engine::Engine::new(&d, 1)?;
    let head = &samples[..samples.len().min(16000 * 3)];
    let segs = eng.transcribe(head)?;
    Ok(segs
        .iter()
        .map(|s| s.text.clone())
        .collect::<Vec<_>>()
        .join("|"))
}

// ── transcribe 的归档辅助 ─────────────────────────────────────────────

thread_local! {
    /// run_transcribe 的段落结果暂存；finish_archive 只在 --archive 时消费。
    static LAST_SEGS: std::cell::RefCell<Vec<engine::Segment>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static LAST_DUR: std::cell::RefCell<f64> = const { std::cell::RefCell::new(0.0) };
    static STATUS_FILE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

fn status_arg() -> Option<std::path::PathBuf> {
    STATUS_FILE.with(|c| c.borrow().clone())
}
fn status_deref() -> Option<std::path::PathBuf> {
    status_arg()
}

/// 归档收尾：写 md + 状态文件终态（完成|真实落点）。
fn finish_archive(
    wav: &str,
    title: &str,
    client: &str,
    notes: &str,
    status: &Option<PathBuf>,
) -> Result<(), String> {
    let segs = LAST_SEGS.with(|c| c.borrow().clone());
    let dur = LAST_DUR.with(|c| *c.borrow());
    let target = archive::archive(Path::new(wav), title, client, notes, dur, &segs)?;
    archive::stage(status.as_deref(), &format!("完成|{}", target.display()));
    println!("归档：{}", target.display());
    Ok(())
}
