#!/usr/bin/env python3
"""ASR 打样：用 sherpa-onnx（ONNX 运行时）跑长录音，和现有 PyTorch 版对比。

**这个脚本只用于打样，不进发布物。** 发布物要的是 `inklink-voice.exe`（Rust + sherpa-onnx
的 C API），不带 Python、不带 torch。打样阶段用 Python 是因为它最快能出结论：同一段真实
会议录音、同一个 SenseVoice 模型，只换运行时，看差异有多大。

为什么要打样（PLAN.md「M5 技术选型」）：现在转写靠 `asr-sensevoice.py`，要 Python 3.13 +
torch 4.4 GB + 模型 2 GB，同事机器上不可能装。换成 ONNX 后 int8 模型只有 239 MB，
但**量化会不会掉点**必须用真实录音验，不能拍脑袋。

用法：
    python probe-asr-sherpa.py --wav <录音.wav> --model-dir <目录> --vad <silero_vad.onnx>
                               [--out result.json] [--limit-sec 300] [--threads 2]

输出：
    1. JSON（逐段起止时间 + 文本）
    2. 终端摘要：音频时长 / 转写耗时 / 实时因子 RTF / 内存峰值 / 段数 / 字数
"""

import argparse
import json
import os
import sys
import time
import wave
from math import gcd

import numpy as np
import sherpa_onnx


