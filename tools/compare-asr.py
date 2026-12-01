#!/usr/bin/env python3
"""对比两份转写稿的字符级一致度（打样用，不进发布物）。

为什么用「字符准确率」而不是 WER：中文没有空格分词，WER 要先分词，分词本身就会
引入误差；而且我们关心的是"转出来的字对不对"，字符级最直接。

口径：
  - 先去掉所有标点、空白、表情，只比汉字/字母/数字（标点是另一个模型的事，
    这个打样只比识别内核）
  - 用 difflib 的最长公共子序列算一致字符数
  - 一致率 = 2 * LCS / (len(a) + len(b))，对两边长度都敏感

输入可以是 probe-asr-sherpa.py 的 JSON，也可以是 asr-sensevoice.py 的 md。
"""

import argparse
import json
import re
import sys
import unicodedata
from difflib import SequenceMatcher


def keep_cjk(s):
    """只留汉字、字母、数字。标点/空白/符号全丢。"""
    out = []
    for ch in s:
        cat = unicodedata.category(ch)
        if cat[0] in ("L", "N"):
            out.append(ch)
        elif cat == "So":  # emoji 之类
            continue
    return "".join(out)


def load_text(path):
    if path.lower().endswith(".json"):
        d = json.load(open(path, encoding="utf-8"))
        return "".join(x["text"] for x in d["lines"]), d
    raw = open(path, encoding="utf-8").read()
    # md 里 [mm:ss.xx] 打头的行才是转写正文
    body = [l for l in raw.splitlines() if re.match(r"^\[\d", l.strip())]
    if not body:
        body = [l for l in raw.splitlines() if l.strip() and not l.startswith("#")]
    text = " ".join(re.sub(r"^\[[\d:.]+\]\s*", "", l).strip() for l in body)
    return text, None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("a")
    ap.add_argument("b")
    ap.add_argument("--label-a", default="A")
    ap.add_argument("--label-b", default="B")
    ap.add_argument("--diff", type=int, default=0, help="打印前 N 处差异片段")
    args = ap.parse_args()

    ta, da = load_text(args.a)
    tb, db = load_text(args.b)
    a, b = keep_cjk(ta), keep_cjk(tb)

    sm = SequenceMatcher(None, a, b, autojunk=False)
    same = sum(blk.size for blk in sm.get_matching_blocks())
    rate = 2 * same / (len(a) + len(b)) if (a or b) else 0.0

    print(f"{args.label_a}: {len(a)} 字  （{args.a}）")
    print(f"{args.label_b}: {len(b)} 字  （{args.b}）")
    print(f"一致字符: {same}")
    print(f"字符一致率: {rate * 100:.2f}%")
    print(f"差异率: {(1 - rate) * 100:.2f}%")

    if da:
        print(
            f"  [{args.label_a}] 音频 {da['audio_sec'] / 60:.1f} 分钟 / "
            f"转写 {da['decode_sec']}s / RTF {da['rtf']} / 峰值 {da['peak_rss_mb']} MB / "
            f"{da['segments']} 段"
        )
    if db:
        print(
            f"  [{args.label_b}] 音频 {db['audio_sec'] / 60:.1f} 分钟 / "
            f"转写 {db['decode_sec']}s / RTF {db['rtf']} / 峰值 {db['peak_rss_mb']} MB / "
            f"{db['segments']} 段"
        )

    if args.diff:
        shown = 0
        for tag, i1, i2, j1, j2 in sm.get_opcodes():
            if tag == "equal":
                continue
            print(f"\n--- {tag}  A[{i1}:{i2}] B[{j1}:{j2}]")
            print(f"  A: …{a[max(0, i1 - 12):i1]}[{a[i1:i2]}]{a[i2:i2 + 12]}…")
            print(f"  B: …{b[max(0, j1 - 12):j1]}[{b[j1:j2]}]{b[j2:j2 + 12]}…")
            shown += 1
            if shown >= args.diff:
                break


if __name__ == "__main__":
    sys.exit(main())
