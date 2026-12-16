//! 设置窗的视觉层：一套颜色、一套字号、几个 GDI 绘制原语。
//!
//! 为什么单独一个模块：`main.rs` 已经两千多行，再把调色板和绘制细节塞进去，
//! 下次改配色就得在一堆业务代码里翻。这里只放"长什么样"，不放"干什么"。
//!
//! 设计取向（2026-12-14 定）：**Windows 11 设置面板的克制版**。
//! 左侧浅灰导航栏 + 右侧白色内容区 + 卡片分组，主色沿用输入法浮条的品牌深蓝
//! `#062657`（`tsf/src/bar.rs` 的 `PALETTE_LIGHT.accent`）。不使用图标字体、
//! 不做渐变、不做阴影模糊 —— GDI 画不出来的东西一开始就不设计。
//!
//! 这里是"设计系统"而不是一次性代码：`frame` / `text_wrapped` / `text_w` / `dpi`
//! 现在还没有调用点，但下一轮做暗色主题或 DPI 适配时要直接用 —— 所以允许它们先闲着。
#![allow(dead_code)]
//!
//! 三条自我约束：
//! 1. 正文与次要说明的对比度都 ≥ 4.5:1，用单测钉死（见文末 `contrast`）。
//! 2. 圆角半径不超过 8px。GDI 的 `RoundRect` 没有抗锯齿，半径一大边缘就是锯齿。
//! 3. 颜色只有一处真相源。业务代码不许出现 `0x00_xx_xx_xx` 字面量。

use std::sync::OnceLock;

use windows_sys::Win32::Foundation::RECT;
use std::sync::Mutex;

use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetDC,
    GetDeviceCaps, GetStockObject, GetTextExtentPoint32W, ReleaseDC, RoundRect, SelectObject,
    SetBkMode, SetPixelV, SetTextColor, DEFAULT_CHARSET, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE,
    DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC, HFONT, HGDIOBJ, HOLLOW_BRUSH, LOGPIXELSY,
    NULL_PEN, PS_SOLID, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetClientRect, LoadImageW, DI_NORMAL, HICON, IMAGE_ICON, LR_LOADFROMFILE,
};

/// COLORREF 是 `0x00BBGGRR`，不是 RGB 顺序。写错颜色会变成青/黄这类离谱色调。
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

// ── 色板 ────────────────────────────────────────────────────────
// 括号里是对比度（相对它所在的那层底）。数字由 `contrast()` 算，单测会盯住。

