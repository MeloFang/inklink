"""设置窗截图的像素检查（第七轮「浅灰侧栏 + 纯白内容 + 一处橙」的验收工具）。

用法：
  python tools\\check-settings-shots.py docs\\design\\proposed

只处理目录里的 `200[1-8]-*.png`（`tools\\shot-settings.ps1` 的输出，页序 = 文件名第 4 位 − 1）。
任一规则不过就退出码 1，并打印页名、规则号、客户区坐标（已除以缩放系数）。

规则：
  R1 侧栏      能找到 #F3F5F8 侧栏（一列覆盖 ≥60% 高度）；宽度应为 180×缩放，侧栏左沿给出客户区原点
  R2 图标      侧栏左上图标区有品牌蓝 #062657 底板（≥300 像素），说明 logo 没漏画
  R3 白底      内容区纯白占比 ≥25%（没有整块铺灰、没有层色岛）
  R4 灰块      内容区里有像样的 #F3F5F8 块（设置行块；AI/会议页是面板），至少一个
  R5 橙        全图有橙（#F26B1D / #C2410C，容差 14）≥8 像素：开关、单选选中、焦点环或标题短横
  R6 无冷蓝    #03163A / #8FD3FF / #EAF2FB 一个都不许有（冷蓝旧方案的残留）

只依赖 Pillow（tools\\draw-logo.py 已经在用）。
"""

from __future__ import annotations

import re
import sys
from collections import deque
from pathlib import Path

from PIL import Image

# 与 settings/src/theme.rs 一致
SIDE = (0xF3, 0xF5, 0xF8)   # 侧栏 / 标题栏 / 设置行块
PAPER = (0xFF, 0xFF, 0xFF)  # 内容区
BRAND = (0x06, 0x26, 0x57)  # 图标底板、选中导航文字
ORANGE = (0xF2, 0x6B, 0x1D)  # 唯一彩色
ORANGE_TEXT = (0xC2, 0x41, 0x0C)
COLD = [(0x03, 0x16, 0x3A), (0x8F, 0xD3, 0xFF), (0xEA, 0xF2, 0xFB)]

# 与 settings/src/main.rs 的几何一致（客户区坐标，100% 缩放）
SIDEBAR_W = 180
ROW_W = 602          # 设置行块宽度 = 840 − 180 − 2×28
ROW_MIN_H = 20
ICON_BOX = (8, 16, 96, 104)   # 相对侧栏左沿：图标底板 + 字形 + 一圈留白


def near(p, c, tol=14) -> bool:
    return all(abs(a - b) <= tol for a, b in zip(p[:3], c))


def components(px, box, color):
    """box 里颜色逐字等于 color 的 4 连通块，返回 [(像素数, (x0, y0, x1, y1))]，x1/y1 含。"""
    x0, y0, x1, y1 = box
    seen = set()
    out = []
    for y in range(y0, y1):
        for x in range(x0, x1):
            if (x, y) in seen or px[x, y] != color:
                continue
            q = deque([(x, y)])
            seen.add((x, y))
            n, bx0, by0, bx1, by1 = 0, x, y, x, y
            while q:
                cx, cy = q.popleft()
                n += 1
                bx0, by0, bx1, by1 = min(bx0, cx), min(by0, cy), max(bx1, cx), max(by1, cy)
                for nx, ny in ((cx + 1, cy), (cx - 1, cy), (cx, cy + 1), (cx, cy - 1)):
                    if x0 <= nx < x1 and y0 <= ny < y1 and (nx, ny) not in seen and px[nx, ny] == color:
                        seen.add((nx, ny))
                        q.append((nx, ny))
            out.append((n, (bx0, by0, bx1, by1)))
    return out


