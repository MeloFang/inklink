"""核对模型下载表里的每个 URL 是否真实存在、总字节数是否与写死的一致。

现在的网络状态下（2026-12-13 深夜）hf-mirror 能通：这是第一次真的对外验证。
用法：python tools/verify-model-urls.py
"""
import re
import subprocess
import sys

HF = "https://hf-mirror.com"

SV = "/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/main"
SZ = "/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23/resolve/main"
VAD = "/csukuangfj/vad/resolve/main/silero_vad.onnx"

# 和 voice/src/models.rs 的 TIERS 一一对应（改那边记得改这里）
FILES = [
    ("dictation", SZ + "/encoder-epoch-99-avg-1.int8.onnx", 21621684),
    ("dictation", SZ + "/decoder-epoch-99-avg-1.onnx", 7509745),
    ("dictation", SZ + "/joiner-epoch-99-avg-1.int8.onnx", 1795562),
    ("dictation", SZ + "/tokens.txt", 48697),
    ("meeting", SV + "/model.int8.onnx", 239233841),
    ("meeting", SV + "/tokens.txt", 315894),
    ("vad", VAD, 1807522),
]


def head(url):
    """拿 Content-Range 里的总长（用 Range: bytes=0-0，省流量）。"""
    out = subprocess.run(
        [
            "curl", "-sS", "--ssl-no-revoke", "-L", "-m", "60",
            "-r", "0-0", "-D", "-", "-o", "NUL", HF + url,
        ],
        capture_output=True,
    )
    text = out.stdout.decode("utf-8", "replace") + out.stderr.decode("utf-8", "replace")
    # 会有好几段响应头（hf-mirror 先 302/307 到一个 CDN 地址），取最后一段的状态码，
    # 总长则 Content-Range 和 Content-Length 都认（有的 CDN 忽略 Range 直接回整包）。
    codes = re.findall(r"^HTTP/[\d.]+ (\d+)", text, re.M)
    ranges = re.findall(r"[Cc]ontent-[Rr]ange: bytes \d+-\d+/(\d+)", text)
    lengths = re.findall(r"^[Cc]ontent-[Ll]ength: (\d+)", text, re.M)
    status = int(codes[-1]) if codes else 0
    total = None
    for v in ranges + lengths:
        total = int(v)  # 取最后一个能看的
    return status, total, set(int(v) for v in ranges + lengths)


def main():
    bad = 0
    for tier, path, expect in FILES:
        code, total, seen = head(path)
        name = path.rsplit("/", 1)[-1]
        ok = code in (200, 206) and expect in seen
        print(
            f"{'OK  ' if ok else 'BAD '} {tier:9s} {name:42s} "
            f"HTTP {code} 服务器说 {total} 表里写 {expect}"
        )
        if not ok:
            bad += 1
    print(f"\n{'全部对得上' if bad == 0 else f'{bad} 个对不上'}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