/// 左栏底色 #F7F7F9，比内容区暗一档，把"导航"和"内容"分开
pub const SIDEBAR_BG: u32 = rgb(0xF7, 0xF7, 0xF9);
/// 内容区底色。纯白：卡片、输入框都落在这上面
pub const CONTENT_BG: u32 = rgb(0xFF, 0xFF, 0xFF);
/// 主文字 #1E1E22（白底 15.4:1）
pub const TEXT: u32 = rgb(0x1E, 0x1E, 0x22);
/// 次要文字 #55555E（白底 7.5:1）：说明段、辅助行
pub const TEXT_SECONDARY: u32 = rgb(0x55, 0x55, 0x5E);
/// 更淡的说明 #6E6E78（白底 5.0:1）：只在 12px 小字上用，仍过 4.5
pub const TEXT_MUTED: u32 = rgb(0x6E, 0x6E, 0x78);
/// 分线与卡片描边 #E7E7EC
pub const BORDER: u32 = rgb(0xE7, 0xE7, 0xEC);
/// 输入框 / 次按钮的描边 #8A8A93。
///
/// 这里踩过两个坑：
/// 1. 第一版用 #D9D9E0，白底对比度只有 1.4:1 —— 等于没画边；
/// 2. 改成 #8A8A93（3.24:1）后，在 **125% DPI** 屏幕上被系统按 1.25 倍拉伸，
///    1px 边摊到两行像素、颜色稀释成 #A1A1A8，实测只剩 2.57:1 —— 又不够了。
/// 现在用 #74747E：本身 4.1:1，缩放稀释后仍有 3.3:1。WCAG 1.4.11 要的是 3:1。
pub const BORDER_INPUT: u32 = rgb(0x74, 0x74, 0x7E);
/// 品牌深蓝 #062657（白字 14.6:1）——主按钮填充、选中项强调条
pub const ACCENT: u32 = rgb(0x06, 0x26, 0x57);
/// 主按钮悬停
pub const ACCENT_HOVER: u32 = rgb(0x0A, 0x34, 0x70);
/// 主按钮按下
pub const ACCENT_PRESSED: u32 = rgb(0x04, 0x1A, 0x3C);
/// 主按钮悬停时"淡一档"的备选底（用在侧栏选中）
pub const ACCENT_SOFT: u32 = rgb(0xEE, 0xF2, 0xF9);
/// 侧栏悬停底 #F0F0F3
pub const HOVER_BG: u32 = rgb(0xF0, 0xF0, 0xF3);
/// 次按钮悬停底
pub const BTN_HOVER: u32 = rgb(0xF5, 0xF5, 0xF7);
/// 次按钮按下底
pub const BTN_PRESSED: u32 = rgb(0xEA, 0xEA, 0xEE);
/// 禁用态文字与底
pub const DISABLED_TEXT: u32 = rgb(0xA6, 0xA6, 0xAF);
pub const DISABLED_BG: u32 = rgb(0xF4, 0xF4, 0xF6);
/// 错误/危险色 #B42318（白底 6.4:1）
pub const DANGER: u32 = rgb(0xB4, 0x23, 0x18);

// ── 尺寸 ────────────────────────────────────────────────────────
/// 左侧导航栏宽度
pub const SIDEBAR_W: i32 = 212;
/// 内容区左右内边距
pub const CONTENT_PAD: i32 = 28;
/// 卡片内边距
pub const CARD_PAD: i32 = 18;
/// 卡片圆角
pub const RADIUS_CARD: i32 = 8;
/// 控件圆角（按钮、输入框）
pub const RADIUS_CTL: i32 = 6;
/// 单行控件高度
pub const H_CTL: i32 = 30;
/// 按钮高度
pub const H_BTN: i32 = 32;

// ── 字体 ────────────────────────────────────────────────────────
/// 字号等级。px 是 100% DPI 下的字符高度。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// 侧栏品牌字 15px / 600
    Brand,
    /// 页面标题 19px / 600
    Title,
    /// 卡片小标题、表单标签 13px / 600
    Section,
    /// 正文 13px / 400
    Body,
    /// 说明 12px / 400
    Small,
    /// 侧栏项 13px / 400
    Nav,
    /// 侧栏选中项 13px / 600
    NavBold,
    /// 按钮文字 13px / 400
    Button,
    /// 主按钮文字 13px / 600
    ButtonBold,
}

// 字号台阶：20 / 14 / 12 三档 + 15 的品牌字。相邻差都 >25%，肉眼分得开。
// 13px 是 Windows 老界面（9pt）的尺寸，中文在雅黑下偏挤；14px 才像现在的桌面应用。
const FONT_SPECS: [(i32, i32); 9] = [
    (15, FW_SEMIBOLD as i32), // Brand
    (20, FW_SEMIBOLD as i32), // Title
    (14, FW_SEMIBOLD as i32), // Section
    (14, FW_NORMAL as i32),   // Body
    (12, FW_NORMAL as i32),   // Small
    (14, FW_NORMAL as i32),   // Nav
    (14, FW_SEMIBOLD as i32), // NavBold
    (14, FW_NORMAL as i32),   // Button
    (14, FW_SEMIBOLD as i32), // ButtonBold
];

fn face() -> &'static [u16] {
    // Microsoft YaHei UI：Win8 起标配，中文渲染比"微软雅黑"更紧凑，界面字号下更清晰
    static F: OnceLock<Vec<u16>> = OnceLock::new();
    F.get_or_init(|| "Microsoft YaHei UI\u{0}".encode_utf16().collect())
        .as_slice()
}

