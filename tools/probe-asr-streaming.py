#!/usr/bin/env python3
"""省电档打样：小流式模型（streaming zipformer zh-14M int8）在真实录音上的表现。

**只用于打样，不进发布物。** 目的只有一个：回答"2 核 / 4 GB 的老机器，用 ~25 MB 的
流式模型做「按住说话 → 上屏」，够不够用"。

和 `probe-asr-sherpa.py`（离线 SenseVoice）的区别：
  - 那边是"整段音频喂给编码器"，追求准；这边是"边喂边出字"，追求快和轻。
  - 所以这里量的是**延迟**：首字延迟、每个 chunk 的解码耗时、能不能跟上实时。

输出 JSON 与离线脚本同构（`lines[{start,end,text}]`），这样
`tools/compare-asr.py` 可以直接拿两份结果算一致率。

用法：
    python probe-asr-streaming.py --wav <wav> --model-dir <dir> \
        [--out result.json] [--chunk 0.1] [--threads 2] [--limit-sec 300]

模型目录需要 4 个文件（sherpa-onnx 的 streaming zipformer 命名）：
    encoder-*.onnx  decoder-*.onnx  joiner-*.onnx  tokens.txt
文件里带 `.int8.` 就用 int8，优先取 int8。
"""

import argparse
import glob
import json
import os
import sys
import time
import wave
from math import gcd

import numpy as np
import sherpa_onnx


def read_wav_mono16k(path, limit_sec=None):
    """wav → 单声道 float32 @ 16 kHz（与离线脚本保持同一口径）。"""
    from scipy.signal import resample_poly

    with wave.open(path, "rb") as w:
        ch, sr, sw = w.getnchannels(), w.getframerate(), w.getsampwidth()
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


def pick(model_dir, kind):
    """挑模型文件：优先 int8，其次任意匹配。"""
    pats = [
        f"{kind}*.int8.onnx",
        f"{kind}*.onnx",
        f"{kind}*.fp16.onnx",
        f"{kind}*.onnx",
    ]
    for p in pats:
        hits = sorted(glob.glob(os.path.join(model_dir, p)))
        if hits:
            return hits[0]
    return None


