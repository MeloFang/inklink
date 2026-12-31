//! 麦克风采集（mic 模式）：voice.exe 自己开录音，喂 listen 内核，stdout 出 JSON。
//!
//! **为什么在 voice.exe 里采而不在 DLL 里**：铁律一（ADR-0006）——TSF DLL 不起线程。
//! 采集回调和喂块都得有独立线程，只能放独立进程。DLL 的职责是：拉起本进程、
//! 显示"正在听"、把 final 上屏。
//!
//! API 选型：winmm `waveIn*` 而不是 WASAPI——16k/16bit/单声气的采集 winmm 三十行
//! 就够（WASAPI 要 COM、要格式协商，那是 `record-voice.ps1` 里 loopback 采集的需求）。
//! winmm 内部会把设备采样率重采样成我们开的格式，简化了 resample。
//!
//! hold 模式由宿主关 stdin 或松键结束，排空采集队列并定稿。旧 mic 入口保持兼容。

use crate::stream::StreamEngine;
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Media::Audio::{
    waveInAddBuffer, waveInClose, waveInGetNumDevs, waveInOpen, waveInPrepareHeader, waveInReset,
    waveInStart, waveInStop, waveInUnprepareHeader, CALLBACK_EVENT, WAVEFORMATEX, WAVEHDR,
    WAVE_FORMAT_PCM, WAVE_MAPPER,
};

const RATE: u32 = 16000;
const BLOCK_MS: u32 = 100;
const BLOCK_BYTES: u32 = RATE * 2 * BLOCK_MS / 1000; // 16-bit 单声道
const NBUF: usize = 4; // 四块轮换：两块采集、一块处理，富余一块防抖

type HWaveIn = *mut core::ffi::c_void;

struct WaveIn {
    handle: HWaveIn,
    headers: Vec<(WAVEHDR, Vec<u8>)>,
    head: usize,
    event: *mut core::ffi::c_void,
}

impl WaveIn {
    fn open() -> Result<WaveIn, String> {
        if unsafe { waveInGetNumDevs() } == 0 {
            return Err("没有可用的录音设备".into());
        }
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut handle: HWaveIn = core::ptr::null_mut();
        let event = unsafe {
            // 手动重置 event：一块完成时 Set，我们 WaitForSingleObject 后 Reset。
            // CreateEventW 在 windows-sys 里走 Foundation；这里用最朴素的 ABI 声明
            extern "system" {
                fn CreateEventW(
                    a: *mut core::ffi::c_void,
                    b: i32,
                    c: i32,
                    d: *const u16,
                ) -> *mut core::ffi::c_void;
            }
            CreateEventW(core::ptr::null_mut(), 1, 0, core::ptr::null())
        };
        if event.is_null() {
            return Err("CreateEvent 失败".into());
        }
        let rc = unsafe {
            waveInOpen(
                &mut handle,
                WAVE_MAPPER,
                &fmt,
                event as usize,
                0,
                CALLBACK_EVENT,
            )
        };
        if rc != 0 {
            unsafe { CloseHandle(event) };
            return Err(format!("waveInOpen 失败（码 {rc}）：设备被别的程序占着？"));
        }
        let mut out = WaveIn {
            handle,
            headers: Vec::new(),
            head: 0,
            event,
        };
        // 顺序要命（2026-12-02 实测踩坑）：必须先把 header 放进 Vec（固定堆地址），
        // 再把 **Vec 里那块**的指针交给 waveIn。第一版先在栈上 prepare/addBuffer
        // 再 push —— winmm 队列持有的是栈地址，push 后头结构体被 move，
        // 设备把 DONE 位写进失效的旧栈内存，我们扫 Vec 里的副本永远等不到，
        // 采集"看起来开了但一块都不出"。
        for _ in 0..NBUF {
            let mut buf = vec![0u8; BLOCK_BYTES as usize];
            let hdr = WAVEHDR {
                lpData: buf.as_mut_ptr(),
                dwBufferLength: BLOCK_BYTES,
                dwBytesRecorded: 0,
                dwUser: 0,
                dwFlags: 0,
                dwLoops: 0,
                lpNext: core::ptr::null_mut(),
                reserved: 0,
            };
            out.headers.push((hdr, buf));
        }
        // 现在地址已固定：逐块 prepare + 入队
        for (hdr, _buf) in out.headers.iter_mut() {
            let rc =
                unsafe { waveInPrepareHeader(handle, hdr, core::mem::size_of::<WAVEHDR>() as u32) };
            if rc != 0 {
                return Err(format!("waveInPrepareHeader 失败（码 {rc}）"));
            }
            let rc =
                unsafe { waveInAddBuffer(handle, hdr, core::mem::size_of::<WAVEHDR>() as u32) };
            if rc != 0 {
                return Err(format!("waveInAddBuffer 失败（码 {rc}）"));
            }
        }
        let rc = unsafe { waveInStart(handle) };
        if rc != 0 {
            return Err(format!("waveInStart 失败（码 {rc}）"));
        }
        Ok(out)
    }