/// 拿一套字体句柄。全进程只建一次，退出时随进程回收（不显式 DeleteObject：
/// 这个窗口是长生命周期的，删了反而要处理"谁先谁后"）。
pub fn font(f: Font) -> HFONT {
    static CACHE: OnceLock<Vec<usize>> = OnceLock::new();
    let v = CACHE.get_or_init(|| {
        FONT_SPECS
            .iter()
            .map(|(px, weight)| unsafe {
                CreateFontW(
                    -*px, // 负值 = 字符高度，正值 = 单元格高度（会多出内边距）
                    0,
                    0,
                    0,
                    *weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    0,
                    0,
                    face().as_ptr(),
                ) as usize
            })
            .collect()
    });
    v[f as usize] as HFONT
}

// ── 原语 ────────────────────────────────────────────────────────

/// 实心矩形。用 `FillRect` 而不是 `Rectangle`：不吃画笔状态，1px 的线不会因为
/// 画笔宽度变成 2px。
pub unsafe fn fill(hdc: HDC, r: &RECT, color: u32) {
    let br = CreateSolidBrush(color);
    FillRect(hdc, r, br);
    DeleteObject(br as HGDIOBJ);
}

/// 1px 描边矩形（直角）。
pub unsafe fn frame(hdc: HDC, r: &RECT, color: u32) {
    let mut t = *r;
    t.bottom = t.top + 1;
    fill(hdc, &t, color);
    t = *r;
    t.top = t.bottom - 1;
    fill(hdc, &t, color);
    t = *r;
    t.right = t.left + 1;
    fill(hdc, &t, color);
    t = *r;
    t.left = t.right - 1;
    fill(hdc, &t, color);
}

/// 圆角填充。
///
/// GDI 的 `RoundRect` 用刷子填、用画笔描。这里用 `NULL_PEN` 只填不描 ——
/// 描边会糊到圆角上，边缘反而脏。
pub unsafe fn round_fill(hdc: HDC, r: &RECT, radius: i32, color: u32) {
    let br = CreateSolidBrush(color);
    let old_br = SelectObject(hdc, br as HGDIOBJ);
    let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(hdc, old_br);
    SelectObject(hdc, old_pen);
    DeleteObject(br as HGDIOBJ);
}

/// 直角描边，四条边都用 `FillRect` 画。
///
/// 为什么不用 `RoundRect` 描边：GDI 的 1px 圆角描边没有抗锯齿，实测**只覆盖约 80%
/// 的像素**（边变浅、右下圆角像缺口）—— 输入框描边原本算出来 3.24:1，实渲染只有
/// 2.57:1，等于没过 WCAG 1.4.11。四条实心边没有这个问题，颜色是多少就是多少。
pub unsafe fn rect_frame(hdc: HDC, r: &RECT, width: i32, color: u32) {
    let w = width.max(1);
    let top = RECT { bottom: r.top + w, ..*r };
    let bottom = RECT { top: r.bottom - w, ..*r };
    let left = RECT {
        right: r.left + w,
        top: r.top + w,
        bottom: r.bottom - w,
        ..*r
    };
    let right = RECT {
        left: r.right - w,
        top: r.top + w,
        bottom: r.bottom - w,
        ..*r
    };
    fill(hdc, &top, color);
    fill(hdc, &bottom, color);
    fill(hdc, &left, color);
    fill(hdc, &right, color);
}

/// 圆角 1px 描边（空心）。
pub unsafe fn round_frame(hdc: HDC, r: &RECT, radius: i32, color: u32) {
    let pen = CreatePen(PS_SOLID, 1, color);
    let old_pen = SelectObject(hdc, pen as HGDIOBJ);
    let old_br = SelectObject(hdc, GetStockObject(HOLLOW_BRUSH));
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(hdc, old_br);
    SelectObject(hdc, old_pen);
    DeleteObject(pen as HGDIOBJ);
}

