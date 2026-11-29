"""SenseVoice 转录探针（M5 选型的那一套：FunASR 全家桶 + 标点）。

    set MODELSCOPE_CACHE=C:\\dsh\\work\\models\\modelscope
    python tools/asr-sensevoice.py --wav D:\\a.wav --start 0 --seconds 120

模型走 ModelScope 国内源（约 500 MB，首次会下载）。只用于验证，不是发布物；
发布物按 PLAN M5 用 sherpa-onnx（ONNX）跑，不需要 Python。
"""

import argparse
import os
import time
import wave

import numpy as np
from scipy.signal import resample_poly


def read_wav(path, start_s=0.0, seconds=None):
    w = wave.open(path, "rb")
    rate, ch, width = w.getframerate(), w.getnchannels(), w.getsampwidth()
    total = w.getnframes()
    start = int(start_s * rate)
    n = total - start if seconds is None else int(seconds * rate)
    n = max(0, min(n, total - start))
    w.setpos(start)
    raw = w.readframes(n)
    w.close()
    data = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
    if ch > 1:
        data = data.reshape(-1, ch)[:, 0]
    dur = len(data) / rate
    if rate != 16000:
        g = np.gcd(rate, 16000)
        data = resample_poly(data, 16000 // g, rate // g).astype(np.float32)
    return data, dur


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--wav", required=True)
    ap.add_argument("--start", type=float, default=0.0)
    ap.add_argument("--seconds", type=float, default=120.0)
    ap.add_argument("--out", default="")
    ap.add_argument("--no-punc", action="store_true", help="不带外部标点模型（SenseVoice 自己也有断句）")
    args = ap.parse_args()

    audio, dur = read_wav(args.wav, args.start, args.seconds)
    print("读取: %.1f 秒 -> 16 kHz 单声道，样本 %d" % (dur, len(audio)))

    from funasr import AutoModel
    from funasr.utils.postprocess_utils import rich_transcription_postprocess

    t0 = time.time()
    kw = dict(model="iic/SenseVoiceSmall", vad_model="fsmn-vad", disable_update=True, hub="ms")
    if not args.no_punc:
        kw["punc_model"] = "ct-punc"
    model = AutoModel(**kw)
    res = model.generate(
        input=audio,
        cache={},
        language="zh",
        use_itn=True,
        batch_size_s=60,
        merge_vad=True,
        merge_length_s=15,
        sentence_timestamp=True,
    )
    el = time.time() - t0
    import re, unicodedata
    def tidy(t):
        # SenseVoice 会插表情/事件标记（😊😷🎼），对会议纪要没用，去掉
        t = "".join(ch for ch in t if unicodedata.category(ch) != "So")
        t = re.sub(r"[，]{2,}", "，", t)
        t = re.sub(r"[。]{2,}", "。", t)
        t = re.sub(r"[？]{2,}", "？", t)
        t = re.sub(r"[！]{2,}", "！", t)
        t = re.sub(r"，。", "。", t)
        t = re.sub(r"^[，。？]+", "", t)
        return t.strip()

    lines = []
    plain = []
    for item in res:
        segs = item.get("sentence_info") or []
        if segs:
            for seg in segs:
                t = tidy(seg.get("text", ""))
                if not t:
                    continue
                stamp = "[%d:%05.2f]" % (int(seg.get("start", 0) // 60000), (seg.get("start", 0) % 60000) / 1000.0)
                lines.append(stamp + " " + t)
                plain.append(t)
                print(stamp, t)
        else:
            t = tidy(item.get("text", ""))
            lines.append(t)
            plain.append(t)
            print(t)
    lines.append("")
    lines.append("=== 纯文本 ===")
    lines.append("".join(plain))
    body = "\n".join(lines)
    print("---")
    print("耗时=%.1fs  音频=%.1fs  实时因子=%.2f" % (el, dur, el / max(dur, 0.001)))
    if args.out:
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(body)
        print("已写 %s" % args.out)


if __name__ == "__main__":
    main()