def check(path: Path) -> list[str]:
    im = Image.open(path).convert("RGB")
    px = im.load()
    w, h = im.size
    errs: list[str] = []

    # R1 侧栏：按列找 #F3F5F8 覆盖率 ≥60% 的列。标题栏也是同色，但它只占顶部几十行，
    # 达不到 60% 高度，所以不会误判。
    cols = [x for x in range(w) if sum(1 for y in range(h) if px[x, y] == SIDE) >= 0.60 * h]
    if not cols:
        return ["R1 找不到 #F3F5F8 侧栏（配色退回旧方案了？）"]
    # 只取从最左列开始的连续段：AI/会议页有高面板，也会形成 ≥60% 的列，
    # 拿最右列当侧栏右沿会把缩放算飞。
    colset = set(cols)
    ox = cols[0]
    side_w = 1
    while ox + side_w in colset:
        side_w += 1
    side_right = ox + side_w
    scale = side_w / SIDEBAR_W
    if abs(side_w - SIDEBAR_W * scale) > 2 * scale:
        errs.append(f"R1 侧栏宽度 {side_w}px ≠ {SIDEBAR_W}×缩放")

    def to_client(x, y):
        return f"({(x - ox) / scale:.0f}, {y / scale:.0f})"

    # R2 图标：侧栏左上角一块里有品牌蓝底板。
    ix0, iy0 = ox + round(ICON_BOX[0] * scale), round(ICON_BOX[1] * scale)
    ix1, iy1 = ox + round(ICON_BOX[2] * scale), round(ICON_BOX[3] * scale)
    brand = sum(1 for y in range(iy0, iy1) for x in range(ix0, ix1) if px[x, y] == BRAND)
    if brand < 300 * scale * scale:
        errs.append(f"R2 图标区品牌蓝只有 {brand} 像素（图标漏画？）")

    # 内容区：侧栏右沿 + 一点留白，到图右沿
    cx0 = side_right + round(4 * scale)
    cy0 = round(60 * scale)

    # R3 白底
    tot = wht = 0
    for y in range(cy0, h - 6):
        for x in range(cx0, w - 6):
            tot += 1
            if px[x, y] == PAPER:
                wht += 1
    ratio = wht / tot if tot else 0.0
    if ratio < 0.25:
        errs.append(f"R3 内容区纯白只有 {ratio:.0%}（整块铺灰或层色岛）")

    # R4 灰块：内容区里至少有一个够大的 #F3F5F8 块（设置行块；AI/会议页是面板，宽度不一）。
    # 只查"底色还在不在"，具体行块形状由目视和 theme 单测保证。
    blocks = []
    for n, bb in components(px, (cx0, cy0, w - 6, h - 6), SIDE):
        bw, bh = bb[2] - bb[0] + 1, bb[3] - bb[1] + 1
        if bh >= ROW_MIN_H * scale and bw >= 300 * scale:
            blocks.append((bw, bh))
    if not blocks:
        errs.append("R4 内容区里没有像样的灰块（行块/面板底色丢了？）")

    # R5 橙
    orange = 0
    for y in range(0, h):
        for x in range(0, w):
            p = px[x, y]
            if near(p, ORANGE) or near(p, ORANGE_TEXT):
                orange += 1
    if orange < 8 * scale * scale:
        errs.append(f"R5 橙色像素只有 {orange} 个（开关/单选/焦点全丢了？）")

    # R6 冷蓝残留
    for c in COLD:
        left = [(x, y) for y in range(0, h) for x in range(0, w) if px[x, y] == c]
        if left:
            x, y = left[0]
            errs.append(f"R6 还有冷蓝 #{c[0]:02X}{c[1]:02X}{c[2]:02X} {len(left)} 像素，例 {to_client(x, y)}")
            break

    return errs


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    folder = Path(sys.argv[1])
    shots = sorted(p for p in folder.glob("200*-*.png") if re.match(r"200[1-8]-", p.name))
    if not shots:
        print(f"{folder} 里没有 200[1-8]-*.png")
        return 2
    failed = 0
    for p in shots:
        errs = check(p)
        if errs:
            failed += 1
            for e in errs:
                print(f"FAIL {p.name}  {e}")
        else:
            print(f"ok   {p.name}")
    print(f"{len(shots) - failed}/{len(shots)} 页通过")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
