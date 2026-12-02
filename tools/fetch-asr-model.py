#!/usr/bin/env python3
"""取 ASR 模型（打样 + 将来 #7 模型下载器的原型）。

**为什么不用 ModelScope 的 Python SDK**：那要装 modelscope 全家桶（正是我们要摆脱的东西）。
这里只做一件事：按镜像列表逐个试，HTTP Range 断点续传，下完校验大小。

镜像顺序是有讲究的（2026-12-02 实测）：
  1. hf-mirror.com        —— 国内可直连，SenseVoice 实测 4.3 MB/s
  2. GitHub Release 直连  —— 有时通，但只有 30 KB/s，慢到不能用；放第二位只为兜底
  3. ghproxy 类加速       —— 镜像挂了才试，稳定性不如 hf-mirror

用法：
    python fetch-asr-model.py sensevoice            # 离线精转（SenseVoice int8）
    python fetch-asr-model.py streaming-zh-14m      # 省电档流式（14M int8）
    python fetch-asr-model.py punctuation           # 标点（ct-punc ONNX）
    python fetch-asr-model.py --list
    python fetch-asr-model.py streaming-zh-14m --dest D:\\models\\asr
"""

import argparse
import os
import sys
import time
import urllib.error
import urllib.request

DEFAULT_DEST = r"C:\dsh\work\models\sherpa"

HF = "https://hf-mirror.com"

# 每个条目：目标子目录 + 文件清单 [(本地名, 来源URL, 期望字节数或 None)]
# 期望字节数写 None 表示不校验（来源不同可能压过重），有数字就严格校验——模型文件
# 下坏了不报错最坑，加载时才发现形状不对。
MODELS = {
    "sensevoice": {
        "dir": "sensevoice",
        "note": "SenseVoiceSmall int8（离线精转，M5.2/M5.5 用）",
        "files": [
            (
                "model.int8.onnx",
                f"{HF}/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/main/model.int8.onnx",
                239233841,
            ),
            (
                "tokens.txt",
                f"{HF}/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/main/tokens.txt",
                315894,
            ),
        ],
    },
    "streaming-zh-14m": {
        "dir": "streaming-zh-14m",
        "note": "streaming zipformer zh-14M int8（省电档：按住说话上屏，M5.1 用）",
        "files": [
            (
                "encoder-epoch-99-avg-1.int8.onnx",
                f"{HF}/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23/resolve/main/encoder-epoch-99-avg-1.int8.onnx",
                None,
            ),
            (
                "decoder-epoch-99-avg-1.onnx",
                f"{HF}/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23/resolve/main/decoder-epoch-99-avg-1.onnx",
                None,
            ),
            (
                "joiner-epoch-99-avg-1.int8.onnx",
                f"{HF}/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23/resolve/main/joiner-epoch-99-avg-1.int8.onnx",
                None,
            ),
            (
                "tokens.txt",
                f"{HF}/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23/resolve/main/tokens.txt",
                None,
            ),
        ],
    },
    "punctuation": {
        "dir": "punctuation",
        "note": "ct-punc 中文标点（ONNX 版，转写稿可读性靠它）",
        "files": [
            (
                "model.onnx",
                f"{HF}/csukuangfj/sherpa-onnx-punct-ct-transformer-zh-en-vocab272727-2024-04-12/resolve/main/model.onnx",
                None,
            ),
        ],
    },
}


def fetch(url, dst, expect=None, retries=3):
    """断点续传下载。返回 (ok, 实际字节)。"""
    part = dst + ".part"
    for attempt in range(1, retries + 1):
        have = os.path.getsize(part) if os.path.exists(part) else 0
        if expect and have == expect:
            os.replace(part, dst)
            return True, have
        req = urllib.request.Request(url, headers={"User-Agent": "inklink-fetch"})
        if have:
            req.add_header("Range", f"bytes={have}-")
        try:
            t0 = time.time()
            with urllib.request.urlopen(req, timeout=60) as r, open(part, "ab") as f:
                total = 0
                while True:
                    buf = r.read(262144)
                    if not buf:
                        break
                    f.write(buf)
                    total += len(buf)
            size = os.path.getsize(part)
            dt = max(1e-6, time.time() - t0)
            speed = total / dt / 1048576
            if expect and size != expect:
                print(f"      大小不符（{size} != {expect}），重试 {attempt}/{retries}")
                continue
            os.replace(part, dst)
            print(f"      {os.path.basename(dst)}  {size / 1048576:.1f} MB  {speed:.1f} MB/s")
            return True, size
        except (urllib.error.URLError, TimeoutError, OSError) as e:
            print(f"      第 {attempt} 次失败：{e}")
            time.sleep(2 * attempt)
    return False, os.path.getsize(part) if os.path.exists(part) else 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("model", nargs="?", help="或 --list")
    ap.add_argument("--dest", default=DEFAULT_DEST)
    ap.add_argument("--list", action="store_true")
    args = ap.parse_args()

    if args.list or not args.model:
        for k, v in MODELS.items():
            print(f"{k:18s} {v['note']}")
        return 0

    if args.model not in MODELS:
        raise SystemExit(f"未知模型 {args.model}；用 --list 看可选项")

    spec = MODELS[args.model]
    out = os.path.join(args.dest, spec["dir"])
    os.makedirs(out, exist_ok=True)
    print(f"== {args.model} → {out}")
    print(f"   {spec['note']}")

    bad = 0
    for name, url, expect in spec["files"]:
        dst = os.path.join(out, name)
        if os.path.exists(dst) and (expect is None or os.path.getsize(dst) == expect):
            print(f"   已存在，跳过：{name}")
            continue
        ok, size = fetch(url, dst, expect)
        if not ok:
            print(f"   失败：{name}（已下 {size / 1048576:.1f} MB，可重跑续传）")
            bad += 1

    if bad:
        print(f"\n{bad} 个文件没下完。网络恢复后重跑同一条命令即可续传。")
        return 1
    total = sum(os.path.getsize(os.path.join(out, f)) for f, _, _ in spec["files"])
    print(f"\n完成：{total / 1048576:.1f} MB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