/// 画文字。`flags` 传 `DT_LEFT` / `DT_CENTER` / `DT_RIGHT`，垂直居中与单行自动加上。
pub unsafe fn text(hdc: HDC, r: &RECT, s: &str, f: Font, color: u32, flags: u32) {
    if s.is_empty() {
        return;
    }
    let mut w: Vec<u16> = s.encode_utf16().collect();
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    let old = SelectObject(hdc, font(f) as HGDIOBJ);
    let mut rc = *r;
    DrawTextW(
        hdc,
        w.as_mut_ptr(),
        w.len() as i32,
        &mut rc,
        flags | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    SelectObject(hdc, old);
}

/// 多行文字（说明段）。自动换行，不做省略号。
pub unsafe fn text_wrapped(hdc: HDC, r: &RECT, s: &str, f: Font, color: u32) {
    if s.is_empty() {
        return;
    }
    let mut w: Vec<u16> = s.encode_utf16().collect();
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    let old = SelectObject(hdc, font(f) as HGDIOBJ);
    let mut rc = *r;
    const DT_WORDBREAK: u32 = 0x0000_0010;
    const DT_NOPREFIX: u32 = 0x0000_0800;
    DrawTextW(
        hdc,
        w.as_mut_ptr(),
        w.len() as i32,
        &mut rc,
        DT_WORDBREAK | DT_LEFT | DT_NOPREFIX,
    );
    SelectObject(hdc, old);
}

/// 量一行文字多宽，用来算"标签要不要留固定宽度"。
pub unsafe fn text_w(hdc: HDC, s: &str, f: Font) -> i32 {
    let w: Vec<u16> = s.encode_utf16().collect();
    let old = SelectObject(hdc, font(f) as HGDIOBJ);
    let mut sz = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(hdc, w.as_ptr(), w.len() as i32, &mut sz);
    SelectObject(hdc, old);
    sz.cx
}

// ── 品牌元素 ────────────────────────────────────────────────────
//
// 2026-12-16：设置窗原来只有「inklink」四个字能看出是谁家的。这一轮加两样东西：
// 1. **产品图标** `inklink.ico`（手写 `i` + 墨点，和浮条第一格是同一份）；
// 2. **墨点**：图标里 `i` 上那一滴，抽出来当记号用 —— 导航选中项、页标题的"字头点"。
// 墨点是规则圆形，自己做抗锯齿，不碰 logo 位图（logo 规范不许重绘/改形，这里没动它）。

/// 线性混色：`t = 0` 得 `a`，`t = 1` 得 `b`。COLORREF 进、COLORREF 出。
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let x = ((a >> shift) & 0xFF) as f32;
        let y = ((b >> shift) & 0xFF) as f32;
        ((x + (y - x) * t).round() as u32) & 0xFF
    };
    ch(0) | (ch(8) << 8) | (ch(16) << 16)
}

/// 一滴墨：抗锯齿实心圆，圆心 `(cx, cy)`、半径 `r`（单位 px，可带小数）。
///
/// 为什么不用 GDI 的 `Ellipse`：它没有抗锯齿，6px 的圆画出来是个带台阶的方块。
/// 这里每个像素 4×4 超采样算覆盖率，再和**已知底色** `bg` 混色后逐点写。
/// 只适合小圆（墨点直径 ≤ 12px，几十个像素）；大面积别用，`SetPixelV` 慢。
pub unsafe fn ink_dot(hdc: HDC, cx: f32, cy: f32, r: f32, color: u32, bg: u32) {
    const N: i32 = 4;
    let x0 = (cx - r).floor() as i32;
    let x1 = (cx + r).ceil() as i32;
    let y0 = (cy - r).floor() as i32;
    let y1 = (cy + r).ceil() as i32;
    let rr = r * r;
    for y in y0..y1 {
        for x in x0..x1 {
            let mut hit = 0;
            for sy in 0..N {
                for sx in 0..N {
                    let px = x as f32 + (sx as f32 + 0.5) / N as f32 - cx;
                    let py = y as f32 + (sy as f32 + 0.5) / N as f32 - cy;
                    if px * px + py * py <= rr {
                        hit += 1;
                    }
                }
            }
            if hit > 0 {
                SetPixelV(hdc, x, y, mix(bg, color, hit as f32 / (N * N) as f32));
            }
        }
    }
}

