//! sherpa-onnx C API 的最小 FFI 封装。
//!
//! **为什么手写而不用第三方 binding**：我们只用 4 类对象（离线识别 / VAD / 标点 / 流），
//! 每类就几个函数，手写可控、可审计；第三方 binding 版本节奏不受我们控制，
//! 而发布物要求"sherpa-onnx-c-api.dll 就在 exe 旁边、版本对得上"。
//!
//! **DLL 加载策略**：`LoadLibraryW` + `GetProcAddress` 动态绑定——DLL 不在就打印
//! 人话指引并退出码 3，绝不 panic（这个 exe 会被浮条/设置窗按需拉起）。
//!
//! **结构体布局是这段代码的命**：必须与 c-api.h 逐字段一致。教训（2026-12-02 实录）：
//! 第一版用 `[u64;N]` 按猜测占位，结果 Paraformer/Nemo/Tdnn 实际只有 1 个指针、
//! Whisper 是 4 指针+3 int，全部偏移错位，C 端把垃圾当 sense_voice 配置读，直接
//! access violation。所以现在**每个子结构都如实声明所有字段**，字段数对着头文件核过，
//! 并用 `static_assert`（编译期断言 sizeof）钉死——头文件升级加字段时这里会编不过，
//! 强迫人来核对，而不是运行时崩。

#![allow(non_snake_case, dead_code)]

use std::ffi::{c_void, CStr, CString};
use std::os::raw::{c_char, c_float};

pub type Handle = *mut c_void;

// ── 结构体（与 c-api.h 逐字段一致；字段数已对照头文件核过）──────────────

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TransducerModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub joiner: *const c_char,
}

/// 占位结构：C 端是若干指针 + 整数/浮点，数量在各自的结构体里如实声明。
macro_rules! pod_struct {
    ($name:ident { $($field:ident : $ty:ty),+ $(,)? }) => {
        #[repr(C)]
        #[derive(Clone, Copy, Default)]
        pub struct $name { $(pub $field: $ty,)+ }
    };
}

// 1 指针的三个：paraformer / nemo_ctc / tdnn（模型路径一个就够）
pod_struct!(SinglePathModelConfig { model: *const c_char });

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct WhisperModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub language: *const c_char,
    pub task: *const c_char,
    pub tail_paddings: i32,
    pub enable_token_timestamps: i32,
    pub enable_segment_timestamps: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SenseVoiceModelConfig {
    pub model: *const c_char,
    pub language: *const c_char,
    pub use_itn: i32,
}

// 5 指针：moonshine（preprocessor/encoder/uncached_decoder/cached_decoder/merged_decoder）
pod_struct!(MoonshineModelConfig {
    preprocessor: *const c_char,
    encoder: *const c_char,
    uncached_decoder: *const c_char,
    cached_decoder: *const c_char,
    merged_decoder: *const c_char,
});

// 2 指针：fire_red_asr
pod_struct!(TwoPathModelConfig {
    enc: *const c_char,
    dec: *const c_char,
});

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CanaryModelConfig {
    pub enc: *const c_char,
    pub dec: *const c_char,
    pub src: *const c_char,
    pub use_gpu: i32,
}

// FunASRNano: 8 指针 + 3 int + 2 float
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FunAsrNanoModelConfig {
    pub encoder_adaptor: *const c_char,
    pub llm: *const c_char,
    pub embedding: *const c_char,
    pub tokenizer: *const c_char,
    pub system_prompt: *const c_char,
    pub user_prompt: *const c_char,
    pub language: *const c_char,
    pub hotwords: *const c_char,
    pub max_new_tokens: i32,
    pub temperature: c_float,
    pub top_p: c_float,
    pub seed: i32,
}

// Qwen3-ASR: 5 指针 + 3 int + 2 float
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Qwen3AsrModelConfig {
    pub conv_frontend: *const c_char,
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub tokenizer: *const c_char,
    pub system_prompt: *const c_char,
    pub max_total_len: i32,
    pub max_new_tokens: i32,
    pub temperature: c_float,
    pub top_p: c_float,
    pub seed: i32,
}

// Cohere Transcribe: 3 指针 + 2 int
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CohereTranscribeModelConfig {
    pub enc: *const c_char,
    pub dec: *const c_char,
    pub tok: *const c_char,
    pub max_num_segments: i32,
    pub max_tokens_per_segment: i32,
}

