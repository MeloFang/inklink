//! 转写引擎：VAD 切段 → SenseVoice 逐段识别 → 标点。
//!
//! 与 `tools/asr-sensevoice.py` 的 Python 链路对齐的三个关键参数（ADR-0011 打样定的）：
//! - `min_silence = 0.8s`：一致率 94.9%（0.35 只有 92.4%，切太碎丢上下文）
//! - `max_speech = 20s`：SenseVoice 编码器的上限
//! - `use_itn = 1`、`language = "zh"`：把"十二月十号"写成"12月10号"

use crate::ffi::{self, Api};
use std::ffi::CString;

pub struct Engine {
    api: Api,
    recognizer: ffi::Handle,
    /// None = 没装 VAD 模型（或它坏了）：退化到定长切段，照样能转写。
    vad: Option<ffi::Handle>,
    punct: Option<ffi::Handle>,
}

#[derive(Clone)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

impl Engine {
    /// `model_dir` 期望四件套：model.int8.onnx / tokens.txt / silero_vad.onnx
    /// / punct model.onnx（标点模型缺失时 `punct=false`，能跑但没标点）。
    pub fn new(model_dir: &std::path::Path, threads: i32) -> Result<Engine, String> {
        let api = Api::load()?;
        let c = |s: String| CString::new(s).map_err(|_| "路径里有 NUL".to_string()).ok();

        let model = model_dir.join("model.int8.onnx");
        let tokens = model_dir.join("tokens.txt");
        let vad_m = model_dir.join("silero_vad.onnx");
        if !model.exists() || !tokens.exists() {
            return Err(format!(
                "模型不完整：{} 需要 model.int8.onnx 和 tokens.txt",
                model_dir.display()
            ));
        }
        let has_vad = vad_m.exists();

        // 教训（2026-12-02 调了一上午）：repr(C) 字面量构造只写字段、不写 padding，
        // 栈上残值会留在结构体缝隙里；ctypes 版能跑是因为它整个结构体先 memset(0)。
        // C 端会触碰这些缝隙（至少作为对齐读取路径的一部分），垃圾值 = access
        // violation。所以：先 zeroed 打底，再逐字段覆盖。所有指针字段的
        // 生命周期由 into_raw 的裸指针承接，zeroed 不会二次释放。
        let mut cfg = unsafe { std::mem::zeroed::<ffi::OfflineRecognizerConfig>() };
        set_config(&mut cfg, threads, &model, &tokens);
        let recognizer = unsafe { (api.create_recognizer)(&cfg) };
        if recognizer.is_null() {
            return Err("创建识别器失败（模型文件坏了？）".into());
        }

        // ── VAD（可缺）──
        // 缺 VAD 不再致命：2026-12 装模型下载器时定的——全新机器上模型是一个个下的，
        // 少一个 632 KB 的 VAD 就整条转写链不可用，等于「点了没反应」。
        // 缺了就退化成定长切段（split_fixed），转写照样出，接缝处略差。
        let vad = if !has_vad {
            eprintln!(
                "voice: 没有 silero_vad.onnx，退化成定长切段（{}）",
                model_dir.display()
            );
            None
        } else {
            let svc = ffi::SileroVadModelConfig {
                model: c(vad_m.to_string_lossy().into_owned()).unwrap().into_raw(),
                threshold: 0.5,
                min_silence_duration: 0.8, // ADR-0011 打样：94.9% vs 92.4%
                min_speech_duration: 0.25,
                window_size: 512,
                max_speech_duration: 20.0,
            };
            let vcfg = ffi::VadModelConfig {
                silero_vad: svc,
                sample_rate: 16000,
                num_threads: threads,
                provider: std::ptr::null(),
                debug: 0,
                ten_vad: ffi::TenVadModelConfig::default(),
            };
            // 60 秒环形缓冲：单段最长 20s，60s 足够重叠
            let h = unsafe { (api.vad_create)(&vcfg, 60.0) };
            if h.is_null() {
                eprintln!("voice: VAD 创建失败，退化成定长切段");
                None
            } else {
                Some(h)
            }
        };

        // ── 标点（可选）──
        let punct_m = model_dir.join("punctuation").join("model.onnx");
        let punct = if punct_m.exists() {
            let pc = ffi::OfflinePunctuationConfig {
                model: ffi::OfflinePunctuationModelConfig {
                    ct_transformer: c(punct_m.to_string_lossy().into_owned())
                        .unwrap()
                        .into_raw(),
                    num_threads: threads,
                    debug: 0,
                    provider: std::ptr::null(),
                },
            };
            let h = unsafe { (api.punct_create)(&pc) };
            if h.is_null() {
                None // 标点模型坏了不致命：继续跑，只是没标点
            } else {
                Some(h)
            }
        } else {
            None
        };

        Ok(Engine {
            api,
            recognizer,
            vad,
            punct,
        })
    }