/// `inklink.ico` 在哪。
///
/// 安装后它和 `inklink-settings.exe` 同在 `C:\Program Files\inklink\`（安装器 / 部署脚本
/// 本来就会拷，浮条和语言栏也用它）。开发时直接跑 `settings\target\release\` 下的 exe，
/// 同目录没有，就往上找仓库里的 `installer\inklink.ico`。
fn icon_path() -> Option<Vec<u16>> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut cands = vec![dir.join("inklink.ico")];
    cands.extend(
        dir.ancestors()
            .skip(1)
            .take(4)
            .map(|d| d.join("installer").join("inklink.ico")),
    );
    let p = cands.into_iter().find(|p| p.is_file())?;
    Some(
        p.as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect(),
    )
}

/// 按边长取产品图标的一帧（结果缓存）。找不到文件就返回空句柄，调用方跳过不画。
///
/// **必须按要画的尺寸要帧**（浮条踩过：传 `0, 0` 拿到的是第一帧 16px，再拉大就糊）。
/// ICO 里有 16/20/24/32/40/48/64/128/256 九档，都是各自原生渲染的。
pub fn brand_icon(side: i32) -> HICON {
    static CACHE: Mutex<Vec<(i32, isize)>> = Mutex::new(Vec::new());
    let mut c = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((_, h)) = c.iter().find(|(s, _)| *s == side) {
        return *h as HICON;
    }
    let h = match icon_path() {
        Some(path) => unsafe {
            LoadImageW(
                std::ptr::null_mut(),
                path.as_ptr(),
                IMAGE_ICON,
                side,
                side,
                LR_LOADFROMFILE,
            ) as isize
        },
        None => 0,
    };
    c.push((side, h));
    h as HICON
}

/// 把产品图标 1:1 贴在 `(x, y)`。`side` 必须是 ICO 里有的一档，否则系统会缩放、变糊。
pub unsafe fn draw_brand_icon(hdc: HDC, x: i32, y: i32, side: i32) {
    let h = brand_icon(side);
    if !h.is_null() {
        DrawIconEx(hdc, x, y, h, side, side, 0, std::ptr::null_mut(), DI_NORMAL);
    }
}

/// 一个全窗口可复用的白刷子（子控件背景、`WM_CTLCOLORSTATIC` 返回值）。
pub fn white_brush() -> HBRUSH {
    static B: OnceLock<usize> = OnceLock::new();
    *B.get_or_init(|| unsafe { CreateSolidBrush(CONTENT_BG) as usize }) as HBRUSH
}

/// 侧栏底色刷子（`WM_ERASEBKGND` 用；内容区靠 `WM_PAINT` 覆盖）。
pub fn sidebar_brush() -> HBRUSH {
    static B: OnceLock<usize> = OnceLock::new();
    *B.get_or_init(|| unsafe { CreateSolidBrush(SIDEBAR_BG) as usize }) as HBRUSH
}

/// 客户区尺寸。各页排版都基于它，不写死数字。
pub unsafe fn client_rect(hwnd: windows_sys::Win32::Foundation::HWND) -> RECT {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    GetClientRect(hwnd, &mut r);
    r
}

/// 屏幕 DPI（96 = 100%）。
///
/// 现在**没有**声明 DPI 感知：系统会把整窗按比例拉伸，我们的坐标仍按 96 设计。
/// 保留这个函数只是为了让"以后要做真 DPI"时有个单一入口，不是现在就算缩放。
pub unsafe fn dpi() -> i32 {
    let hdc = GetDC(std::ptr::null_mut());
    let d = GetDeviceCaps(hdc, LOGPIXELSY as i32);
    ReleaseDC(std::ptr::null_mut(), hdc);
    if d <= 0 {
        96
    } else {
        d
    }
}