def peak_rss_mb():
    """本进程内存峰值（MB）。必须传真句柄，伪句柄 -1 会返回 0。"""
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
        k32 = ctypes.windll.kernel32
        k32.GetCurrentProcess.restype = ctypes.c_void_p
        ctypes.windll.psapi.GetProcessMemoryInfo(
            ctypes.c_void_p(k32.GetCurrentProcess()), ctypes.byref(pmc), pmc.cb
        )
        return pmc.PeakWorkingSetSize / 1048576.0
    except Exception:
        return 0.0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--wav", required=True)
    ap.add_argument("--model-dir", required=True)
    ap.add_argument("--out", default="asr-streaming.json")
    ap.add_argument("--chunk", type=float, default=0.1, help="每次喂多少秒（模拟麦克风）")
    ap.add_argument("--threads", type=int, default=2)
    ap.add_argument("--limit-sec", type=float, default=None)
    ap.add_argument(
        "--endpoint",
        action="store_true",
        help="打开断句（默认关）：打开后一条流会自动结束句子，更像真实上屏",
    )
    args = ap.parse_args()

    enc = pick(args.model_dir, "encoder")
    dec = pick(args.model_dir, "decoder")
    joi = pick(args.model_dir, "joiner")
    tok = os.path.join(args.model_dir, "tokens.txt")
    for p in (enc, dec, joi):
        if not p or not os.path.exists(p):
            raise SystemExit(
                f"模型不完整（{args.model_dir}）：缺 encoder/decoder/joiner。"
                "跑之前先下载 sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23"
            )
    if not os.path.exists(tok):
        raise SystemExit(f"缺 tokens.txt：{tok}")

    t0 = time.time()
    samples, dur = read_wav_mono16k(args.wav, args.limit_sec)
    preprocess = time.time() - t0

    t0 = time.time()
    rec = sherpa_onnx.OnlineRecognizer.from_transducer(
        tokens=tok,
        encoder=enc,
        decoder=dec,
        joiner=joi,
        num_threads=args.threads,
        sample_rate=16000,
        feature_dim=80,
        decoding_method="greedy_search",
        enable_endpoint_detection=args.endpoint,
        rule1_min_trailing_silence=2.4,
        rule2_min_trailing_silence=1.2,
        rule3_min_utterance_length=20.0,
    )
    model_load = time.time() - t0

    step = max(1, int(args.chunk * 16000))
    stream = rec.create_stream()
    lines = []
    chunk_times = []          # 每个 chunk 的解码耗时
    first_text_at = None      # 首次出字的时间点（相对音频起点）
    seg_start = 0.0
    last_text = ""
    t0 = time.time()

    for i in range(0, len(samples), step):
        chunk = samples[i : i + step]
        c0 = time.time()
        stream.accept_waveform(16000, chunk)
        while rec.is_ready(stream):
            rec.decode_stream(stream)
        chunk_times.append(time.time() - c0)

        text = rec.get_result(stream).strip()
        audio_pos = (i + len(chunk)) / 16000.0
        if text and first_text_at is None:
            first_text_at = audio_pos
        if text != last_text:
            last_text = text

        # 断句模式：端点到了就把这句落下来，另开一条流（真实上屏就是这么切的）
        if args.endpoint and rec.is_endpoint(stream):
            if text:
                lines.append(
                    {"start": round(seg_start, 2), "end": round(audio_pos, 2), "text": text}
                )
            rec.reset(stream)
            seg_start = audio_pos
            last_text = ""

    # 收尾：把没断开的尾巴也落下来
    stream.input_finished()
    while rec.is_ready(stream):
        rec.decode_stream(stream)
    tail = rec.get_result(stream).strip()
    if tail:
        lines.append({"start": round(seg_start, 2), "end": round(dur, 2), "text": tail})

    elapsed = time.time() - t0
    ct = np.array(chunk_times) if chunk_times else np.array([0.0])
    # 跟不上实时的判据：单个 chunk 的解码耗时 > chunk 时长，就会越积越多
    behind = float((ct > args.chunk).sum()) / len(ct) * 100 if len(ct) else 0.0

    result = {
        "wav": args.wav,
        "audio_sec": round(dur, 1),
        "preprocess_sec": round(preprocess, 2),
        "model_load_sec": round(model_load, 2),
        "decode_sec": round(elapsed, 1),
        "rtf": round(elapsed / dur, 3) if dur else None,
        "peak_rss_mb": round(peak_rss_mb(), 1),
        "model": os.path.basename(os.path.normpath(args.model_dir)),
        "threads": args.threads,
        "chunk_sec": args.chunk,
        "chunks": int(len(ct)),
        "chunk_ms_avg": round(float(ct.mean()) * 1000, 2),
        "chunk_ms_p95": round(float(np.percentile(ct, 95)) * 1000, 2),
        "chunk_ms_max": round(float(ct.max()) * 1000, 2),
        "chunks_behind_realtime_pct": round(behind, 1),
        "first_text_latency_sec": round(first_text_at, 2) if first_text_at else None,
        "segments": len(lines),
        "chars": sum(len(x["text"]) for x in lines),
        "lines": lines,
    }
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump(result, f, ensure_ascii=False, indent=1)

    print(f"音频：{dur / 60:.2f} 分钟（预处理 {preprocess:.1f}s）")
    print(f"模型加载：{model_load:.1f}s  →  {os.path.basename(enc)}")
    print(f"解码：{elapsed:.1f}s   RTF {result['rtf']}   峰值内存 {result['peak_rss_mb']} MB")
    print(
        f"chunk {args.chunk * 1000:.0f}ms：平均 {result['chunk_ms_avg']}ms / "
        f"p95 {result['chunk_ms_p95']}ms / 最大 {result['chunk_ms_max']}ms；"
        f"跟不上实时的 chunk 占 {behind:.1f}%"
    )
    print(f"首字延迟：{result['first_text_latency_sec']}s（从音频起点算）")
    print(f"{len(lines)} 段 / {result['chars']} 字 → {args.out}")


if __name__ == "__main__":
    sys.exit(main())
