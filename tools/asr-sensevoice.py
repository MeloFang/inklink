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


def make_status_writer(path):
    """返回一个写阶段的函数；--status 留空时是空操作。

    格式一行一条：`阶段|ISO时间戳`，设置窗定时器读最后一条展示。
    只写"加载模型/推理中/完成"这种诚实的阶段，SenseVoice 一次性 generate
    没有流式进度，编不出百分比，就不装。
    """
    def stage(text):
        if not path:
            return
        try:
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "a", encoding="utf-8") as f:
                f.write("%s|%s\n" % (text, time.strftime("%Y-%m-%dT%H:%M:%S")))
        except OSError:
            pass  # 状态是锦上添花，写不进去不影响转写本身
    return stage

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


def notes_root(override):
    """笔记目录：--notes 优先，其次设置窗里的 NotesDir，最后空（落到录音旁边）。"""
    if override:
        return override
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\inklink\Config") as k:
            # 先 MeetingDir（会议归档专用），再 NotesDir（笔记目录=词库导入源）。
            # 2026-12-02 教训：以前只有 NotesDir，改会议归档位置会连带改掉词库导入源。
            for name in ("MeetingDir", "NotesDir"):
                try:
                    v = winreg.QueryValueEx(k, name)[0]
                except OSError:
                    continue
                if v and v.strip():
                    return v.strip()
    except OSError:
        pass
    return ""


def archive_target(wav, title, notes):
    """<笔记目录>/会议记录/YYYY-MM-DD-主题.md；没有笔记目录就落在录音旁边。"""
    base = notes or os.path.dirname(os.path.abspath(wav))
    folder = os.path.join(base, "会议记录")
    os.makedirs(folder, exist_ok=True)
    try:
        date = time.strftime("%Y-%m-%d", time.localtime(os.path.getmtime(wav)))
    except OSError:
        date = time.strftime("%Y-%m-%d")
    stem = (title or os.path.splitext(os.path.basename(wav))[0]).strip() or "会议"
    safe = "".join(c for c in stem if c not in '\\/:*?"<>|').strip() or "会议"
    if safe.lower().startswith("rec-"):
        safe = "会议-" + safe
    return os.path.join(folder, "%s-%s.md" % (date, safe))


def render_markdown(title, wav, client, dur, stamp_lines, plain):
    """Obsidian 友好的产物：YAML front matter + 元信息 + 逐句 + 纯文本。"""
    m = os.path.getmtime(wav) if os.path.exists(wav) else time.time()
    started = time.strftime("%Y-%m-%d %H:%M", time.localtime(m))
    hh = int(dur // 3600)
    mm = int((dur % 3600) // 60)
    ss = int(dur % 60)
    length = ("%d:%02d:%02d" % (hh, mm, ss)) if hh else ("%d:%02d" % (mm, ss))
    out = [
        "---",
        "type: meeting",
        "date: %s" % started[:10],
        'title: "%s"' % title.replace('"', "'"),
        "duration: %s" % length,
        "client: \"%s\"" % client.replace('"', "'"),
        "source: inklink 本地转写（SenseVoice，未联网）",
        "tags: [会议记录]",
        "---",
        "",
        "# %s" % title,
        "",
        "- 开始：%s" % started,
        "- 时长：%s" % length,
        "- 录音：`%s`" % os.path.basename(wav),
        "- 转写：SenseVoiceSmall（本地）",
        "",
        "## 逐句转写",
        "",
    ]
    out.extend(stamp_lines)
    out.extend(["", "## 纯文本", "", "".join(plain)])
    out.append("")
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--wav", required=True)
    ap.add_argument("--start", type=float, default=0.0)
    ap.add_argument("--seconds", type=float, default=120.0)
    ap.add_argument("--out", default="")
    ap.add_argument("--no-punc", action="store_true", help="不带外部标点模型（SenseVoice 自己也有断句）")
    ap.add_argument("--status", default="", help="阶段状态文件（设置窗轮询展示）")
    ap.add_argument("--archive", action="store_true", help="按 Obsidian 模板归档到 <笔记目录>/会议记录/")
    ap.add_argument("--notes", default="", help="笔记目录（覆盖注册表里的 NotesDir）")
    ap.add_argument("--title", default="", help="会议主题（缺省用录音文件名）")
    ap.add_argument("--client", default="", help="会议客户端名，写进 front matter")
    args = ap.parse_args()

    stage = make_status_writer(args.status)
    if args.status:
        # 每次转写从头写，设置窗只读最后一条；旧文件里上一次的成功/失败别串台。
        try:
            os.makedirs(os.path.dirname(args.status), exist_ok=True)
            open(args.status, "w", encoding="utf-8").close()
        except OSError:
            pass

    audio, dur = read_wav(args.wav, args.start, args.seconds)
    print("读取: %.1f 秒 -> 16 kHz 单声道，样本 %d" % (dur, len(audio)))
    stage("读取音频 %.0f 秒" % dur)

    from funasr import AutoModel
    from funasr.utils.postprocess_utils import rich_transcription_postprocess

    stage("加载模型（首次会下载约 500MB）")
    t_load = time.time()
    kw = dict(model="iic/SenseVoiceSmall", vad_model="fsmn-vad", disable_update=True, hub="ms")
    if not args.no_punc:
        kw["punc_model"] = "ct-punc"
    model = AutoModel(**kw)
    print("模型就绪 %.1fs" % (time.time() - t_load))
    stage("推理中（%.0f 秒音频）" % dur)
    t0 = time.time()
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
    stage("完成 推理%.1fs/总%.1fs" % (el, time.time() - t_load))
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
    target = args.out
    if args.archive and not target:
        notes = notes_root(args.notes)
        target = archive_target(args.wav, args.title, notes)
        title = args.title or os.path.splitext(os.path.basename(target))[0]
        body = render_markdown(title, args.wav, args.client, dur, lines[:-3], plain)
    if target:
        with open(target, "w", encoding="utf-8") as f:
            f.write(body)
        print("已写 %s" % target)
        stage("完成|%s" % target)


if __name__ == "__main__":
    try:
        main()
    except Exception as e:
        # 让设置窗看得到失败原因，而不是状态停在"推理中"永远不动。
        make_status_writer(os.environ.get("ASR_STATUS_FILE", ""))("失败：%s" % e)
        raise