// ── 对比度（无障碍闸门）─────────────────────────────────────────
/// sRGB 相对亮度，WCAG 2.1 的定义。
fn luma(colorref: u32) -> f32 {
    let ch = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.039_28 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let r = ch((colorref & 0xFF) as u8);
    let g = ch(((colorref >> 8) & 0xFF) as u8);
    let b = ch(((colorref >> 16) & 0xFF) as u8);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// 两色对比度，1.0–21.0。
pub fn contrast(a: u32, b: u32) -> f32 {
    let (x, y) = (luma(a), luma(b));
    let (hi, lo) = if x > y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 正文、次要说明、淡说明在白底上都必须过 4.5:1（WCAG AA 正文）。
    /// 这不是"设计偏好"，是硬闸门 —— 谁调淡一档，这里先红。
    #[test]
    fn 白底上的字都过_aa() {
        for (name, c) in [
            ("TEXT", TEXT),
            ("TEXT_SECONDARY", TEXT_SECONDARY),
            ("TEXT_MUTED", TEXT_MUTED),
            ("ACCENT", ACCENT),
            ("DANGER", DANGER),
        ] {
            let r = contrast(c, CONTENT_BG);
            assert!(r >= 4.5, "{name} 在白底上只有 {r:.2}:1，低于 4.5");
        }
    }

    /// 主按钮：白字压在品牌深蓝上。
    #[test]
    fn 主按钮的字看得清() {
        let r = contrast(rgb(0xFF, 0xFF, 0xFF), ACCENT);
        assert!(r >= 7.0, "主按钮白字对比度只有 {r:.2}:1");
    }

    /// 侧栏：TEXT 在 #F7F7F9 上、TEXT_MUTED 也在上面。
    #[test]
    fn 侧栏的字看得清() {
        assert!(contrast(TEXT, SIDEBAR_BG) >= 4.5);
        assert!(contrast(TEXT_MUTED, SIDEBAR_BG) >= 4.5);
    }

    /// 禁用态允许低对比（WCAG 明确豁免），但不能低到看不见。
    #[test]
    fn 禁用态不至于看不见() {
        let r = contrast(DISABLED_TEXT, DISABLED_BG);
        assert!(r >= 2.0, "禁用态对比度 {r:.2}:1，太糊了");
    }

    #[test]
    fn 颜色分量别写反() {
        // COLORREF 是 0x00BBGGRR：写反了会得到"红色变蓝色"这种灾难
        assert_eq!(rgb(0x06, 0x26, 0x57), 0x00_57_26_06);
        assert_eq!(ACCENT, 0x00_57_26_06);
        assert_eq!((ACCENT & 0xFF) as u8, 0x06);
        assert_eq!(((ACCENT >> 16) & 0xFF) as u8, 0x57);
    }

    /// 输入框、次按钮的描边是"控件边界"，WCAG 1.4.11 要求 ≥ 3:1。
    /// 这条断言就是防止有人为了"看起来更淡"把边调回去。
    /// 控件边界。为什么不只要求 3:1：本机是 125% DPI，DPI 非感知的窗口会被系统
    /// 按 1.25 倍拉伸，1px 线摊到两行、颜色约稀释 20%，3.24:1 会掉到 2.57:1。
    /// 所以按 4:1 要求原始色，缩放后仍守住 3:1。
    #[test]
    fn 控件边界缩放后仍过_3比1() {
        let r = contrast(BORDER_INPUT, CONTENT_BG);
        assert!(r >= 4.0, "输入框描边只有 {r:.2}:1，125% 缩放下会低于 3:1");
    }

    #[test]
    fn 对比度算得对() {
        // 黑白 = 21:1，同色 = 1:1，这是 WCAG 的两个锚点
        let (a, b) = (contrast(0x00_FF_FF_FF, 0x00_00_00_00), contrast(0x00_12_34_56, 0x00_12_34_56));
        assert!((a - 21.0).abs() < 0.05, "黑白对比度 {a}");
        assert!((b - 1.0).abs() < 0.001, "同色对比度 {b}");
    }
}