def read_wav_mono16k(path, limit_sec=None):
    """读 wav → 单声道 float32 @ 16 kHz。

    SenseVoice 训练在 16k 上，喂别的采样率会明显掉点。录音可能是 44.1k/48k、
    可能是单声道也可能是立体声（loopback 采的是立体声），这里统一处理。
    重采样用 scipy 的多相滤波（比线性插值保真），系数按 gcd 化简，44100→16000
    就是 up=160/down=441。
    """
    from scipy.signal import resample_poly

    with wave.open(path, "rb") as w:
        ch = w.getnchannels()
        sr = w.getframerate()
        sw = w.getsampwidth()
        n = w.getnframes()
        if limit_sec:
            n = min(n, int(limit_sec * sr))
        raw = w.readframes(n)

    if sw != 2:
        raise SystemExit(f"只支持 16-bit PCM，这个文件是 {sw * 8}-bit")

    x = np.frombuffer(raw, dtype="<i2").astype(np.float32) / 32768.0
    if ch > 1:
        x = x.reshape(-1, ch).mean(axis=1)

    if sr != 16000:
        g = gcd(sr, 16000)
        x = resample_poly(x, 16000 // g, sr // g).astype(np.float32)

    return np.ascontiguousarray(x), len(x) / 16000.0


def peak_rss_mb():
    """本进程内存峰值（MB）。不引 psutil：直接问 Windows。"""
    try:
        import ctypes
        from ctypes import wintypes

        class PMC(ctypes.Structure):
            _fields_ = [
                ("cb", wintypes.DWORD),
                ("PageFaultCount", wintypes.DWORD),
                ("PeakWorkingSetSize", ctypes.c_size_t),
                ("WorkingSetSize", ctypes.c_size_t),
                ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPagedPoolUsage", ctypes.c_size_t),
                ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                ("PagefileUsage", ctypes.c_size_t),
                ("PeakPagefileUsage", ctypes.c_size_t),
            ]

        pmc = PMC()
        pmc.cb = ctypes.sizeof(PMC)
        # 必须传真句柄：psapi.GetProcessMemoryInfo 用伪句柄 -1 会直接失败返回 0
        k32 = ctypes.windll.kernel32
        k32.GetCurrentProcess.restype = ctypes.c_void_p
        ctypes.windll.psapi.GetProcessMemoryInfo(
            ctypes.c_void_p(k32.GetCurrentProcess()), ctypes.byref(pmc), pmc.cb
        )
        return pmc.PeakWorkingSetSize / 1048576.0
    except Exception:
        return 0.0


def build_recognizer(model_dir, threads):
    model = os.path.join(model_dir, "model.int8.onnx")
    if not os.path.exists(model):
        model = os.path.join(model_dir, "model.onnx")
    tokens = os.path.join(model_dir, "tokens.txt")
    for p in (model, tokens):
        if not os.path.exists(p):
            raise SystemExit(f"缺文件：{p}")

    return sherpa_onnx.OfflineRecognizer.from_sense_voice(
        model=model,
        tokens=tokens,
        num_threads=threads,
        use_itn=True,       # 逆文本规整：把"二零二六年"写成"2026年"
        language="zh",      # 会议是中文；auto 会多一次语言判定，慢一点
        debug=False,
    )


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--wav", required=True)
    ap.add_argument("--model-dir", required=True)
    ap.add_argument("--vad", required=True, help="silero_vad.onnx")
    ap.add_argument("--out", default="asr-probe.json")
    ap.add_argument("--limit-sec", type=float, default=None)
    ap.add_argument("--threads", type=int, default=2)
    ap.add_argument(
        "--max-speech",
        type=float,
        default=20.0,
        help="单段最长秒数；太长会让模型吃不下（SenseVoice 适合短句）",
    )
    ap.add_argument(
        "--min-silence",
        type=float,
        default=0.35,
        help="静音多久算一句说完。调大 = 少切几句、上下文更完整（默认 0.35 偏碎）",
    )
    ap.add_argument(
        "--batch",
        type=int,
        default=8,
        help="一次解码几段。0 = 逐段解码。SenseVoice 是编码器模型，批量能明显提速",
    )
    args = ap.parse_args()

    t_load = time.time()
    samples, dur = read_wav_mono16k(args.wav, args.limit_sec)
    print(f"音频：{dur / 60:.1f} 分钟 / 16 kHz 单声道（预处理 {time.time() - t_load:.1f}s）")

    t0 = time.time()
    rec = build_recognizer(args.model_dir, args.threads)
    t_model = time.time() - t0

    cfg = sherpa_onnx.VadModelConfig()
    cfg.silero_vad.model = args.vad
    cfg.silero_vad.threshold = 0.5
    cfg.silero_vad.min_silence_duration = args.min_silence
    cfg.silero_vad.min_speech_duration = 0.25
    cfg.silero_vad.max_speech_duration = args.max_speech
    cfg.sample_rate = 16000
    vad = sherpa_onnx.VoiceActivityDetector(cfg, buffer_size_in_seconds=60)

    # 两阶段：先把 VAD 切完（纯 CPU、很快），再批量解码。
    # 逐段解码时每段都要过一次编码器，GPU 空转；批量能把多段拼成一个 batch，
    # 这是 ONNX 路径追上 PyTorch（funasr 内部就是批处理）的关键。
    step = 1600  # 0.1 秒
    raw_segs = []
    for i in range(0, len(samples), step):
        vad.accept_waveform(samples[i : i + step])
        while not vad.empty():
            seg = vad.front
            raw_segs.append(
                (seg.start / 16000.0, (seg.start + len(seg.samples)) / 16000.0,
                 np.array(seg.samples, dtype=np.float32))
            )
            vad.pop()
    vad.flush()
    while not vad.empty():
        seg = vad.front
        raw_segs.append(
            (seg.start / 16000.0, (seg.start + len(seg.samples)) / 16000.0,
             np.array(seg.samples, dtype=np.float32))
        )
        vad.pop()

    t0 = time.time()
    segs = []
    bs = max(1, args.batch)
    for i in range(0, len(raw_segs), bs):
        chunk = raw_segs[i : i + bs]
        streams = []
        for _, _, smp in chunk:
            st = rec.create_stream()
            st.accept_waveform(16000, smp)
            streams.append(st)
        rec.decode_streams(streams)
        for (st_s, st_e, _), st in zip(chunk, streams):
            segs.append(
                {
                    "start": round(st_s, 2),
                    "end": round(st_e, 2),
                    "text": st.result.text.strip(),
                }
            )

    elapsed = time.time() - t0
    chars = sum(len(x["text"]) for x in segs)

    result = {
        "wav": args.wav,
        "audio_sec": round(dur, 1),
        "model_load_sec": round(t_model, 2),
        "decode_sec": round(elapsed, 1),
        "rtf": round(elapsed / dur, 3) if dur else None,
        "peak_rss_mb": round(peak_rss_mb(), 1),
        "model": os.path.basename(args.model_dir),
        "threads": args.threads,
        "segments": len(segs),
        "chars": chars,
        "lines": segs,
    }
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump(result, f, ensure_ascii=False, indent=1)

    print(f"模型加载：{t_model:.1f}s")
    print(f"转写耗时：{elapsed:.1f}s  （RTF {result['rtf']}，音频 {dur / 60:.1f} 分钟）")
    print(f"内存峰值：{result['peak_rss_mb']} MB")
    print(f"切出 {len(segs)} 段 / {chars} 字")
    print(f"结果：{args.out}")


if __name__ == "__main__":
    sys.exit(main())