    /// 旧 mic 等完整块，按住模式短等，以便尽快响应松键。
    fn next_block(&mut self, wait_ms: u32) -> Result<Vec<u8>, String> {
        unsafe {
            extern "system" {
                fn WaitForSingleObject(h: *mut core::ffi::c_void, ms: u32) -> u32;
                fn ResetEvent(h: *mut core::ffi::c_void) -> i32;
            }
            let r = WaitForSingleObject(self.event, wait_ms);
            if r == WAIT_TIMEOUT && wait_ms < 10_000 {
                return Ok(Vec::new());
            }
            if r != WAIT_OBJECT_0 {
                return Err("10 秒没有采到音频（设备出问题了？）".into());
            }
            ResetEvent(self.event);
        }
        self.collect(true)
    }

    /// 跨环形队列末尾时也按录制顺序取，只归还已置 DONE 的块。
    fn collect(&mut self, requeue: bool) -> Result<Vec<u8>, String> {
        const WHDR_DONE: u32 = 1;
        let mut out = Vec::new();
        for _ in 0..NBUF {
            let (hdr, buf) = &mut self.headers[self.head];
            if hdr.dwFlags & WHDR_DONE == 0 {
                break;
            }
            out.extend_from_slice(&buf[..hdr.dwBytesRecorded as usize]);
            self.head = (self.head + 1) % NBUF;
            if requeue {
                hdr.dwFlags &= !WHDR_DONE;
                let rc = unsafe {
                    waveInAddBuffer(self.handle, hdr, core::mem::size_of::<WAVEHDR>() as u32)
                };
                if rc != 0 {
                    return Err(format!("buffer 归还失败（码 {rc}）"));
                }
            }
        }
        Ok(out)
    }

    /// 松键时连最后不足 100ms 的半块也取出，先关设备再做最后一次解码。
    fn finish(mut self) -> Result<Vec<u8>, String> {
        if unsafe { waveInReset(self.handle) } != 0 {
            return Err("停止采集失败".into());
        }
        self.collect(false)
    }
}

impl Drop for WaveIn {
    fn drop(&mut self) {
        unsafe {
            let _ = waveInStop(self.handle);
            let _ = waveInReset(self.handle);
            for (hdr, _) in self.headers.iter_mut() {
                let _ =
                    waveInUnprepareHeader(self.handle, hdr, core::mem::size_of::<WAVEHDR>() as u32);
            }
            let _ = waveInClose(self.handle);
            CloseHandle(self.event);
        }
    }
}