    /// 整段音频切段识别。返回逐段（起止秒 + 带标点文本）。
    pub fn transcribe(&self, samples: &[f32]) -> Result<Vec<Segment>, String> {
        let segs_raw = match self.vad {
            Some(_) => self.split_vad(samples),
            None => split_fixed(samples),
        };
        let mut out = Vec::with_capacity(segs_raw.len());
        for (start, chunk) in segs_raw {
            let text = self.decode_chunk(&chunk)?;
            if text.is_empty() {
                continue;
            }
            let text = self.add_punct(&text);
            out.push(Segment {
                start: start as f64 / 16000.0,
                end: (start + chunk.len()) as f64 / 16000.0,
                text,
            });
        }
        Ok(out)
    }

    /// VAD 切段，返回 (起始样本号, 样本) 列表。0.8s 静音即断。
    fn split_vad(&self, samples: &[f32]) -> Vec<(usize, Vec<f32>)> {
        let mut segs = Vec::new();
        let win = 512usize;
        let vad = match self.vad {
            Some(v) => v,
            None => return split_fixed(samples),
        };
        unsafe {
            for chunk in samples.chunks(win) {
                (self.api.vad_accept)(vad, chunk.as_ptr(), chunk.len() as i32);
                while (self.api.vad_empty)(vad) == 0 {
                    let seg = (self.api.vad_front)(vad);
                    if !seg.is_null() {
                        let start = (*seg).start.max(0) as usize;
                        let n = (*seg).n as usize;
                        let v = std::slice::from_raw_parts((*seg).samples, n).to_vec();
                        segs.push((start, v));
                        (self.api.vad_pop)(vad);
                    }
                }
            }
            (self.api.vad_flush)(vad);
            while (self.api.vad_empty)(vad) == 0 {
                let seg = (self.api.vad_front)(vad);
                if !seg.is_null() {
                    let start = (*seg).start.max(0) as usize;
                    let n = (*seg).n as usize;
                    let v = std::slice::from_raw_parts((*seg).samples, n).to_vec();
                    segs.push((start, v));
                    (self.api.vad_pop)(vad);
                }
            }
        }
        segs
    }

    fn decode_chunk(&self, chunk: &[f32]) -> Result<String, String> {
        unsafe {
            let stream = (self.api.create_stream)(self.recognizer);
            if stream.is_null() {
                return Err("create_stream 失败".into());
            }
            (self.api.accept_waveform)(stream, 16000, chunk.as_ptr(), chunk.len() as i32);
            // 官方流程没有 input_finished：AcceptWaveform 一次喂完即可。
            // 对 offline 流调 Online 的 InputFinished 会崩（实测）。
            (self.api.decode)(self.recognizer, stream);
            let result = (self.api.get_result)(stream);
            let text = if result.is_null() {
                String::new()
            } else {
                // 结果结构体的第一个字段就是 const char* text
                let text_ptr = *(result as *const *const std::os::raw::c_char);
                ffi::cstr_ptr(text_ptr).unwrap_or("").to_string()
            };
            if !result.is_null() {
                (self.api.destroy_result)(result);
            }
            (self.api.destroy_stream)(stream);
            Ok(text)
        }
    }

