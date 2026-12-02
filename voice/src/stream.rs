//! 流式识别（M5.1「按住说话 → 上屏」的内核）。
//!
//! 与离线版（`engine.rs`，SenseVoice）的分工（ADR-0011 定死）：
//! - 离线版 = 会议转写 / 长录音，准但重（857 MB）
//! - 在线版 = 说话上屏，轻（14M int8 → 实测 113 MB）且边说边出字
//!
//! 用法（被 DLL/设置窗按需拉起）：
//!   inklink-voice listen [--model-dir D] [--chunk-ms 100]
//!
//! 协议（stdin/stdout，行式）：
//!   - 调用方往本进程 **stdin** 写 16-bit PCM 16k 单声道（二进制安全）
//!     —— M5.1 接线时 DLL 侧采集麦克风采这个格式喂
//!   - 每块解码后，本进程往 **stdout** 打一行 JSON：`{"partial":"你好"}`
//!   - 端点（约 0.8s 静音）到了，打一行 `{"final":"你好，"}` 并自动开新句
//!   - stdin 关闭 → 打最后的 final 行 → 退出码 0
//!
//! 设计约束：
//! - 每行都 flush：调用方拿到行就能渲染，不等缓冲
//! - 不打任何人类可读 log 到 stdout（会污染 JSON 流）；诊断信息一律 stderr
//! - 识别进程崩了调用方只会看到管道断开 —— M5.1 要求拼音输入不受影响，
//!   所以调用方对"进程消失"的唯一正确反应是静默降级

use crate::ffi::{self, Api};
use std::ffi::CString;
use std::io::{Read, Write};

pub struct StreamEngine {
    api: Api,
    recognizer: ffi::Handle,
    stream: ffi::Handle,
}

impl StreamEngine {
    /// `model_dir` 期望四件套（streaming-zipformer zh-14M int8 命名）：
    /// encoder-*.int8.onnx / decoder-*.onnx / joiner-*.int8.onnx / tokens.txt
    pub fn new(model_dir: &std::path::Path, threads: i32) -> Result<StreamEngine, String> {
        let api = Api::load()?;

        // 文件名带版本号 epoch，逐字匹配代价高；按前缀找第一个
        let find = |pre: &str, pat: &str| -> Option<std::path::PathBuf> {
            let mut hits: Vec<_> = std::fs::read_dir(model_dir)
                .ok()?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .map(|n| {
                            let n = n.to_string_lossy();
                            n.starts_with(pre) && n.contains(pat)
                        })
                        .unwrap_or(false)
                })
                .collect();
            hits.sort();
            hits.into_iter().next()
        };
        let enc = find("encoder-", "int8")
            .or_else(|| find("encoder-", "onnx"))
            .ok_or("找不到 encoder-*.onnx")?;
        let dec = find("decoder-", "onnx").ok_or("找不到 decoder-*.onnx")?;
        let joi = find("joiner-", "int8")
            .or_else(|| find("joiner-", "onnx"))
            .ok_or("找不到 joiner-*.onnx")?;
        let tok = model_dir.join("tokens.txt");
        if !tok.exists() {
            return Err(format!("缺 tokens.txt（在 {}）", model_dir.display()));
        }

        let c = |s: String| -> *const std::os::raw::c_char {
            match CString::new(s) {
                Ok(cs) => cs.into_raw(),
                Err(_) => std::ptr::null(),
            }
        };

        // 教训沿用（离线版调出来的）：zeroed 打底再覆盖，杜绝 padding 栈残值。
        let mut cfg = unsafe { std::mem::zeroed::<ffi::OnlineRecognizerConfig>() };
        cfg.feat_config.sample_rate = 16000;
        cfg.feat_config.feature_dim = 80;
        cfg.model_config.transducer.encoder = c(enc.to_string_lossy().into_owned());
        cfg.model_config.transducer.decoder = c(dec.to_string_lossy().into_owned());
        cfg.model_config.transducer.joiner = c(joi.to_string_lossy().into_owned());
        cfg.model_config.tokens = c(tok.to_string_lossy().into_owned());
        cfg.model_config.num_threads = threads;
        cfg.decoding_method = c("greedy_search".into());
        cfg.max_active_paths = 4;
        // 端点检测（打样参数）：2.4s 长静音 / 1.2s 短静音 / 20s 句长上限
        cfg.enable_endpoint = 1;
        cfg.rule1_min_trailing_silence = 2.4;
        cfg.rule2_min_trailing_silence = 1.2;
        cfg.rule3_min_utterance_length = 20.0;

        let recognizer = unsafe { (api.online_create)(&cfg) };
        if recognizer.is_null() {
            return Err("创建流式识别器失败".into());
        }
        let stream = unsafe { (api.online_create_stream)(recognizer) };
        if stream.is_null() {
            return Err("创建流式识别失败".into());
        }
        Ok(StreamEngine {
            api,
            recognizer,
            stream,
        })
    }

    /// 喂一块样本（f32 [-1,1]）。返回当前部分结果（可能为空字符串）。
    pub fn accept(&self, chunk: &[f32]) {
        unsafe {
            (self.api.online_accept)(self.stream, 16000, chunk.as_ptr(), chunk.len() as i32);
            while (self.api.online_is_ready)(self.recognizer, self.stream) != 0 {
                (self.api.online_decode)(self.recognizer, self.stream);
            }
        }
    }

    /// 当前已识别的文本（滚动累积，一句内）。
    pub fn partial(&self) -> String {
        unsafe {
            let r = (self.api.online_get_result)(self.recognizer, self.stream);
            if r.is_null() {
                return String::new();
            }
            let text_ptr = *(r as *const *const std::os::raw::c_char);
            let t = ffi::cstr_ptr(text_ptr).unwrap_or("").to_string();
            (self.api.online_destroy_result)(r);
            t
        }
    }

    /// 端点检测：到了就把这句定稿并开新句。
    pub fn endpoint_reached(&self) -> bool {
        unsafe { (self.api.online_is_endpoint)(self.recognizer, self.stream) != 0 }
    }

    /// 定稿并开新句。
    pub fn finish_sentence(&self) {
        unsafe {
            (self.api.online_reset)(self.recognizer, self.stream);
        }
    }

    /// stdin 关闭时收尾。
    pub fn flush(&self) {
        unsafe {
            (self.api.online_input_finished)(self.stream);
            while (self.api.online_is_ready)(self.recognizer, self.stream) != 0 {
                (self.api.online_decode)(self.recognizer, self.stream);
            }
        }
    }
}

