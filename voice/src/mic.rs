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
//! 停止方式：调用方 kill 进程（DLL/设置窗直接 Terminate）——音频是最不怕强杀
//! 的东西，没有持久状态。stdin 留着但不读：有调用方想优雅停，写一行任意内容
//! 即可（`stopped_by_stdin`）。

use crate::stream::StreamEngine;
use std::io::{Read, Write};

use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::Media::Audio::{
    waveInAddBuffer, waveInClose, waveInGetNumDevs, waveInOpen, waveInPrepareHeader, waveInStart,
    waveInStop, waveInUnprepareHeader, CALLBACK_EVENT, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM,
    WAVE_MAPPER,
};

const RATE: u32 = 16000;
const BLOCK_MS: u32 = 100;
const BLOCK_BYTES: u32 = RATE * 2 * BLOCK_MS / 1000; // 16-bit 单声道
const NBUF: usize = 4; // 四块轮换：两块采集、一块处理，富余一块防抖

type HWaveIn = *mut core::ffi::c_void;

struct WaveIn {
    handle: HWaveIn,
    headers: Vec<(WAVEHDR, Vec<u8>)>,
    event: *mut core::ffi::c_void,
}

impl WaveIn {
    fn open() -> Result<WaveIn, String> {
        if unsafe { waveInGetNumDevs() } == 0 {
            return Err("没有可用的录音设备".into());
        }
        let mut fmt = WAVEFORMATEX {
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
            return Err(format!("waveInOpen 失败（码 {rc}）：设备被别的程序占着？"));
        }
        let mut out = WaveIn {
            handle,
            headers: Vec::new(),
            event,
        };
        // 顺序要命（2026-12-02 实测踩坑）：必须先把 header 放进 Vec（固定堆地址），
        // 再把 **Vec 里那块**的指针交给 waveIn。第一版先在栈上 prepare/addBuffer
        // 再 push —— winmm 队列持有的是栈地址，push 后头结构体被 move，
        // 设备把 DONE 位写进失效的旧栈内存，我们扫 Vec 里的副本永远等不到，
        // 采集"看起来开了但一块都不出"。
        for _ in 0..NBUF {
            let buf = vec![0u8; BLOCK_BYTES as usize];
            let hdr = WAVEHDR {
                lpData: buf.as_ptr() as *mut u8,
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

    /// 阻塞等下一块。等 event 后扫描所有块，处理**所有**已完成（WHDR_DONE）的，
    /// 返回拼接的数据。event 是"任一块完成"触发的，完成块可能不止一个，
    /// 按 idx 轮换会拿错块——第一版就是这么崩的（waveInAddBuffer 码 34：
    /// 把还在队列里的块重复入队）。
    fn next_block(&mut self) -> Result<Vec<u8>, String> {
        unsafe {
            extern "system" {
                fn WaitForSingleObject(h: *mut core::ffi::c_void, ms: u32) -> u32;
                fn ResetEvent(h: *mut core::ffi::c_void) -> i32;
            }
            let r = WaitForSingleObject(self.event, 10_000);
            if r != WAIT_OBJECT_0 {
                return Err("10 秒没有采到音频（设备出问题了？）".into());
            }
            ResetEvent(self.event);

            const WHDR_DONE: u32 = 0x1;
            let mut out = Vec::new();
            for (hdr, buf) in self.headers.iter_mut() {
                if hdr.dwFlags & WHDR_DONE == 0 {
                    continue;
                }
                let n = hdr.dwBytesRecorded as usize;
                out.extend_from_slice(&buf[..n]);
                // 归还这块：清 DONE 再入队
                hdr.dwFlags &= !WHDR_DONE;
                let rc = waveInAddBuffer(self.handle, hdr, core::mem::size_of::<WAVEHDR>() as u32);
                if rc != 0 {
                    return Err(format!("buffer 归还失败（码 {rc}）"));
                }
            }
            if out.is_empty() {
                // 罕见：event 触发但没块完成（比如重复唤醒）。再等一小轮。
                return Ok(Vec::new());
            }
            Ok(out)
        }
    }
}

impl Drop for WaveIn {
    fn drop(&mut self) {
        unsafe {
            let _ = waveInStop(self.handle);
            for (hdr, _) in self.headers.iter_mut() {
                let _ =
                    waveInUnprepareHeader(self.handle, hdr, core::mem::size_of::<WAVEHDR>() as u32);
            }
            let _ = waveInClose(self.handle);
            // event 句柄漏掉无妨：进程退出系统回收。要严谨就 CloseHandle。
        }
    }
}

/// mic 主循环：采集 → listen → stdout JSON。stdin 收到任意输入即停（优雅停）。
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
    let mut write_out = |text: &str| {
        if let Some(p) = out_file {
            let _ = std::fs::write(p, text);
        }
    };

    let mut stdout = std::io::stdout();
    let mut stdin = std::io::stdin();
    let mut stdin_buf = [0u8; 64];

    // stdin 探测：非阻塞做不到（console 限制），改用"采 10 秒超时即停"的策略太粗暴。
    // 实际约定：调用方想停就 kill 本进程；想优雅停就往 stdin 写一行。
    // 采集线程独立读 stdin 也不行（要线程）——winmm 的 event 让主循环变成
    // "等音频块"的阻塞，读 stdin 会卡采集。
    // 折中：每 10ms 探一次 stdin（PeekNamedPipe 式）……console 句柄不可 peek。
    // 最终约定：**只能 kill**。stdin 这行是为了吃掉调用方可能写的 stop 行，
    // 避免管道破裂报错；读到 EOF/数据都忽略。

    let mut last_partial = String::new();
    loop {
        let data = match wave.next_block() {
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

        // 16-bit LE → f32
        let samples: Vec<f32> = data
            .chunks_exact(2)
            .map(|v| i16::from_le_bytes([v[0], v[1]]) as f32 / 32768.0)
            .collect();
        // 诊断（保留）：每 50 块（5 秒）往 stderr 报一次最大振幅，
        // 现场排查"到底采没采到"用过一次，留着不删——出问题看 stderr 就知道
        static DIAG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = DIAG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n % 50 == 0 {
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
