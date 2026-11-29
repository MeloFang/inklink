"""离线转录探针：faster-whisper（CTranslate2）跑一段 wav，出文字 + 实时因子。

    python tools/asr-whisper.py --wav D:\\a.wav --start 0 --seconds 120 --model tiny

只用于验证「声 → 字」这条链路，不是发布物（发布物用 FunASR/sherpa-onnx，见 PLAN M5）。
模型走 HuggingFace 缓存；国内拉不动时先设 HF_ENDPOINT=https://hf-mirror.com。
"""

import argparse
import os
import sys
import time
import wave

import numpy as np
from scipy.signal import resample_poly


def read_wav(path, start_s=0.0, seconds=None):
    w = wave.open(path, "rb")
    rate, channels, width = w.getframerate(), w.getnchannels(), w.getsampwidth()
    total = w.getnframes()
    start = int(start_s * rate)
    n = total - start if seconds is None else int(seconds * rate)
    n = max(0, min(n, total - start))
    w.setpos(start)
    raw = w.readframes(n)
    w.close()
    if width != 2:
        sys.exit("只支持 16bit PCM，实际 %d bit" % (width * 8))
    data = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
    if channels > 1:
        data = data.reshape(-1, channels)[:, 0]
    dur = len(data) / rate
    if rate != 16000:
        g = np.gcd(rate, 16000)
        data = resample_poly(data, 16000 // g, rate // g).astype(np.float32)
    return data, dur, rate


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--wav", required=True)
    ap.add_argument("--start", type=float, default=0.0)
    ap.add_argument("--seconds", type=float, default=120.0)
    ap.add_argument("--model", default="tiny")
    ap.add_argument("--out", default="")
    ap.add_argument("--prompt", default="以下是普通话会议录音，请用简体中文转写，加标点。")
    ap.add_argument("--context", action="store_true", help="沿用上一段做上下文（容易复读，默认关）")
    args = ap.parse_args()

    audio, dur, rate = read_wav(args.wav, args.start, args.seconds)
    print("读取: %.1f 秒 @%d Hz -> 16 kHz，样本 %d" % (dur, rate, len(audio)))

    from faster_whisper import WhisperModel

    t0 = time.time()
    model = WhisperModel(args.model, device="cpu", compute_type="int8")
    segs, info = model.transcribe(
        audio,
        language="zh",
        beam_size=5,
        vad_filter=True,
        initial_prompt=args.prompt,
        condition_on_previous_text=args.context,
        temperature=0.0,
    )
    text, nseg = [], 0
    for s in segs:
        nseg += 1
        line = "[%6.1fs -> %6.1fs] %s" % (s.start + args.start, s.end + args.start, s.text.strip())
        text.append(line)
        print(line)
    el = time.time() - t0
    body = "\n".join(text)
    print("---")
    print("段数=%d  耗时=%.1fs  音频=%.1fs  实时因子=%.2f" % (nseg, el, dur, el / max(dur, 0.001)))
    if args.out:
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(body)
        print("已写 %s" % args.out)


if __name__ == "__main__":
    main()