/// 只在按住功能键且父进程仍持有写端时采集。宿主退出时管道也会断开。
fn held(vk: i32) -> bool {
    unsafe {
        GetAsyncKeyState(vk) < 0
            && PeekNamedPipe(
                std::io::stdin().as_raw_handle(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) != 0
    }
}

fn samples(pcm: &[u8]) -> Vec<f32> {
    pcm.as_chunks::<2>()
        .0
        .iter()
        .map(|&v| i16::from_le_bytes(v) as f32 / 32768.0)
        .collect()
}

/// 每次按住独享一个进程。断句只累计，stdout 只传预览末尾和一次完整结果。
pub fn hold(model_dir: &std::path::Path, vk: i32) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    let mut send = |kind: &str, text: &str| {
        writeln!(out, "{kind}|{}", text.replace(['\r', '\n'], " "))
            .and_then(|_| out.flush())
            .map_err(|_| "听写窗口已关闭".to_string())
    };
    if !held(vk) {
        return send("done", "");
    }
    let eng = StreamEngine::new(model_dir, 2).inspect_err(|_| {
        let _ = send("error", "model");
    })?;
    // 加载模型时如果已经松开，绝不开麦。
    if !held(vk) {
        return send("done", "");
    }
    let mut wave = WaveIn::open().inspect_err(|_| {
        let _ = send("error", "mic");
    })?;
    send("ready", "")?;
    let start = Instant::now();
    let mut last_audio = start;
    let mut committed = String::new();
    let mut last = String::new();
    while held(vk) {
        if start.elapsed() > Duration::from_secs(120)
            || last_audio.elapsed() > Duration::from_secs(5)
        {
            return send("error", "timeout");
        }
        let data = wave.next_block(25).inspect_err(|_| {
            let _ = send("error", "mic");
        })?;
        if data.is_empty() {
            continue;
        }
        last_audio = Instant::now();
        eng.accept(&samples(&data));
        let p = eng.partial();
        if p != last {
            let tail: Vec<_> = committed.chars().chain(p.chars()).rev().take(9).collect();
            send("preview", &tail.into_iter().rev().collect::<String>())?;
            last = p;
        }
        if eng.endpoint_reached() {
            committed.push_str(&last);
            eng.finish_sentence();
            last.clear();
        }
    }
    let tail = wave.finish()?;
    if !tail.is_empty() {
        eng.accept(&samples(&tail));
    }
    eng.flush();
    committed.push_str(&eng.partial());
    send("done", &committed)
}

/// mic 主循环：采集 → listen → stdout JSON。
///
/// `out_file`：跨进程状态文件（DLL 轮询用，与 recording.on/asr.status 同一套协议）。
/// 格式（单行覆盖 + 结束标记，DLL 逐行 parse 最简单）：
///   `partial|<当前滚动文本>`   ← 每次变化覆盖
///   `final|<定稿句子>`         ← 追加不覆盖（每句一行）
///   `gone`                     ← 仅"优雅退出"时写；**kill（TerminateProcess）不触发
///                                Drop**（2026-12-02 实测），DLL 侧判定存活要靠 PID 文件，
///                                gone 只是锦上添花的正常路径标记
pub fn mic_loop(
    model_dir: &std::path::Path,
    threads: i32,
    out_file: Option<&std::path::Path>,
) -> Result<(), String> {
    let eng = StreamEngine::new(model_dir, threads)?;
    let mut wave = WaveIn::open()?;
    // 结束时写 gone（仅优雅退出：kill 不跑 Drop，见上注释——DLL 判活用 PID）
    struct Gone(Option<std::path::PathBuf>);
    impl Drop for Gone {
        fn drop(&mut self) {
            if let Some(p) = &self.0 {
                let _ = std::fs::write(p, "gone");
            }
        }
    }
    let _gone = Gone(out_file.map(|p| p.to_path_buf()));
    let write_out = |text: &str| {
        if let Some(p) = out_file {
            let _ = std::fs::write(p, text);
        }
    };

    let mut stdout = std::io::stdout();
    let mut last_partial = String::new();
    loop {
        let data = match wave.next_block(10_000) {
            Ok(d) => d,
            Err(e) => {
                // 设备故障：把已有内容 final 出去再退，调用方至少拿到已说的话
                let p = eng.partial();
                if !p.is_empty() {
                    let _ = writeln!(stdout, "{{\"final\":{}}}", crate::jstr(&p));
                    let _ = stdout.flush();
                }
                return Err(e);
            }
        };
        if data.is_empty() {
            continue;
        }

        let samples = samples(&data);
        // 保留 mic 命令的音量诊断，便于排查设备故障。
        static DIAG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = DIAG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n.is_multiple_of(50) {
            let peak = samples.iter().fold(0f32, |m, x| m.max(x.abs()));
            eprintln!("mic: block#{n} peak={peak:.4}");
        }
        eng.accept(&samples);

        let p = eng.partial();
        if p != last_partial {
            last_partial = p.clone();
            let _ = writeln!(stdout, "{{\"partial\":{}}}", crate::jstr(&p));
            let _ = stdout.flush();
            write_out(&format!("partial|{p}"));
        }
        if eng.endpoint_reached() {
            if !p.is_empty() {
                let _ = writeln!(stdout, "{{\"final\":{}}}", crate::jstr(&p));
                write_out(&format!("final|{p}"));
            }
            eng.finish_sentence();
            last_partial.clear();
            let _ = stdout.flush();
        }
    }
}