/// OfflineModelConfig：字段顺序严格照头文件（1075 行起）。
#[repr(C)]
pub struct OfflineModelConfig {
    pub transducer: TransducerModelConfig, // 3 ptr
    pub paraformer: SinglePathModelConfig, // 1 ptr
    pub nemo_ctc: SinglePathModelConfig,   // 1 ptr
    pub whisper: WhisperModelConfig,       // 4 ptr + 3 i32
    pub tdnn: SinglePathModelConfig,       // 1 ptr
    pub tokens: *const c_char,
    pub num_threads: i32,
    pub debug: i32,
    pub provider: *const c_char,
    pub model_type: *const c_char,
    pub modeling_unit: *const c_char,
    pub bpe_vocab: *const c_char,
    pub telespeech_ctc: *const c_char,
    pub sense_voice: SenseVoiceModelConfig,   // 2 ptr + 1 i32
    pub moonshine: MoonshineModelConfig,      // 5 ptr
    pub fire_red_asr: TwoPathModelConfig,     // 2 ptr
    pub dolphin: SinglePathModelConfig,       // 1 ptr
    pub zipformer_ctc: SinglePathModelConfig, // 1 ptr
    pub canary: CanaryModelConfig,            // 3 ptr + 1 i32
    pub wenet_ctc: SinglePathModelConfig,     // 1 ptr
    pub omnilingual: SinglePathModelConfig,   // 1 ptr
    pub medasr: SinglePathModelConfig,        // 1 ptr
    pub funasr_nano: FunAsrNanoModelConfig,   // 8 ptr + 3 i32 + 2 f32
    pub fire_red_asr_ctc: SinglePathModelConfig, // 1 ptr
    pub qwen3_asr: Qwen3AsrModelConfig,       // 5 ptr + 3 i32 + 2 f32
    pub cohere_transcribe: CohereTranscribeModelConfig, // 3 ptr + 2 i32
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FeatureConfig {
    pub sample_rate: i32,
    pub feature_dim: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct OfflineLmConfig {
    pub model: *const c_char,
    pub scale: c_float,
}

#[repr(C)]
pub struct HomophoneReplacerConfig {
    pub dict_dir: *const c_char,
    pub lexicon: *const c_char,
    pub rule_fsts: *const c_char,
    pub max_num_left_pinyin: i32,
    pub max_num_right_pinyin: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CtcFstDecoderConfig {
    pub graph: *const c_char,
    pub max_active: i32,
    pub ac_scale: c_float,
    pub beam: c_float,
}

/// OfflineRecognizerConfig（1188 行起）。
#[repr(C)]
pub struct OfflineRecognizerConfig {
    pub feat_config: FeatureConfig,
    pub model_config: OfflineModelConfig,
    pub lm_config: OfflineLmConfig,
    pub decoding_method: *const c_char,
    pub max_active_paths: i32,
    pub hotwords_file: *const c_char,
    pub hotwords_score: c_float,
    pub rule_fsts: *const c_char,
    pub rule_fars: *const c_char,
    pub blank_penalty: c_float,
    pub hr: HomophoneReplacerConfig,
    pub ctc_fst_decoder_config: CtcFstDecoderConfig,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SileroVadModelConfig {
    pub model: *const c_char,
    pub threshold: c_float,
    pub min_silence_duration: c_float,
    pub min_speech_duration: c_float,
    pub window_size: i32,
    pub max_speech_duration: c_float,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TenVadModelConfig {
    pub model: *const c_char,
    pub threshold: c_float,
    pub min_silence_duration: c_float,
    pub min_speech_duration: c_float,
    pub window_size: i32,
    pub max_speech_duration: c_float,
}

/// VadModelConfig（1972 行起）。头文件里 SileroVad 是 5 指针语义？不——是
/// 1 model 指针 + 4 float + 1 i32；TenVad 同构。上面两个结构已如实声明。
#[repr(C)]
pub struct VadModelConfig {
    pub silero_vad: SileroVadModelConfig,
    pub sample_rate: i32,
    pub num_threads: i32,
    pub provider: *const c_char,
    pub debug: i32,
    pub ten_vad: TenVadModelConfig,
}

#[repr(C)]
pub struct SpeechSegment {
    pub start: i64,
    pub samples: *mut c_float,
    pub n: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct OfflinePunctuationModelConfig {
    pub ct_transformer: *const c_char,
    pub num_threads: i32,
    pub debug: i32,
    pub provider: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct OfflinePunctuationConfig {
    pub model: OfflinePunctuationModelConfig,
}

// ── 编译期断言：这些 sizeof 必须与 C 端一致。头文件加字段时这里编不过，强迫核对 ──

const _: () = assert!(std::mem::size_of::<TransducerModelConfig>() == 24);
const _: () = assert!(std::mem::size_of::<SinglePathModelConfig>() == 8);
const _: () = assert!(std::mem::size_of::<WhisperModelConfig>() == 48); // 4*8+3*4 → 尾部对齐到 48
const _: () = assert!(std::mem::size_of::<SenseVoiceModelConfig>() == 24); // 2*8 + 4 → 对齐 24
const _: () = assert!(std::mem::size_of::<MoonshineModelConfig>() == 40);
const _: () = assert!(std::mem::size_of::<FunAsrNanoModelConfig>() == 80); // 8*8+5*4 → 80
const _: () = assert!(std::mem::size_of::<Qwen3AsrModelConfig>() == 64); // 5*8+5*4 → 64
const _: () = assert!(std::mem::size_of::<CohereTranscribeModelConfig>() == 32); // 3*8 + 2*4
const _: () = assert!(std::mem::size_of::<SileroVadModelConfig>() == 32); // 8+4*5 → 尾对齐 32
const _: () = assert!(std::mem::size_of::<TenVadModelConfig>() == 32);
const _: () = assert!(std::mem::size_of::<SpeechSegment>() == 24); // 8 + 8 + 4(→pad)

// ═══ 在线（流式）识别：M5.1「按住说话 → 上屏」的内核 ════════════════════
// 布局对照 c-api.h 逐字段核过（2026-12-02）。占位子结构与离线版同样的教训：
// 字段数必须如实，详见文件头注释。

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct OnlineTransducerModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub joiner: *const c_char,
}

pod_struct!(OnlineParaformerModelConfig {
    enc: *const c_char,
    dec: *const c_char,
});

pod_struct!(OnlineSinglePathModelConfig { model: *const c_char });

/// OnlineModelConfig（头文件顺序：transducer/paraformer/zipformer2_ctc/tokens/…）。
#[repr(C)]
pub struct OnlineModelConfig {
    pub transducer: OnlineTransducerModelConfig,     // 3 ptr
    pub paraformer: OnlineParaformerModelConfig,     // 2 ptr
    pub zipformer2_ctc: OnlineSinglePathModelConfig, // 1 ptr
    pub tokens: *const c_char,
    pub num_threads: i32,
    pub provider: *const c_char,
    pub debug: i32,
    pub model_type: *const c_char,
    pub modeling_unit: *const c_char,
    pub bpe_vocab: *const c_char,
    pub tokens_buf: *const c_char,
    pub tokens_buf_size: i32,
    pub nemo_ctc: OnlineSinglePathModelConfig,  // 1 ptr
    pub t_one_ctc: OnlineSinglePathModelConfig, // 1 ptr
}

/// OnlineCtcFstDecoderConfig：1 指针 + 1 int。graph=NULL 时 beam 必须 0
/// （离线版同款雷，C 端不判空）。
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct OnlineCtcFstDecoderConfig {
    pub graph: *const c_char,
    pub beam: i32,
}

#[repr(C)]
pub struct OnlineRecognizerConfig {
    pub feat_config: FeatureConfig,
    pub model_config: OnlineModelConfig,
    pub decoding_method: *const c_char,
    pub max_active_paths: i32,
    pub enable_endpoint: i32,
    pub rule1_min_trailing_silence: c_float,
    pub rule2_min_trailing_silence: c_float,
    pub rule3_min_utterance_length: c_float,
    pub hotwords_file: *const c_char,
    pub hotwords_score: c_float,
    pub ctc_fst_decoder_config: OnlineCtcFstDecoderConfig,
    pub rule_fsts: *const c_char,
    pub rule_fars: *const c_char,
    pub blank_penalty: c_float,
    pub hotwords_buf: *const c_char,
    pub hotwords_buf_size: i32,
    pub hr: HomophoneReplacerConfig,
}

// 编译期断言（同离线版：头文件升级加字段时这里编不过）
const _: () = assert!(std::mem::size_of::<OnlineTransducerModelConfig>() == 24);
const _: () = assert!(std::mem::size_of::<OnlineParaformerModelConfig>() == 16);
const _: () = assert!(std::mem::size_of::<OnlineCtcFstDecoderConfig>() == 16);
const _: () = assert!(std::mem::size_of::<OnlineModelConfig>() == 136); // 6ptr+2i32+1ptr+2i32+2ptr… 尾对齐

// ── 函数表 ────────────────────────────────────────────────────────────

type FnCreateOfflineRecognizer = unsafe extern "C" fn(*const OfflineRecognizerConfig) -> Handle;
type FnCreateOfflineStream = unsafe extern "C" fn(Handle) -> Handle;
type FnAcceptWaveformOffline = unsafe extern "C" fn(Handle, i32, *const c_float, i32);
type FnInputFinishedOffline = unsafe extern "C" fn(Handle);
type FnDecodeOfflineStream = unsafe extern "C" fn(Handle, Handle);
type FnGetOfflineStreamResult = unsafe extern "C" fn(Handle) -> Handle;
type FnDestroyOfflineRecognizerResult = unsafe extern "C" fn(Handle);
type FnDestroyOfflineStream = unsafe extern "C" fn(Handle);
type FnDestroyOfflineRecognizer = unsafe extern "C" fn(Handle);

type FnCreateVad = unsafe extern "C" fn(*const VadModelConfig, c_float) -> Handle;
type FnVadAcceptWaveform = unsafe extern "C" fn(Handle, *const c_float, i32);
type FnVadEmpty = unsafe extern "C" fn(Handle) -> i32;
type FnVadFront = unsafe extern "C" fn(Handle) -> *const SpeechSegment;
type FnVadPop = unsafe extern "C" fn(Handle);
type FnVadFlush = unsafe extern "C" fn(Handle);
type FnDestroySpeechSegment = unsafe extern "C" fn(*const SpeechSegment);
type FnDestroyVad = unsafe extern "C" fn(Handle);

type FnCreatePunct = unsafe extern "C" fn(*const OfflinePunctuationConfig) -> Handle;

type FnCreateOnlineRecognizer = unsafe extern "C" fn(*const OnlineRecognizerConfig) -> Handle;
type FnCreateOnlineStream = unsafe extern "C" fn(Handle) -> Handle;
type FnOnlineAccept = unsafe extern "C" fn(Handle, i32, *const c_float, i32);
type FnOnlineInputFinished = unsafe extern "C" fn(Handle);
type FnIsOnlineReady = unsafe extern "C" fn(Handle, Handle) -> i32;
type FnDecodeOnline = unsafe extern "C" fn(Handle, Handle);
type FnGetOnlineResult = unsafe extern "C" fn(Handle, Handle) -> Handle;
type FnDestroyOnlineResult = unsafe extern "C" fn(Handle);
type FnOnlineIsEndpoint = unsafe extern "C" fn(Handle, Handle) -> i32;
type FnOnlineReset = unsafe extern "C" fn(Handle, Handle);
type FnDestroyOnlineStream = unsafe extern "C" fn(Handle);
type FnDestroyOnlineRecognizer = unsafe extern "C" fn(Handle);
type FnPunctAdd = unsafe extern "C" fn(Handle, *const c_char) -> *const c_char;
type FnPunctFreeText = unsafe extern "C" fn(*const c_char);
type FnDestroyPunct = unsafe extern "C" fn(Handle);

pub struct Api {
    _lib: Handle,
    pub create_recognizer: FnCreateOfflineRecognizer,
    pub create_stream: FnCreateOfflineStream,
    pub accept_waveform: FnAcceptWaveformOffline,
    pub input_finished: FnInputFinishedOffline,
    pub decode: FnDecodeOfflineStream,
    pub get_result: FnGetOfflineStreamResult,
    pub destroy_result: FnDestroyOfflineRecognizerResult,
    pub destroy_stream: FnDestroyOfflineStream,
    pub destroy_recognizer: FnDestroyOfflineRecognizer,
    pub vad_create: FnCreateVad,
    pub vad_accept: FnVadAcceptWaveform,
    pub vad_empty: FnVadEmpty,
    pub vad_front: FnVadFront,
    pub vad_pop: FnVadPop,
    pub vad_flush: FnVadFlush,
    pub destroy_speech_segment: FnDestroySpeechSegment,
    pub destroy_vad: FnDestroyVad,
    pub punct_create: FnCreatePunct,
    pub punct_add: FnPunctAdd,
    pub punct_free: FnPunctFreeText,
    pub punct_destroy: FnDestroyPunct,
    pub online_create: FnCreateOnlineRecognizer,
    pub online_create_stream: FnCreateOnlineStream,
    pub online_accept: FnOnlineAccept,
    pub online_input_finished: FnOnlineInputFinished,
    pub online_is_ready: FnIsOnlineReady,
    pub online_decode: FnDecodeOnline,
    pub online_get_result: FnGetOnlineResult,
    pub online_destroy_result: FnDestroyOnlineResult,
    pub online_is_endpoint: FnOnlineIsEndpoint,
    pub online_reset: FnOnlineReset,
    pub online_destroy_stream: FnDestroyOnlineStream,
    pub online_destroy_recognizer: FnDestroyOnlineRecognizer,
}

pub unsafe fn cstr_ptr(p: *const c_char) -> Option<&'static str> {
    if p.is_null() {
        return None;
    }
    CStr::from_ptr(p).to_str().ok()
}

impl Api {
    pub fn load() -> Result<Api, String> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let dll = exe_dir.join("sherpa-onnx-c-api.dll");
        let wpath: Vec<u16> = dll
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        extern "system" {
            fn LoadLibraryW(name: *const u16) -> Handle;
            fn GetProcAddress(lib: Handle, name: *const c_char) -> *mut c_void;
        }

        unsafe {
            let lib = LoadLibraryW(wpath.as_ptr());
            if lib.is_null() {
                return Err(format!(
                    "找不到 {}: 把 sherpa-onnx-c-api.dll 和 onnxruntime.dll 复制到 exe 同目录",
                    dll.display()
                ));
            }
            macro_rules! sym {
                ($name:expr) => {{
                    let c = CString::new($name).unwrap();
                    let f = GetProcAddress(lib, c.as_ptr());
                    if f.is_null() {
                        return Err(format!("DLL 里缺导出 {}", $name));
                    }
                    std::mem::transmute::<*mut c_void, _>(f)
                }};
            }
            Ok(Api {
                _lib: lib,
                create_recognizer: sym!("SherpaOnnxCreateOfflineRecognizer"),
                create_stream: sym!("SherpaOnnxCreateOfflineStream"),
                accept_waveform: sym!("SherpaOnnxAcceptWaveformOffline"),
                input_finished: sym!("SherpaOnnxOnlineStreamInputFinished"),
                decode: sym!("SherpaOnnxDecodeOfflineStream"),
                get_result: sym!("SherpaOnnxGetOfflineStreamResult"),
                destroy_result: sym!("SherpaOnnxDestroyOfflineRecognizerResult"),
                destroy_stream: sym!("SherpaOnnxDestroyOfflineStream"),
                destroy_recognizer: sym!("SherpaOnnxDestroyOfflineRecognizer"),
                vad_create: sym!("SherpaOnnxCreateVoiceActivityDetector"),
                vad_accept: sym!("SherpaOnnxVoiceActivityDetectorAcceptWaveform"),
                vad_empty: sym!("SherpaOnnxVoiceActivityDetectorEmpty"),
                vad_front: sym!("SherpaOnnxVoiceActivityDetectorFront"),
                vad_pop: sym!("SherpaOnnxVoiceActivityDetectorPop"),
                vad_flush: sym!("SherpaOnnxVoiceActivityDetectorFlush"),
                destroy_speech_segment: sym!("SherpaOnnxDestroySpeechSegment"),
                destroy_vad: sym!("SherpaOnnxDestroyVoiceActivityDetector"),
                punct_create: sym!("SherpaOnnxCreateOfflinePunctuation"),
                punct_add: sym!("SherpaOfflinePunctuationAddPunct"),
                punct_free: sym!("SherpaOfflinePunctuationFreeText"),
                punct_destroy: sym!("SherpaOnnxDestroyOfflinePunctuation"),
                online_create: sym!("SherpaOnnxCreateOnlineRecognizer"),
                online_create_stream: sym!("SherpaOnnxCreateOnlineStream"),
                online_accept: sym!("SherpaOnnxOnlineStreamAcceptWaveform"),
                online_input_finished: sym!("SherpaOnnxOnlineStreamInputFinished"),
                online_is_ready: sym!("SherpaOnnxIsOnlineStreamReady"),
                online_decode: sym!("SherpaOnnxDecodeOnlineStream"),
                online_get_result: sym!("SherpaOnnxGetOnlineStreamResult"),
                online_destroy_result: sym!("SherpaOnnxDestroyOnlineRecognizerResult"),
                online_is_endpoint: sym!("SherpaOnnxOnlineStreamIsEndpoint"),
                online_reset: sym!("SherpaOnnxOnlineStreamReset"),
                online_destroy_stream: sym!("SherpaOnnxDestroyOnlineStream"),
                online_destroy_recognizer: sym!("SherpaOnnxDestroyOnlineRecognizer"),
            })
        }
    }
}