    fn add_punct(&self, text: &str) -> String {
        let h = match self.punct {
            Some(h) => h,
            None => return text.to_string(),
        };
        let c = match CString::new(text) {
            Ok(c) => c,
            Err(_) => return text.to_string(),
        };
        unsafe {
            let out = (self.api.punct_add)(h, c.as_ptr());
            if out.is_null() {
                return text.to_string();
            }
            let s = ffi::cstr_ptr(out).unwrap_or("").to_string();
            (self.api.punct_free)(out);
            s
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            if let Some(h) = self.punct.take() {
                (self.api.punct_destroy)(h);
            }
            if let Some(h) = self.vad {
                (self.api.destroy_vad)(h);
            }
            (self.api.destroy_recognizer)(self.recognizer);
        }
    }
}

/// 没有 VAD 时的退路：定长 18 秒一块，跳过明显静音的块。
///
/// 比 VAD 差的地方只有一个：正好卡在块边界的词会被切开（半边归上一块、半边归下一块，
/// 两边都可能听成别的东西）。它的价值是「新装机器少下一个 632 KB 的模型也能出字」。
fn split_fixed(samples: &[f32]) -> Vec<(usize, Vec<f32>)> {
    const WIN: usize = 18 * 16000;
    /// 和 record-voice.ps1 的静音阈值一致（约 -55 dBFS）
    const MIN_RMS: f32 = 0.00178;
    let mut segs = Vec::new();
    let mut i = 0;
    while i < samples.len() {
        let end = (i + WIN).min(samples.len());
        let chunk = &samples[i..end];
        let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len().max(1) as f32).sqrt();
        if rms >= MIN_RMS {
            segs.push((i, chunk.to_vec()));
        }
        i = end;
    }
    segs
}

/// 把值写进 zeroed 的配置结构体。拆成函数是让 Engine::new 里只留流程。
/// 指针字段全部 into_raw —— CString 的缓冲从此由 C 端只读使用，进程结束才释放
/// （进程级一次性创建，泄漏可忽略，换来的是"不会被 Rust 提前 drop"的正确性）。
fn set_config(
    cfg: &mut ffi::OfflineRecognizerConfig,
    threads: i32,
    model: &std::path::Path,
    tokens: &std::path::Path,
) {
    let c = |s: String| -> *const std::os::raw::c_char {
        match std::ffi::CString::new(s) {
            Ok(cs) => cs.into_raw(),
            Err(_) => std::ptr::null(),
        }
    };
    cfg.feat_config.sample_rate = 16000;
    cfg.feat_config.feature_dim = 80;
    cfg.model_config.tokens = c(tokens.to_string_lossy().into_owned());
    cfg.model_config.num_threads = threads;
    cfg.model_config.provider = c("cpu".into());
    cfg.model_config.sense_voice.model = c(model.to_string_lossy().into_owned());
    cfg.model_config.sense_voice.language = c("zh".into());
    cfg.model_config.sense_voice.use_itn = 1;
    cfg.decoding_method = c("greedy_search".into());
    cfg.max_active_paths = 4;
    cfg.hotwords_score = 1.5;
    // 其余字段保持 zeroed：graph=NULL 时 C 端要求整组为零（ctypes 实验）；
    // padding 零值不再有栈残值（这次崩溃的根因）。
}

#[cfg(test)]
mod tests {
    use super::split_fixed;

    fn tone(secs: f32, amp: f32) -> Vec<f32> {
        let n = (secs * 16000.0) as usize;
        (0..n).map(|i| amp * (i as f32 * 0.05).sin()).collect()
    }

    #[test]
    fn 定长切段按十八秒一块() {
        let x = tone(40.0, 0.3);
        let segs = split_fixed(&x);
        assert_eq!(segs.len(), 3, "40s → 18+18+4");
        assert_eq!(segs[0].0, 0);
        assert_eq!(segs[1].0, 18 * 16000);
        assert_eq!(segs[2].0, 36 * 16000);
        assert_eq!(segs[2].1.len(), 4 * 16000);
    }

    #[test]
    fn 静音块不送去识别() {
        let x = tone(40.0, 0.0001); // 远低于 -55 dBFS
        assert!(split_fixed(&x).is_empty());
    }

    #[test]
    fn 短音频一块() {
        let x = tone(3.0, 0.3);
        let segs = split_fixed(&x);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].1.len(), 3 * 16000);
    }
}