impl Drop for StreamEngine {
    fn drop(&mut self) {
        unsafe {
            (self.api.online_destroy_stream)(self.stream);
            (self.api.online_destroy_recognizer)(self.recognizer);
        }
    }
}

/// listen 主循环：stdin 二进制 PCM → stdout 行式 JSON。
pub fn listen_loop(model_dir: &std::path::Path, threads: i32) -> Result<(), String> {
    let eng = StreamEngine::new(model_dir, threads)?;
    let mut stdout = std::io::stdout();
    let mut stdin = std::io::stdin();

    let mut buf = [0u8; 3200]; // 1600 样本 = 100ms 的 16-bit PCM
    let mut last_partial = String::new();
    let mut bin = stdin.lock();

    loop {
        // 一次读满一块（read 可能短读，循环补齐；EOF 视为调用方停止说话）
        let mut filled = 0;
        while filled < buf.len() {
            match bin.read(&mut buf[filled..]) {
                Ok(0) => {
                    // stdin 关闭：收尾
                    eng.flush();
                    let p = eng.partial();
                    if !p.is_empty() {
                        let _ = writeln!(stdout, "{{\"final\":{}}}", crate::jstr(&p));
                        let _ = stdout.flush();
                    }
                    return Ok(());
                }
                Ok(n) => filled += n,
                Err(_) => return Err("stdin 读失败".into()),
            }
        }
        // 16-bit LE → f32
        let samples: Vec<f32> = buf[..filled]
            .chunks_exact(2)
            .map(|v| i16::from_le_bytes([v[0], v[1]]) as f32 / 32768.0)
            .collect();
        eng.accept(&samples);

        let p = eng.partial();
        if p != last_partial {
            last_partial = p.clone();
            let _ = writeln!(stdout, "{{\"partial\":{}}}", crate::jstr(&p));
            let _ = stdout.flush();
        }
        if eng.endpoint_reached() {
            if !p.is_empty() {
                let _ = writeln!(stdout, "{{\"final\":{}}}", crate::jstr(&p));
            }
            eng.finish_sentence();
            last_partial.clear();
            let _ = stdout.flush();
        }
    }
}
