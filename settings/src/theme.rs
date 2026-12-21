//! 设置窗的视觉层：一套颜色、一套字号、几个 GDI 绘制原语。
//!
//! 为什么单独一个模块：`main.rs` 已经两千多行，再把调色板和绘制细节塞进去，
//! 下次改配色就得在一堆业务代码里翻。这里只放"长什么样"，不放"干什么"。
//!
//! 设计取向（2026-12-21 定，参考搜狗输入法设置窗）：**全白 + 一个橙**。
//!
//! 2026-12-20 到 21 一共试了六版：深蓝侧栏（浅冰蓝 / 蓝底白卡 / 三段深蓝）、墨黑 + 宣纸、
//! 全浅色暖调 —— 用户每版都嫌丑，最后两句是「这个蓝色是不是有点丑」「暖灰白也很丑」。
//! 第七版照着搜狗输入法设置窗重做，看中的是它**几乎没有色块**：
//!
//! - 侧栏、标题栏淡到几乎和白融为一体（`#F3F5F8`），内容区**纯白**；
//! - 每个设置行是一条极淡的圆角条，靠留白和圆角分层，不靠色块、不靠边框；
//! - 全窗只有一个颜色 —— 高饱和的橙，用在开关、当前页文字、墨滴和 logo 上。
//!
//! 前面六版的共同错误是**都在用色块**（深蓝、墨黑、暖灰）。用户嫌的不是哪种色块，是色块本身。
//!
//! 品牌蓝 `#062657` 不在设置窗出现，只留在浮条、候选窗和 logo 素材里。
//!
//! 四层，每层一个底色（`Layer` / `layer_bg`）：悬停 < 侧栏 = 行块 < 内容区 < 输入框 < 白。

//! 标题栏涂成和侧栏同一个极淡色（`main.rs` 的 `paint_caption_bar`）：标题栏与侧栏连成
//! 一整片，几乎和白融为一体。
//!
//! 页头是「标题 + 一道橙色短横 + 灰说明」三级：标题用仿宋，短横 28×2。
//!
//! 四条配色规则（单测守着）：
//! 1. 全窗只有蓝一处彩色（品牌蓝 #1F5FD0）；深蓝只用在需要更沉的地方（浅面焦点环）。
//! 2. 纯白只给"面"（内容区、输入框、次按钮常态面）。
//! 3. 每层一个底色：子控件的背景刷子、字底、抗锯齿圆角和墨滴的混色底都取所在层的层色。
//! 4. 颜色只在这里定义：`main.rs` 不写 `theme::rgb(...)`，也不直接引用 `theme::BLUE`。
//!
//! 不变的规矩：不做渐变、不做阴影模糊；GDI 没有抗锯齿，**高反差的圆角和墨滴自己算覆盖率**
//! （`aa_round_fill` / `aa_bordered_fill` / `ink_drop`），低反差的 1px 卡片边仍用 GDI。
//! 正文与说明的对比度 ≥ 4.5:1；圆角半径不超过 8px。
//!
//! 这里是"设计系统"而不是一次性代码：`frame` / `text_wrapped` / `dpi`
//! 现在还没有调用点，但下一轮做暗色主题或 DPI 适配时要直接用 —— 所以允许它们先闲着。
#![allow(dead_code)]

use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    AddFontResourceExW, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW,
    FillRect, GetDC, GetDeviceCaps, GetTextExtentPoint32W, GetTextFaceW, ReleaseDC, RoundRect,
    SelectObject, SetBkMode, SetTextColor, DEFAULT_CHARSET, DT_END_ELLIPSIS, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC, HFONT, HGDIOBJ, LOGPIXELSY,
    PS_SOLID, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetClientRect, LoadImageW, DI_NORMAL, HICON, IMAGE_ICON, LR_LOADFROMFILE,
};

/// COLORREF 是 `0x00BBGGRR`，不是 RGB 顺序。写错颜色会变成青/黄这类离谱色调。
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

// ── 色板：全白 + 一个橙 ────────────────────────────────────────
//
// 整窗只有一个颜色，其余全是白和中性淡灰（不带色相）。
//
//   淡（中性，几乎白）
//     悬停    #E9ECF0  导航悬停底
//     侧栏    #F3F5F8  侧栏底、标题栏底、行块（设置行）底
//     白      #FFFFFF  内容区、输入框、次按钮常态面
//
//   墨（中性深灰，不是黑 —— 纯黑在浅底上发死）
//     #1F2329  正文 / 主按钮 / 图标底板
//     #5B6169  次要字、侧栏未选中导航字
//     #6A717B  淡说明、副标题、版本号
//
//   橙（全窗唯一的彩色）
//     品牌蓝  #1F5FD0  开关开启、复选框、页标题短横、主按钮（白底 5.88:1）
//     深蓝    #174AA6  浅面上的焦点环、logo 底板（白底 5.5:1）
//
//   线    #E3E6EB（卡片边、侧栏分隔线，装饰）/ #6A6A6A（控件边，中性灰）
//
// 括号里是对比度（相对它实际所在那层底），由 `contrast()` 算，`COMBOS` 单测钉死。

/// 墨：正文、主按钮、图标底板
pub const INK: u32 = rgb(0x1F, 0x23, 0x29);
/// 品牌蓝（亮一档）：开关开启、复选框、页标题短横、焦点环都用它 —— 全窗只有这一个彩色。
/// 白底 5.88:1，当小字也够线。
pub const BLUE: u32 = rgb(0x1F, 0x5F, 0xD0);
/// 深一档的品牌蓝：白底 5.5:1，用在需要更"沉"的位置（浅面上的焦点环）
pub const BLUE_DEEP: u32 = rgb(0x17, 0x4A, 0xA6);
/// 悬停底（侧栏上 1.07:1）
pub const HOVER: u32 = rgb(0xE9, 0xEC, 0xF0);
/// 侧栏、标题栏与设置行块的底色：淡到几乎和白融为一体
pub const SHADE: u32 = rgb(0xF3, 0xF5, 0xF8);
/// 白：内容区、输入框、次按钮
pub const PAPER: u32 = rgb(0xFF, 0xFF, 0xFF);
/// 开关关闭态的轨道
pub const TOGGLE_OFF: u32 = rgb(0xD0, 0xD5, 0xDC);

// ── 角色（main.rs 只认这些名字）──

/// 标题栏底 = 侧栏底：连成一片淡色
pub const CAPTION_BG: u32 = SHADE;
/// 标题栏文字
pub const CAPTION_TEXT: u32 = rgb(0x1F, 0x23, 0x29);
/// 侧栏底
pub const SIDEBAR_BG: u32 = SHADE;
/// 品牌蓝：**只给 logo 用**。界面配色里不出现蓝色，但 logo 是品牌资产，
/// 用户 2026-12-21 明确要求不能改色 —— 它保持产品图标原版的深蓝底 + 白字。
pub const BRAND: u32 = rgb(0x06, 0x26, 0x57);
/// 设置窗图标变体 `inklink-settings.ico` 的底板色 = 品牌蓝（`tools/draw-logo.py` 的
/// `SETTINGS_PLATE` 与它逐字一致，单测读 ico 核对）
pub const ICON_PLATE: u32 = BRAND;
/// 图标字形 = 白（品牌蓝上 14.76:1）
pub const ICON_GLYPH: u32 = PAPER;
/// 侧栏导航字 #5B6169（侧栏 5.47 / 悬停底 5.13 / 选中白块 5.98）
pub const SIDEBAR_TEXT: u32 = rgb(0x5B, 0x61, 0x69);
/// 侧栏次要字 #6A717B（侧栏 4.51）：副标题、版本号、禁用导航字
pub const SIDEBAR_MUTED: u32 = rgb(0x6A, 0x71, 0x7B);
/// 侧栏品牌名 = 墨
pub const SIDEBAR_STRONG: u32 = INK;
/// 导航悬停底
pub const SIDEBAR_HOVER: u32 = HOVER;
/// 导航选中底 = 白块：在淡侧栏上靠"更亮"认出来（浅色界面里选中项反过来靠亮一档）。
/// 选中态只靠"白块 + 品牌蓝粗体字"两个信号，不再挂墨滴（用户 2026-12-21 要求去掉）
pub const SIDEBAR_SELECT: u32 = PAPER;
/// 侧栏里的分隔线 #E3E6EB（侧栏 1.09:1）：分组用，装饰性，不承载状态
pub const SIDEBAR_RULE: u32 = rgb(0xE3, 0xE6, 0xEB);
/// 导航悬停字 = 墨
pub const NAV_TEXT_HOVER: u32 = INK;
/// 导航选中字 = 品牌蓝（白块上 14.76:1）—— 和 logo 同一支蓝
pub const NAV_TEXT_SELECT: u32 = BRAND;
/// 内容区（含页脚区）= 白
pub const CONTENT_BG: u32 = PAPER;
/// 设置行块 = 侧栏那个淡色：白底上的一条淡灰圆角条
pub const CARD_BG: u32 = SHADE;
/// 输入框内部 = 白：白底 + 一圈边，靠边认出来（参考图的下拉框就是白底淡边）
pub const FIELD_BG: u32 = PAPER;
/// 次按钮常态面 = 白
pub const BTN_FACE: u32 = PAPER;
/// 浅面上的正文 #1F2329（白 15.78 / 行块 14.45）
pub const TEXT: u32 = INK;
/// 次要字 #5B6169（白 5.98 / 行块 5.47）：卡片里的字段标签、语音页状态行
pub const TEXT_SECONDARY: u32 = rgb(0x5B, 0x61, 0x69);
/// 淡说明 #6A717B（白 4.93 / 行块 4.51）：页说明、生效时机、状态行、卡片说明
pub const TEXT_MUTED: u32 = rgb(0x6A, 0x71, 0x7B);
/// 卡片描边、页脚分隔线 #E3E6EB（装饰线，不是控件边界）
pub const BORDER: u32 = rgb(0xE3, 0xE6, 0xEB);
/// 输入框 / 次按钮 / 开关的描边 #6A6A6A（中性灰，不偏蓝 —— 偏蓝的边在白底上显硬）。
///
/// 这里踩过两个坑：
/// 1. 第一版用 #D9D9E0，白底对比度只有 1.4:1 —— 等于没画边；
/// 2. 改成 #8A8A93（3.24:1）后，在 **125% DPI** 屏幕上被系统按 1.25 倍拉伸，
///    1px 边摊到两行像素、颜色稀释约 20%，实测只剩 2.57:1 —— 又不够了。
///
/// 所以原色要 ≥ 4:1：#6A6A6A 在最浅的次按钮按下面上 4.57:1，稀释后仍 3.20:1。
/// 参考图里控件边很淡（不达 WCAG），我们不能跟着淡 —— 那是无障碍底线。
pub const BORDER_INPUT: u32 = rgb(0x6A, 0x6A, 0x6A);
/// 主色 = 品牌蓝：主按钮、输入框得焦边
pub const ACCENT: u32 = BLUE;
/// 主按钮悬停 #1A53B8（比常态暗一档）
pub const ACCENT_HOVER: u32 = rgb(0x1A, 0x53, 0xB8);
/// 主按钮按下 #16479C（再暗一档，"压到底"）
pub const ACCENT_PRESSED: u32 = rgb(0x16, 0x47, 0x9C);
/// 主按钮字 = 白（蓝上 5.88:1）
pub const PRIMARY_TEXT: u32 = PAPER;
/// 焦点环：主按钮（蓝底）上用白环，浅色面上用深蓝
pub const FOCUS_ON_DARK: u32 = PAPER;
pub const FOCUS_ON_LIGHT: u32 = BLUE_DEEP;
/// 页标题下面那道短横 = 品牌蓝（白上 5.88:1）
pub const RULE: u32 = BLUE;
/// 次按钮悬停面 #F0F2F5
pub const BTN_HOVER: u32 = rgb(0xF0, 0xF2, 0xF5);
/// 次按钮按下面 #EAECEF
pub const BTN_PRESSED: u32 = rgb(0xEA, 0xEC, 0xEF);
/// 幽灵按钮（「全部恢复默认」）：没有描边也没有面，只有字；悬停才垫一层
pub const GHOST_TEXT: u32 = TEXT_SECONDARY;
/// 幽灵按钮悬停面 #E9ECF0
pub const GHOST_HOVER: u32 = HOVER;
/// 开关 / 单选的"选中"面 = 品牌蓝；勾与圆点 = 白
pub const CHECK_ON: u32 = BLUE;
pub const CHECK_GLYPH: u32 = PAPER;
/// 禁用态字与面（2.19:1，WCAG 豁免禁用态，但不能看不见）
pub const DISABLED_TEXT: u32 = rgb(0x9D, 0xA3, 0xAB);
pub const DISABLED_BG: u32 = rgb(0xEC, 0xEE, 0xF1);
/// 错误/危险色 #B42318（白 6.57）。当前没有调用点，留给错误提示
pub const DANGER: u32 = rgb(0xB4, 0x23, 0x18);

// ── 尺寸 ────────────────────────────────────────────────────────
/// 左侧导航栏宽度。参考图里侧栏只占窗口宽的 12% 左右，212 太宽（25%）
pub const SIDEBAR_W: i32 = 180;
/// 内容区左右内边距
pub const CONTENT_PAD: i32 = 28;
/// 卡片内边距（上下左右同值）
pub const CARD_PAD: i32 = 20;
/// 卡片圆角 8px。GDI 的 1px 圆角描边在 8px 上会断口，所以卡片改用 `aa_ring_fill`
/// 自己算覆盖率（见 `main.rs` 的 `paint`）—— 圆角可以放心做到 8。
pub const RADIUS_CARD: i32 = 10;
/// 控件圆角（按钮、输入框）6px
pub const RADIUS_CTL: i32 = 6;
/// 单行控件高度。输入框和按钮同高（32），同一行里才对得齐
pub const H_CTL: i32 = 32;
/// 按钮高度
pub const H_BTN: i32 = 32;
/// 辅助说明的行高
pub const LINE_HELP: i32 = 20;

// ── 字体 ────────────────────────────────────────────────────────
/// 字号等级。px 是 100% DPI 下的字符高度。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// 侧栏品牌字 18px / 600（雅黑）
    Brand,
    /// 侧栏品牌名：朱雀仿宋 24px（没装就退回雅黑 UI 22px / 600）
    BrandSerif,
    /// 页面标题：朱雀仿宋 24px（没装就退回雅黑 UI 22px / 600）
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
    /// 路径、URL、接口地址等技术信息：Consolas 13px（评审 6.2）
    Mono,
}

// 字号台阶：24 的仿宋标题 / 24 仿宋品牌字 / 14 正文 / 12 说明。
// 14px 是 Windows 老界面（9pt 是 13px）之上的一档，中文在雅黑下才不挤。
/// 用哪个字族
#[derive(Clone, Copy, PartialEq)]
enum Face {
    /// 微软雅黑 UI：界面文字
    Ui,
    /// 朱雀仿宋：品牌名与页标题（没装就退回雅黑）
    Serif,
    /// Consolas：路径 / URL / 接口地址
    Mono,
}
const FONT_SPECS: [(i32, i32, Face); 11] = [
    (18, FW_SEMIBOLD as i32, Face::Ui),    // Brand
    (24, FW_NORMAL as i32, Face::Serif),   // BrandSerif（仿宋：品牌名要书卷气）
    (24, FW_NORMAL as i32, Face::Serif),   // Title（仿宋本身就细，不加粗：GDI 的假粗体会糊）
    (14, FW_SEMIBOLD as i32, Face::Ui),    // Section
    (14, FW_NORMAL as i32, Face::Ui),      // Body
    (12, FW_NORMAL as i32, Face::Ui),      // Small
    (14, FW_NORMAL as i32, Face::Ui),      // Nav
    (14, FW_SEMIBOLD as i32, Face::Ui),    // NavBold
    (14, FW_NORMAL as i32, Face::Ui),      // Button
    (14, FW_SEMIBOLD as i32, Face::Ui),    // ButtonBold
    (13, FW_NORMAL as i32, Face::Mono),    // Mono
];
/// 仿宋没装上时，标题退回雅黑 UI 的字号与字重（24px 雅黑太细，22px 600 更接近）
const TITLE_FALLBACK: (i32, i32) = (22, FW_SEMIBOLD as i32);

const FACE_UI: &str = "Microsoft YaHei UI";
/// 等宽字体。路径、URL、接口地址这类技术信息用它，正文里的中文仍走雅黑
const FACE_MONO: &str = "Consolas";
/// 朱雀仿宋（OFL-1.1，随安装包带）的族名。预览版的族名带后缀，和
/// `tsf/src/ai_panel.rs` 的 `FONT_BODY_CHAIN` 同一份清单。
const FACE_SERIF: [&str; 3] = ["朱雀仿宋（预览测试版）", "朱雀仿宋", "Zhuque Fangsong"];
const SERIF_FILE: &str = "ZhuqueFangsong-Regular.ttf";

fn wz(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 把随包的朱雀仿宋**私有**加载进本进程（`FR_PRIVATE`：只本进程可见，不装进系统、
/// 不要管理员）。做法和 AI 预览面板（`tsf/src/ai_panel.rs` 的 `ensure_bundled_font`）一样。
///
/// 找字体文件：exe 同目录的 `fonts\`（安装后就是 `C:\Program Files\inklink\fonts\`）→
/// `%ProgramFiles%\inklink\fonts\`（开发时直接跑 target 下的 exe）。
fn load_bundled_serif() {
    const FR_PRIVATE: u32 = 0x10;
    const FR_NOT_ENUM: u32 = 0x20;
    let mut cands = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    {
        cands.push(dir.join("fonts").join(SERIF_FILE));
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        cands.push(
            std::path::PathBuf::from(pf)
                .join("inklink")
                .join("fonts")
                .join(SERIF_FILE),
        );
    }
    if let Some(p) = cands.into_iter().find(|p| p.is_file()) {
        let w = wz(&p.to_string_lossy());
        // SAFETY: 路径以 0 结尾；返回值 0 = 没加载上，后面的族名探测会退回雅黑
        unsafe { AddFontResourceExW(w.as_ptr(), FR_PRIVATE | FR_NOT_ENUM, std::ptr::null_mut()) };
    }
}

/// 问 GDI"这个族名真的在吗"：建一个字体、选进 DC、读回实际用上的族名。
/// 不在的话 GDI 会悄悄换成别的字体，读回来的名字就对不上。
unsafe fn face_available(face: &str) -> bool {
    let w = wz(face);
    let f = CreateFontW(-20, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, 0, 0, w.as_ptr());
    if f.is_null() {
        return false;
    }
    let hdc = GetDC(std::ptr::null_mut());
    let old = SelectObject(hdc, f as HGDIOBJ);
    let mut buf = [0u16; 64];
    let n = GetTextFaceW(hdc, buf.len() as i32, buf.as_mut_ptr());
    SelectObject(hdc, old);
    ReleaseDC(std::ptr::null_mut(), hdc);
    DeleteObject(f as HGDIOBJ);
    n > 1 && String::from_utf16_lossy(&buf[..(n as usize - 1)]) == face
}

/// 标题用的仿宋族名；`None` = 没装上，标题退回雅黑。
fn serif_face() -> Option<&'static str> {
    static F: OnceLock<Option<&'static str>> = OnceLock::new();
    *F.get_or_init(|| {
        load_bundled_serif();
        FACE_SERIF
            .iter()
            .copied()
            .find(|f| unsafe { face_available(f) })
    })
}

/// 拿一套字体句柄。全进程只建一次，退出时随进程回收（不显式 DeleteObject：
/// 这个窗口是长生命周期的，删了反而要处理"谁先谁后"）。
pub fn font(f: Font) -> HFONT {
    static CACHE: OnceLock<Vec<usize>> = OnceLock::new();
    let v = CACHE.get_or_init(|| {
        let serif = serif_face();
        FONT_SPECS
            .iter()
            .map(|&(px, weight, kind)| unsafe {
                let (px, weight, face) = match (kind, serif) {
                    (Face::Serif, Some(s)) => (px, weight, s),
                    (Face::Serif, None) => (TITLE_FALLBACK.0, TITLE_FALLBACK.1, FACE_UI),
                    (Face::Mono, _) => (px, weight, FACE_MONO),
                    (Face::Ui, _) => (px, weight, FACE_UI),
                };
                let w = wz(face);
                CreateFontW(
                    -px, // 负值 = 字符高度，正值 = 单元格高度（会多出内边距）
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    0,
                    0,
                    w.as_ptr(),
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
// 1. **产品图标** `inklink.ico`（手写 `i` + 墨滴，和浮条第一格是同一份），原样 1:1 贴；
// 2. **墨滴**：图标里 `i` 上那一滴，抽出来当记号用 —— 导航选中项、页标题的"字头点"。
// 墨滴是"圆 + 两条切线收成的尖"这种规则几何，自己算覆盖率做抗锯齿；
// 不碰主 logo 位图（logo 规范不许重绘/改形，这里没动它）。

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

/// 每像素超采样的边长（5×5 = 25 个采样点）。小图形上 4×4 的台阶还看得出来。
const AA: i32 = 5;

/// 一个像素被形状盖住多少（0.0–1.0）。`inside` 收像素内的相对坐标。
fn coverage(x: i32, y: i32, inside: &impl Fn(f32, f32) -> bool) -> f32 {
    let mut hit = 0;
    for sy in 0..AA {
        for sx in 0..AA {
            let px = x as f32 + (sx as f32 + 0.5) / AA as f32;
            let py = y as f32 + (sy as f32 + 0.5) / AA as f32;
            if inside(px, py) {
                hit += 1;
            }
        }
    }
    hit as f32 / (AA * AA) as f32
}

/// 把一小块算好的像素（COLORREF，行优先、自上而下）一次贴到 `(x, y)`。
///
/// 为什么不逐点 `SetPixelV`：一个次按钮四个角要写八十来个点，每个点都是一次 GDI 调用，
/// 整页重画慢一倍，截图（`PrintWindow`）偶尔会抓到画到一半的按钮（有面没字）。
/// 先在内存里把整块算好再一次 `SetDIBitsToDevice`，一个角只要一次调用。
unsafe fn blit(hdc: HDC, x: i32, y: i32, w: i32, h: i32, px: &[u32]) {
    use windows_sys::Win32::Graphics::Gdi::{
        SetDIBitsToDevice, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    if w <= 0 || h <= 0 || px.len() < (w * h) as usize {
        return;
    }
    // 32 位 DIB 的像素是 0x00RRGGBB（内存里 B G R X），COLORREF 是 0x00BBGGRR：换一下 R/B
    let dib: Vec<u32> = px[..(w * h) as usize]
        .iter()
        .map(|c| ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF))
        .collect();
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h, // 负高度 = 自上而下
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..std::mem::zeroed()
    };
    SetDIBitsToDevice(
        hdc,
        x,
        y,
        w as u32,
        h as u32,
        0,
        0,
        0,
        h as u32,
        dib.as_ptr() as *const core::ffi::c_void,
        &bi,
        DIB_RGB_COLORS,
    );
}

/// 墨滴尖到圆心的距离 = 半径 × 这个倍数。量的是 `installer/inklink.png` 上那一滴：
/// 宽约 68、高约 105（512 画布）→ 尖在圆心上方约 2.1r。
const DROP_TIP: f32 = 2.1;

/// 点 `(px, py)`（以圆心为原点，y 向下）在不在半径 `r` 的墨滴里。
/// 墨滴 = 下半个圆 + 从尖顶拉到圆上的两条切线围成的锥。
fn in_drop(px: f32, py: f32, r: f32) -> bool {
    if px * px + py * py <= r * r {
        return true;
    }
    let d = DROP_TIP * r;
    // 切点所在的高度：y = -r²/d（在圆心上方）
    if py > -r * r / d || py < -d {
        return false;
    }
    let tan = r / (d * d - r * r).sqrt();
    px.abs() <= (py + d) * tan
}

/// 一滴墨（产品图标里 `i` 上那一点）：圆心 `(cx, cy)`、半径 `r`，尖朝上。
///
/// 为什么不用 GDI：`Ellipse` / `Polygon` 都没有抗锯齿，几个像素的小形状画出来是台阶。
/// 这里逐像素超采样算覆盖率，再和**已知底色** `bg` 混色后写进去。
/// 整个包围盒（含覆盖率为 0、直接写 `bg` 的像素）在内存里算好后一次贴上，
/// 所以 `bg` 必须是这块区域的实际底色。只适合小形状。
pub unsafe fn ink_drop(hdc: HDC, cx: f32, cy: f32, r: f32, color: u32, bg: u32) {
    let x0 = (cx - r).floor() as i32 - 1;
    let x1 = (cx + r).ceil() as i32 + 1;
    let y0 = (cy - DROP_TIP * r).floor() as i32 - 1;
    let y1 = (cy + r).ceil() as i32 + 1;
    let inside = |px: f32, py: f32| in_drop(px - cx, py - cy, r);
    let mut px = Vec::with_capacity(((x1 - x0) * (y1 - y0)) as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            px.push(mix(bg, color, coverage(x, y, &inside)));
        }
    }
    blit(hdc, x0, y0, x1 - x0, y1 - y0, &px);
}

/// 圆角四个角的开关（位或）：只想圆左边两个角时传 `CORNER_TL | CORNER_BL`。
pub const CORNER_TL: u8 = 1;
pub const CORNER_TR: u8 = 2;
pub const CORNER_BR: u8 = 4;
pub const CORNER_BL: u8 = 8;
pub const CORNER_ALL: u8 = 15;

/// 抗锯齿圆角填充：中间用 `FillRect` 一次铺满，只有四个角的 r×r 小方块逐像素混色。
///
/// 用在**高反差**的地方（深蓝侧栏上的白色索引签、白底上的深蓝主按钮）：GDI 的
/// `RoundRect` 在这种对比下角上是明显的台阶。`bg` 必须是形状外面那层的实际底色。
pub unsafe fn aa_round_fill(hdc: HDC, r: &RECT, radius: i32, color: u32, bg: u32, corners: u8) {
    fill(hdc, r, color);
    let rad = radius.max(0).min((r.right - r.left) / 2).min((r.bottom - r.top) / 2);
    if rad == 0 {
        return;
    }
    let rf = rad as f32;
    // (角的开关, 角方块左上, 圆心)
    let specs = [
        (CORNER_TL, (r.left, r.top), (r.left as f32 + rf, r.top as f32 + rf)),
        (CORNER_TR, (r.right - rad, r.top), (r.right as f32 - rf, r.top as f32 + rf)),
        (CORNER_BR, (r.right - rad, r.bottom - rad), (r.right as f32 - rf, r.bottom as f32 - rf)),
        (CORNER_BL, (r.left, r.bottom - rad), (r.left as f32 + rf, r.bottom as f32 - rf)),
    ];
    for (bit, (bx, by), (cx, cy)) in specs {
        if corners & bit == 0 {
            continue;
        }
        let inside = |px: f32, py: f32| {
            let (dx, dy) = (px - cx, py - cy);
            dx * dx + dy * dy <= rf * rf
        };
        let mut px = Vec::with_capacity((rad * rad) as usize);
        for y in by..by + rad {
            for x in bx..bx + rad {
                px.push(mix(bg, color, coverage(x, y, &inside)));
            }
        }
        blit(hdc, bx, by, rad, rad, &px);
    }
}

/// "1px 描边 + 面"圆角块里一个角像素的颜色。
///
/// `a_outer`：外形（描边外缘）盖住这个像素多少；`a_inner`：内形（面，内缩 1px）盖住多少，
/// 内形在外形里面，所以 `a_inner ≤ a_outer`。像素 = 外面露出的底 + 描边环 + 面，按面积加权：
/// `bg·(1−a_outer) + edge·(a_outer−a_inner) + face·a_inner`。
fn ring_mix(bg: u32, edge: u32, face: u32, a_outer: f32, a_inner: f32) -> u32 {
    let ao = a_outer.clamp(0.0, 1.0);
    let ai = a_inner.clamp(0.0, ao);
    let ch = |s: u32| {
        let v = |c: u32| ((c >> s) & 0xFF) as f32;
        let x = v(bg) * (1.0 - ao) + v(edge) * (ao - ai) + v(face) * ai;
        (x.round().clamp(0.0, 255.0) as u32) & 0xFF
    };
    ch(0) | (ch(8) << 8) | (ch(16) << 16)
}

/// 抗锯齿的"1px 描边 + 面"圆角块（次按钮）。外形 `r`、半径 `radius` 涂 `edge`；
/// 内缩 1px、半径 `radius − 1` 涂 `face`；形状外面是 `bg`（所在层的底色）。
///
/// 为什么不能连调两次 `aa_round_fill`：第二次画内形时，内形覆盖率为 0 的角像素会被写成
/// 实心的描边色，把第一次在外圈混好的抗锯齿盖掉，角上出台阶。这里每个角像素同时算
/// 外形与内形的覆盖率，一次写定。原来用 GDI 的 `RoundRect`，四角露出的是按钮擦背景时的白。
pub unsafe fn aa_bordered_fill(hdc: HDC, r: &RECT, radius: i32, edge: u32, face: u32, bg: u32) {
    fill(hdc, r, edge);
    let inner = RECT {
        left: r.left + 1,
        top: r.top + 1,
        right: r.right - 1,
        bottom: r.bottom - 1,
    };
    fill(hdc, &inner, face);
    let rad = radius.max(1).min((r.right - r.left) / 2).min((r.bottom - r.top) / 2);
    let (ro, ri) = (rad as f32, (rad - 1) as f32);
    // 外形和内形的角圆心是同一个点（内形整体内缩 1px、半径也小 1）
    let specs = [
        ((r.left, r.top), (r.left as f32 + ro, r.top as f32 + ro)),
        ((r.right - rad, r.top), (r.right as f32 - ro, r.top as f32 + ro)),
        ((r.right - rad, r.bottom - rad), (r.right as f32 - ro, r.bottom as f32 - ro)),
        ((r.left, r.bottom - rad), (r.left as f32 + ro, r.bottom as f32 - ro)),
    ];
    for ((bx, by), (cx, cy)) in specs {
        let outer = |px: f32, py: f32| (px - cx).powi(2) + (py - cy).powi(2) <= ro * ro;
        let inner = |px: f32, py: f32| (px - cx).powi(2) + (py - cy).powi(2) <= ri * ri;
        let mut px = Vec::with_capacity((rad * rad) as usize);
        for y in by..by + rad {
            for x in bx..bx + rad {
                let (ao, ai) = (coverage(x, y, &outer), coverage(x, y, &inner));
                px.push(ring_mix(bg, edge, face, ao, ai));
            }
        }
        blit(hdc, bx, by, rad, rad, &px);
    }
}

/// 点 `(px, py)` 到线段 `a`–`b` 的距离是否不超过 `hw`（圆头线段）。
fn in_stroke(px: f32, py: f32, a: (f32, f32), b: (f32, f32), hw: f32) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= 0.0 {
        0.0
    } else {
        (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    let (qx, qy) = (a.0 + dx * t, a.1 + dy * t);
    (px - qx) * (px - qx) + (py - qy) * (py - qy) <= hw * hw
}

/// 抗锯齿的圆头折线（复选框的勾）。`bg` 必须是这块区域的实际底色。
pub unsafe fn aa_stroke(hdc: HDC, pts: &[(f32, f32)], hw: f32, color: u32, bg: u32) {
    if pts.len() < 2 {
        return;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let (ix0, iy0) = ((x0 - hw).floor() as i32 - 1, (y0 - hw).floor() as i32 - 1);
    let (ix1, iy1) = ((x1 + hw).ceil() as i32 + 1, (y1 + hw).ceil() as i32 + 1);
    let segs: Vec<((f32, f32), (f32, f32))> = pts.windows(2).map(|w| (w[0], w[1])).collect();
    let inside = |px: f32, py: f32| segs.iter().any(|&(a, b)| in_stroke(px, py, a, b, hw));
    let mut px = Vec::with_capacity(((ix1 - ix0) * (iy1 - iy0)) as usize);
    for y in iy0..iy1 {
        for x in ix0..ix1 {
            px.push(mix(bg, color, coverage(x, y, &inside)));
        }
    }
    blit(hdc, ix0, iy0, ix1 - ix0, iy1 - iy0, &px);
}

/// 抗锯齿的"描边 + 面"圆盘（单选框）。外形半径 `r` 涂 `edge`，内缩 1px 涂 `face`。
pub unsafe fn aa_disc(hdc: HDC, cx: f32, cy: f32, r: f32, edge: u32, face: u32, bg: u32) {
    let x0 = (cx - r).floor() as i32 - 1;
    let x1 = (cx + r).ceil() as i32 + 1;
    let y0 = (cy - r).floor() as i32 - 1;
    let y1 = (cy + r).ceil() as i32 + 1;
    let ri = (r - 1.0).max(0.0);
    let outer = |px: f32, py: f32| (px - cx) * (px - cx) + (py - cy) * (py - cy) <= r * r;
    let inner = |px: f32, py: f32| (px - cx) * (px - cx) + (py - cy) * (py - cy) <= ri * ri;
    let mut px = Vec::with_capacity(((x1 - x0) * (y1 - y0)) as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            px.push(ring_mix(bg, edge, face, coverage(x, y, &outer), coverage(x, y, &inner)));
        }
    }
    blit(hdc, x0, y0, x1 - x0, y1 - y0, &px);
}

/// 抗锯齿实心圆点（单选框选中时的芯）。
pub unsafe fn aa_dot(hdc: HDC, cx: f32, cy: f32, r: f32, color: u32, bg: u32) {
    let x0 = (cx - r).floor() as i32 - 1;
    let x1 = (cx + r).ceil() as i32 + 1;
    let y0 = (cy - r).floor() as i32 - 1;
    let y1 = (cy + r).ceil() as i32 + 1;
    let inside = |px: f32, py: f32| (px - cx) * (px - cx) + (py - cy) * (py - cy) <= r * r;
    let mut px = Vec::with_capacity(((x1 - x0) * (y1 - y0)) as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            px.push(mix(bg, color, coverage(x, y, &inside)));
        }
    }
    blit(hdc, x0, y0, x1 - x0, y1 - y0, &px);
}

/// 单选框的圆直径（16px，落在 22px 行高里垂直居中）
pub const CHECK_SIDE: i32 = 16;
/// 开关（toggle）的宽高
pub const TOGGLE_W: i32 = 36;
pub const TOGGLE_H: i32 = 20;

/// 开关（参考图里最显眼的那个控件）：开启 = 橙色胶囊 + 白点靠右，关闭 = 灰胶囊 + 白点靠左。
///
/// 复选框那套"方框 + 勾"在设置行里读起来像表单；开关直接表达"开 / 关"，也更像现代桌面应用。
/// 状态仍然存在 `main.rs` 的 `CHECKS` 表里，这里只管画。
pub unsafe fn toggle(hdc: HDC, x: i32, y: i32, on: bool, disabled: bool, bg: u32) {
    let r = RECT {
        left: x,
        top: y,
        right: x + TOGGLE_W,
        bottom: y + TOGGLE_H,
    };
    let track = if disabled {
        DISABLED_BG
    } else if on {
        CHECK_ON
    } else {
        TOGGLE_OFF
    };
    aa_round_fill(hdc, &r, TOGGLE_H / 2, track, bg, CORNER_ALL);
    // 圆点直径 = 轨高 - 4，两侧各留 2px
    let d = TOGGLE_H - 4;
    let cx = if on { x + TOGGLE_W - 2 - d / 2 } else { x + 2 + d / 2 };
    let cy = y + TOGGLE_H / 2;
    let rad = d / 2;
    // 只重算圆点外扩 1px 的包围盒，一个 blit 贴完。
    let x0 = cx - rad - 1;
    let x1 = cx + rad + 1;
    let y0 = cy - rad - 1;
    let y1 = cy + rad + 1;
    let mut px = Vec::with_capacity(((x1 - x0) * (y1 - y0)) as usize);
    for py in y0..y1 {
        for px_ in x0..x1 {
            px.push(knob_pixel(px_, py, x, y, cx as f32, cy as f32, rad as f32, CHECK_GLYPH, track, bg));
        }
    }
    blit(hdc, x0, y0, x1 - x0, y1 - y0, &px);
}

/// 开关圆点的一个像素：底是胶囊面、外面是卡片底，所以做两层混色 ——
/// 先按胶囊形状把 `track` 混到 `bg` 上，再把圆点混到那个结果上。
///
/// 不能像 `aa_dot` 那样把包围盒里没盖到的像素整块刷成 `bg`：圆点贴到胶囊端头时，
/// 那块方框会盖住两端的圆角，把胶囊磨成直边（开启态右端实测被削平、蓝色溢出圆角外）。
// 十个参数读起来差，但每个都是位置坐标/颜色，拆成结构体只会让调用处更啰嗦。
#[allow(clippy::too_many_arguments)]
fn knob_pixel(
    px: i32,
    py: i32,
    x: i32,
    y: i32,
    cx: f32,
    cy: f32,
    rad: f32,
    color: u32,
    track: u32,
    bg: u32,
) -> u32 {
    let cap = TOGGLE_H as f32 / 2.0;
    let (w, h) = (TOGGLE_W as f32, TOGGLE_H as f32);
    // 胶囊 = 到水平中线段（两端各内缩 cap）距离 ≤ cap 的点
    let capsule = |qx: f32, qy: f32| {
        let lx = qx - x as f32;
        let ly = qy - y as f32;
        let spine = lx.clamp(cap, w - cap);
        let (dx, dy) = (lx - spine, ly - h / 2.0);
        dx * dx + dy * dy <= cap * cap
    };
    let dot = |qx: f32, qy: f32| (qx - cx) * (qx - cx) + (qy - cy) * (qy - cy) <= rad * rad;
    let under = mix(bg, track, coverage(px, py, &capsule));
    mix(under, color, coverage(px, py, &dot))
}

/// 自绘复选框：未选 = 纸白面 + 描边；选中 = 品牌蓝面 + 纸白勾。
///
/// 为什么不用原生 `BS_AUTOCHECKBOX`：系统给的是 `#0078D4` 亮蓝方块，
/// 在这套冷蓝里是全窗最跳的一块颜色。勾选/空格/点击仍由按钮自己处理，这里只管画。
pub unsafe fn check_box(hdc: HDC, x: i32, y: i32, on: bool, disabled: bool, bg: u32) {
    let r = RECT {
        left: x,
        top: y,
        right: x + CHECK_SIDE,
        bottom: y + CHECK_SIDE,
    };
    if on {
        let face = if disabled { DISABLED_TEXT } else { CHECK_ON };
        aa_round_fill(hdc, &r, 4, face, bg, CORNER_ALL);
        if disabled {
            return;
        }
        // 勾：两段圆头折线，左短右长，重心压在方框中线偏下
        let (l, t) = (x as f32, y as f32);
        let s = CHECK_SIDE as f32;
        let pts = [
            (l + s * 0.26, t + s * 0.53),
            (l + s * 0.44, t + s * 0.71),
            (l + s * 0.75, t + s * 0.32),
        ];
        aa_stroke(hdc, &pts, 1.35, CHECK_GLYPH, face);
    } else {
        let (edge, face) = if disabled {
            (BORDER, DISABLED_BG)
        } else {
            (BORDER_INPUT, PAPER)
        };
        aa_bordered_fill(hdc, &r, 4, edge, face, bg);
    }
}

/// 自绘单选框：未选 = 白底描边圆；选中 = 橙色实心圆 + 白勾（参考图那样）。
pub unsafe fn radio_box(hdc: HDC, x: i32, y: i32, on: bool, disabled: bool, bg: u32) {
    let cx = x as f32 + CHECK_SIDE as f32 / 2.0;
    let cy = y as f32 + CHECK_SIDE as f32 / 2.0;
    let r = CHECK_SIDE as f32 / 2.0;
    if on {
        let face = if disabled { DISABLED_TEXT } else { CHECK_ON };
        aa_dot(hdc, cx, cy, r, face, bg);
        if !disabled {
            let (l, t) = (x as f32, y as f32);
            let s = CHECK_SIDE as f32;
            let pts = [
                (l + s * 0.26, t + s * 0.53),
                (l + s * 0.44, t + s * 0.71),
                (l + s * 0.75, t + s * 0.32),
            ];
            aa_stroke(hdc, &pts, 1.35, CHECK_GLYPH, face);
        }
    } else {
        let (edge, face) = if disabled {
            (BORDER, DISABLED_BG)
        } else {
            (BORDER_INPUT, PAPER)
        };
        aa_disc(hdc, cx, cy, r, edge, face, bg);
    }
}

/// 抗锯齿的"描边 + 面"圆角块，描边宽度可变（输入框：常态 1px、得焦 2px）。
///
/// 和 `aa_bordered_fill` 是同一套算法，只是 `width` 不写死 1。输入框用它的理由：
/// EDIT 子窗口在矩形里内缩了 6/4px，四个角完全由父窗口画，所以圆角不会像
/// `SetWindowRgn` 那样把字裁成锯齿；直角输入框放在圆角卡片里本来就不成套。
pub unsafe fn aa_ring_fill(
    hdc: HDC,
    r: &RECT,
    radius: i32,
    width: i32,
    edge: u32,
    face: u32,
    bg: u32,
) {
    let w = width.max(1);
    fill(hdc, r, edge);
    let inner = RECT {
        left: r.left + w,
        top: r.top + w,
        right: r.right - w,
        bottom: r.bottom - w,
    };
    fill(hdc, &inner, face);
    let rad = radius.max(w).min((r.right - r.left) / 2).min((r.bottom - r.top) / 2);
    let (ro, ri) = (rad as f32, (rad - w) as f32);
    // 外形和内形的角圆心是同一个点（内形整体内缩 w、半径也小 w）
    let specs = [
        ((r.left, r.top), (r.left as f32 + ro, r.top as f32 + ro)),
        ((r.right - rad, r.top), (r.right as f32 - ro, r.top as f32 + ro)),
        ((r.right - rad, r.bottom - rad), (r.right as f32 - ro, r.bottom as f32 - ro)),
        ((r.left, r.bottom - rad), (r.left as f32 + ro, r.bottom as f32 - ro)),
    ];
    for ((bx, by), (cx, cy)) in specs {
        let outer = |px: f32, py: f32| (px - cx).powi(2) + (py - cy).powi(2) <= ro * ro;
        let inner = |px: f32, py: f32| (px - cx).powi(2) + (py - cy).powi(2) <= ri * ri;
        let mut px = Vec::with_capacity((rad * rad) as usize);
        for y in by..by + rad {
            for x in bx..bx + rad {
                px.push(ring_mix(bg, edge, face, coverage(x, y, &outer), coverage(x, y, &inner)));
            }
        }
        blit(hdc, bx, by, rad, rad, &px);
    }
}

/// 带 1px 描边的圆角面（卡片）：一次 `RoundRect`，画笔描边、刷子填面。
///
/// 填和描在同一次光栅化里完成，角上不会在面和边之间漏出底色。卡片边和卡片面反差很低，
/// GDI 不抗锯齿看不出来，所以这里不自己算覆盖率。
pub unsafe fn round_box(hdc: HDC, r: &RECT, radius: i32, face: u32, edge: u32) {
    let pen = CreatePen(PS_SOLID, 1, edge);
    let br = CreateSolidBrush(face);
    let old_pen = SelectObject(hdc, pen as HGDIOBJ);
    let old_br = SelectObject(hdc, br as HGDIOBJ);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(hdc, old_br);
    SelectObject(hdc, old_pen);
    DeleteObject(br as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);
}

/// 图标取自哪个文件。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconSource {
    /// 设置窗变体 `inklink-settings.ico`（深海蓝底板 + 冰蓝字形，logo-usage.md 1.1e）
    Settings,
    /// 原版产品图标 `inklink.ico`（品牌蓝底板 + 白字形）：变体缺失时的回退
    Original,
}

/// 按优先级列出图标文件的候选位置。
///
/// 安装后两个 ico 都和 `inklink-settings.exe` 同在 `C:\Program Files\inklink\`。
/// 开发时直接跑 `settings\target\release\` 下的 exe，同目录没有，就往上 1–4 层找仓库里的
/// `installer\`。变体全部排在原版前面：只要变体能用，就不会拿到原版。
pub fn icon_candidates(exe_dir: &std::path::Path) -> Vec<(std::path::PathBuf, IconSource)> {
    let mut out = Vec::with_capacity(10);
    for (name, src) in [
        ("inklink-settings.ico", IconSource::Settings),
        ("inklink.ico", IconSource::Original),
    ] {
        out.push((exe_dir.join(name), src));
        out.extend(
            exe_dir
                .ancestors()
                .skip(1)
                .take(4)
                .map(|d| (d.join("installer").join(name), src)),
        );
    }
    out
}

/// 按边长取图标的一帧（结果按边长缓存）。依次试候选：文件存在、`LoadImageW` 也成功才算数，
/// 所以变体文件损坏或是空文件时自然落到原版；全都不行返回 `None`，调用方跳过不画。
///
/// **必须按要画的尺寸要帧**（浮条踩过：传 `0, 0` 拿到的是第一帧 16px，再拉大就糊）。
/// ICO 里有 16/20/24/32/40/48/64/128/256 九档，都是各自原生渲染的。
pub fn brand_icon(side: i32) -> Option<(HICON, IconSource)> {
    /// (边长, 取到的句柄与来源)；句柄存成 isize，HICON 是裸指针、不能放进 static
    type IconCache = Vec<(i32, Option<(isize, IconSource)>)>;
    static CACHE: Mutex<IconCache> = Mutex::new(Vec::new());
    let mut c = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((_, hit)) = c.iter().find(|(s, _)| *s == side) {
        return hit.map(|(h, src)| (h as HICON, src));
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let found = dir.and_then(|dir| {
        icon_candidates(&dir)
            .into_iter()
            .filter(|(p, _)| p.is_file())
            .find_map(|(p, src)| {
                let w = wz(&p.to_string_lossy());
                // SAFETY: 路径以 0 结尾；失败返回空句柄，换下一个候选
                let h = unsafe {
                    LoadImageW(std::ptr::null_mut(), w.as_ptr(), IMAGE_ICON, side, side, LR_LOADFROMFILE)
                };
                (!h.is_null()).then_some((h as isize, src))
            })
    });
    c.push((side, found));
    found.map(|(h, src)| (h as HICON, src))
}

/// 把图标 1:1 贴在 `(x, y)`。`side` 必须是 ICO 里有的一档，否则系统会缩放、变糊。
///
/// `DrawIconEx` 按直通 alpha 混合：设置窗变体圆角处的半透明像素 RGB 就是深海蓝，
/// 贴在深海蓝侧栏上结果仍是深海蓝，不需要裁剪区（原版是预乘色，贴同色底会出暗边）。
pub unsafe fn draw_icon(hdc: HDC, x: i32, y: i32, side: i32, h: HICON) {
    DrawIconEx(hdc, x, y, h, side, side, 0, std::ptr::null_mut(), DI_NORMAL);
}

// ── 层 ──────────────────────────────────────────────────────────
//
// 一块底色统一的区域。子控件的背景刷子、字底，自绘按钮的抗锯齿圆角、墨滴的混色底，
// 全都按"它落在哪一层"取颜色 —— 原来一律按纯白画，内容区一换色就到处是白块、白边。

/// 设置窗的四层，由深到浅。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    /// 左栏（深海蓝）：导航按钮
    Sidebar,
    /// 内容区（浅冰）：页标题、页说明、生效时机、状态行、页脚按钮、选中索引签
    Content,
    /// 卡片面（霜白）：卡片里的标签、说明、复选框、单选、只读行、小按钮
    Card,
    /// 输入框内部（纸白）：可编辑的 EDIT（含被禁用的）
    Field,
}

/// 那一层的底色。
pub const fn layer_bg(l: Layer) -> u32 {
    match l {
        Layer::Sidebar => SIDEBAR_BG,
        Layer::Content => CONTENT_BG,
        Layer::Card => CARD_BG,
        Layer::Field => FIELD_BG,
    }
}

/// 每层一把刷子，全进程只建一次（`WM_CTLCOLOR*` 的返回值、窗口类背景）。
pub fn layer_brush(l: Layer) -> HBRUSH {
    static B: OnceLock<[usize; 4]> = OnceLock::new();
    let all = B.get_or_init(|| {
        [Layer::Sidebar, Layer::Content, Layer::Card, Layer::Field]
            .map(|x| unsafe { CreateSolidBrush(layer_bg(x)) as usize })
    });
    all[l as usize] as HBRUSH
}

/// 页内控件落在哪一层。建控件时就定下来（卡片的范围是 `Form::begin`/`end` 之间），
/// 不在 `WM_CTLCOLOR*` 里按坐标猜。
///
/// 可编辑 EDIT（含被禁用的）→ 输入框；其余在卡片里 → 卡片，在卡片外 → 内容区。
/// 只读 EDIT（路径、网址）不是输入框，没有描边，跟所在那层同色。
pub fn layer_for(class: &str, readonly: bool, in_card: bool) -> Layer {
    match (class, readonly, in_card) {
        ("EDIT", false, _) => Layer::Field,
        (_, _, true) => Layer::Card,
        _ => Layer::Content,
    }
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

    /// 界面上实际出现的每一组"前景 × 它所在的底"，以及阈值。
    ///
    /// 这不是"设计偏好"，是硬闸门 —— 谁调淡一档、或者把字挪到另一层上，这里先红。
    /// 阈值：正文与说明 4.5（WCAG AA）；主按钮字 7.0；焦点环与墨滴这类图形 3.0（1.4.11）；
    /// 禁用态 2.0（WCAG 豁免禁用态，但不能看不见）；图标字形 4.5。
    const COMBOS: &[(&str, u32, u32, f32)] = &[
        // 文字 ≥ 4.5
        ("导航字 / 侧栏", SIDEBAR_TEXT, SIDEBAR_BG, 4.5),
        ("导航字 / 侧栏悬停底", SIDEBAR_TEXT, SIDEBAR_HOVER, 4.5),
        ("导航字 / 选中白块", SIDEBAR_TEXT, SIDEBAR_SELECT, 4.5),
        ("导航悬停字 / 侧栏悬停底", NAV_TEXT_HOVER, SIDEBAR_HOVER, 4.5),
        ("导航选中字 / 选中白块", NAV_TEXT_SELECT, SIDEBAR_SELECT, 4.5),
        ("副标题与版本号 / 侧栏", SIDEBAR_MUTED, SIDEBAR_BG, 4.5),
        ("品牌名 / 侧栏", SIDEBAR_STRONG, SIDEBAR_BG, 4.5),
        ("标题栏文字 / 标题栏", CAPTION_TEXT, CAPTION_BG, 4.5),
        ("页标题 / 内容区", TEXT, CONTENT_BG, 4.5),
        ("正文 / 内容区", TEXT, CONTENT_BG, 4.5),
        ("次要字 / 内容区", TEXT_SECONDARY, CONTENT_BG, 4.5),
        ("淡说明 / 内容区", TEXT_MUTED, CONTENT_BG, 4.5),
        ("正文 / 行块", TEXT, CARD_BG, 4.5),
        ("次要字 / 行块", TEXT_SECONDARY, CARD_BG, 4.5),
        ("淡说明 / 行块", TEXT_MUTED, CARD_BG, 4.5),
        ("正文 / 输入框", TEXT, FIELD_BG, 4.5),
        ("次按钮字 / 常态面", TEXT, BTN_FACE, 4.5),
        ("次按钮字 / 悬停面", TEXT, BTN_HOVER, 4.5),
        ("次按钮字 / 按下面", TEXT, BTN_PRESSED, 4.5),
        ("幽灵按钮字 / 内容区", GHOST_TEXT, CONTENT_BG, 4.5),
        ("幽灵按钮字 / 悬停面", GHOST_TEXT, GHOST_HOVER, 4.5),
        ("开关圆点 / 开启轨道", CHECK_GLYPH, CHECK_ON, 3.0),
        ("危险色 / 内容区", DANGER, CONTENT_BG, 4.5),
        // 主按钮字 ≥ 4.5：品牌蓝 #1F5FD0 白字 5.82:1，够 WCAG AA 正文，
        // 到不了 AAA 的 7:1 —— 用户指定了这枚明快蓝，配色以品牌为准。
        ("主按钮字 / 常态", PRIMARY_TEXT, ACCENT, 4.5),
        ("主按钮字 / 悬停", PRIMARY_TEXT, ACCENT_HOVER, 4.5),
        ("主按钮字 / 按下", PRIMARY_TEXT, ACCENT_PRESSED, 4.5),
        // 焦点环、墨滴、短横这类图形 ≥ 3.0
        ("焦点环 / 主按钮常态", FOCUS_ON_DARK, ACCENT, 3.0),
        ("焦点环 / 主按钮悬停", FOCUS_ON_DARK, ACCENT_HOVER, 3.0),
        ("焦点环 / 主按钮按下", FOCUS_ON_DARK, ACCENT_PRESSED, 3.0),
        ("焦点环 / 次按钮常态", FOCUS_ON_LIGHT, BTN_FACE, 3.0),
        ("焦点环 / 次按钮悬停", FOCUS_ON_LIGHT, BTN_HOVER, 3.0),
        ("焦点环 / 次按钮按下面", FOCUS_ON_LIGHT, BTN_PRESSED, 3.0),
        ("标题短横 / 内容区", RULE, CONTENT_BG, 3.0),
        // 禁用 ≥ 2.0
        ("禁用字 / 禁用面", DISABLED_TEXT, DISABLED_BG, 2.0),
        // 装饰线 ≥ 1.0
        ("侧栏分隔线 / 侧栏", SIDEBAR_RULE, SIDEBAR_BG, 1.0),
        // 图标字形 ≥ 4.5
        ("图标字形 / 图标底板", ICON_GLYPH, ICON_PLATE, 4.5),
    ];

    #[test]
    fn 每组前景与底色都过线() {
        let bad: Vec<String> = COMBOS
            .iter()
            .filter_map(|&(name, fg, bg, min)| {
                let r = contrast(fg, bg);
                (r < min).then(|| format!("{name}：{} / {} 只有 {r:.2}:1，要 {min}", hex(fg), hex(bg)))
            })
            .collect();
        assert!(bad.is_empty(), "对比度不够：{bad:#?}");
    }

    /// 品牌蓝只当图形用：它不许以"文字"的身份出现在 `COMBOS` 里（阈值必须是 3.0，不是 4.5）。
    /// 要当文字得用深蓝 `BLUE_DEEP`（白底 5.5:1）。
    #[test]
    fn 品牌蓝只当图形用() {
        for &(name, fg, _, min) in COMBOS {
            if fg == BLUE {
                assert_eq!(min, 3.0, "{name}：品牌蓝被当成了文字（阈值 {min}，图形才是 3.0）");
            }
        }
        assert!(!include_str!("main.rs").contains("theme::BLUE"), "main.rs 直接用了 theme::BLUE");
    }

    #[test]
    fn 颜色分量别写反() {
        // COLORREF 是 0x00BBGGRR：写反了会得到"红色变蓝色"这种灾难
        assert_eq!(rgb(0x1F, 0x23, 0x29), 0x00_29_23_1F);
        assert_eq!(ACCENT, 0x00_D0_5F_1F, "主色应是品牌蓝 #1F5FD0");
        assert_eq!((ACCENT & 0xFF) as u8, 0x1F, "品牌蓝的 R 通道是 0x1F");
        assert_eq!(((ACCENT >> 16) & 0xFF) as u8, 0xD0, "品牌蓝的 B 通道是 0xD0");
        assert_eq!(BLUE, 0x00_D0_5F_1F, "品牌蓝 #1F5FD0");
        assert_eq!(BLUE_DEEP, 0x00_A6_4A_17, "深蓝 #174AA6");
    }

    /// 输入框、次按钮的描边是"控件边界"，WCAG 1.4.11 要求 ≥ 3:1。
    /// 这条断言就是防止有人为了"看起来更淡"把边调回去。
    /// 控件边界。为什么不只要求 3:1：本机是 125% DPI，DPI 非感知的窗口会被系统
    /// 按 1.25 倍拉伸，1px 线摊到两行、颜色约稀释 20%，3.24:1 会掉到 2.57:1。
    /// 所以按 4:1 要求原始色，缩放后仍守住 3:1。
    #[test]
    fn 控件边界缩放后仍过_3比1() {
        let lines: &[(&str, u32, u32)] = &[
            ("输入框描边 / 卡片", BORDER_INPUT, CARD_BG),
            ("输入框描边 / 内容区", BORDER_INPUT, CONTENT_BG),
            ("输入框描边 / 输入框内", BORDER_INPUT, FIELD_BG),
            ("复选框描边 / 卡片", BORDER_INPUT, CARD_BG),
            ("次按钮描边 / 悬停面", BORDER_INPUT, BTN_HOVER),
            ("次按钮描边 / 按下面", BORDER_INPUT, BTN_PRESSED),
            ("输入框得焦边 / 卡片", ACCENT, CARD_BG),
            ("输入框得焦边 / 输入框内", ACCENT, FIELD_BG),
        ];
        for &(name, line, bg) in lines {
            let r = contrast(line, bg);
            assert!(r >= 4.0, "{name} 只有 {r:.2}:1，125% 缩放下会低于 3:1");
            // 125% DPI 把 1px 线摊开、颜色往底色稀释约 20%，稀释后仍要 ≥ 3:1
            let diluted = contrast(mix(line, bg, 0.2), bg);
            assert!(diluted >= 3.0, "{name} 稀释后只有 {diluted:.2}:1");
        }
    }

    #[test]
    fn 对比度算得对() {
        // 黑白 = 21:1，同色 = 1:1，这是 WCAG 的两个锚点
        let (a, b) = (contrast(0x00_FF_FF_FF, 0x00_00_00_00), contrast(0x00_12_34_56, 0x00_12_34_56));
        assert!((a - 21.0).abs() < 0.05, "黑白对比度 {a}");
        assert!((b - 1.0).abs() < 0.001, "同色对比度 {b}");
    }

    // ── 冷蓝色阶修复的闸门（settings-cold-blue-visual-fix）────────────

    const PURE_WHITE: u32 = rgb(0xFF, 0xFF, 0xFF);

    /// 标题栏与侧栏**同色**（连成一片淡色）；图标是品牌蓝底 + 白字。
    #[test]
    fn 标题栏与侧栏同色_图标保持品牌色() {
        assert_eq!(CAPTION_BG, SIDEBAR_BG, "标题栏与侧栏要连成一片");
        // logo 是品牌资产：底板品牌蓝 #062657 + 白字，不许跟着界面配色改
        assert_eq!(ICON_PLATE, rgb(0x06, 0x26, 0x57), "图标底板必须是品牌蓝");
        assert_eq!(ICON_GLYPH, PAPER, "图标字形必须是白");
    }

    /// 面的亮度：悬停 < 侧栏 = 行块 < 白（内容区、选中白块、输入框）。
    ///
    /// 参考图里选中的导航项是一块**白**：在淡侧栏上靠"更亮"认出来。
    #[test]
    fn 色阶由深到浅逐层递进() {
        assert!(luma(SIDEBAR_HOVER) < luma(SIDEBAR_BG), "悬停底没有比侧栏深一档");
        assert_eq!(SIDEBAR_BG, CARD_BG, "侧栏与设置行块应是同一个淡色");
        assert!(luma(SIDEBAR_BG) < luma(SIDEBAR_SELECT), "选中白块没有比侧栏亮");
        assert_eq!(CONTENT_BG, PURE_WHITE, "内容区应是纯白");
        assert_eq!(FIELD_BG, PURE_WHITE, "输入框应是白底（靠一圈边认出来）");
        assert_eq!(SIDEBAR_SELECT, PURE_WHITE, "选中的导航项应是一块白");
    }

    /// 控件按所在层取底色：12 种输入逐一对手写期望表（不是用 layer_for 自己算期望）。
    #[test]
    fn 控件按所在层取底色() {
        use Layer::*;
        let cases: &[(&str, bool, bool, Layer)] = &[
            // (类名, 只读, 在卡片里, 期望层)
            ("EDIT", false, true, Field),
            ("EDIT", false, false, Field),
            ("EDIT", true, true, Card),
            ("EDIT", true, false, Content),
            ("STATIC", false, true, Card),
            ("STATIC", false, false, Content),
            ("STATIC", true, true, Card),
            ("STATIC", true, false, Content),
            ("BUTTON", false, true, Card),
            ("BUTTON", false, false, Content),
            ("BUTTON", true, true, Card),
            ("BUTTON", true, false, Content),
        ];
        for &(class, ro, card, want) in cases {
            assert_eq!(layer_for(class, ro, card), want, "{class} 只读={ro} 在卡片={card}");
        }
        assert_eq!(layer_bg(Sidebar), SIDEBAR_BG);
        assert_eq!(layer_bg(Content), CONTENT_BG);
        assert_eq!(layer_bg(Card), CARD_BG);
        assert_eq!(layer_bg(Field), FIELD_BG);
    }

    /// 次按钮圆角的混色：四个锚点 + 整张网格都落在三色的范围里，且外圈不被描边色吃掉。
    #[test]
    fn 描边圆角的混色不吃掉外圈() {
        let (bg, edge, face) = (CARD_BG, BORDER_INPUT, BTN_FACE);
        assert_eq!(ring_mix(bg, edge, face, 0.0, 0.0), bg);
        assert_eq!(ring_mix(bg, edge, face, 1.0, 0.0), edge);
        assert_eq!(ring_mix(bg, edge, face, 1.0, 1.0), face);
        assert_eq!(ring_mix(bg, edge, face, 0.3, 0.0), mix(bg, edge, 0.3));
        assert_ne!(ring_mix(bg, edge, face, 0.3, 0.0), edge, "外圈半覆盖的像素被写成了实心描边色");
        let mut n = 0;
        for i in 0..=10 {
            for j in 0..=i {
                let (ao, ai) = (i as f32 / 10.0, j as f32 / 10.0);
                let c = ring_mix(bg, edge, face, ao, ai);
                for s in [0, 8, 16] {
                    let v = |x: u32| (x >> s) & 0xFF;
                    let lo = v(bg).min(v(edge)).min(v(face));
                    let hi = v(bg).max(v(edge)).max(v(face));
                    assert!((lo..=hi).contains(&v(c)), "ao={ao} ai={ai} 通道 {s} 越界");
                }
                n += 1;
            }
        }
        assert_eq!(n, 66);
    }

    /// 圆头折线的判定：线段上、端点外（圆头）、远处，三种位置。
    #[test]
    fn 圆头线段的判定() {
        let (a, b) = ((0.0f32, 0.0f32), (10.0f32, 0.0f32));
        assert!(in_stroke(5.0, 0.0, a, b, 1.0), "线段中点");
        assert!(in_stroke(5.0, 0.9, a, b, 1.0), "半宽内");
        assert!(!in_stroke(5.0, 1.2, a, b, 1.0), "半宽外");
        assert!(in_stroke(-0.8, 0.0, a, b, 1.0), "端点外 0.8 仍被圆头盖住");
        assert!(!in_stroke(-1.2, 0.0, a, b, 1.0), "端点外 1.2 不该被盖住");
        // 零长线段退化成圆点，不能除零
        assert!(in_stroke(0.0, 0.0, a, a, 1.0));
    }

    /// 圆盘 / 圆点 / 折线三样新原语画出来的像素：形状内是前景，形状外正好是底色。
    #[test]
    fn 抗锯齿原语不越界() {
        let bg = CONTENT_BG;
        // 半径 8 的圆盘：圆心在像素 (20,20) 中心，点 (20,20) 在盘内、点 (30,20) 在盘外
        let outer = |px: f32, py: f32| (px - 20.5f32).powi(2) + (py - 20.5f32).powi(2) <= 64.0;
        assert!(outer(20.5, 20.5));
        assert!(!outer(30.5, 20.5));
        assert_eq!(mix(bg, ACCENT, coverage(20, 20, &outer)), ACCENT, "盘内应是实心前景");
        assert_eq!(mix(bg, ACCENT, coverage(30, 20, &outer)), bg, "盘外应正好是底色");
    }

    /// 图标候选：变体（同目录 → 往上 1–4 层的 installer）全部排在原版前面。期望表手写。
    #[test]
    fn 图标候选路径按变体到原版的顺序() {
        use std::path::PathBuf;
        use IconSource::*;
        let want: Vec<(PathBuf, IconSource)> = [
            (r"C:\a\b\c\d\e\inklink-settings.ico", Settings),
            (r"C:\a\b\c\d\installer\inklink-settings.ico", Settings),
            (r"C:\a\b\c\installer\inklink-settings.ico", Settings),
            (r"C:\a\b\installer\inklink-settings.ico", Settings),
            (r"C:\a\installer\inklink-settings.ico", Settings),
            (r"C:\a\b\c\d\e\inklink.ico", Original),
            (r"C:\a\b\c\d\installer\inklink.ico", Original),
            (r"C:\a\b\c\installer\inklink.ico", Original),
            (r"C:\a\b\installer\inklink.ico", Original),
            (r"C:\a\installer\inklink.ico", Original),
        ]
        .into_iter()
        .map(|(p, s)| (PathBuf::from(p), s))
        .collect();
        assert_eq!(icon_candidates(std::path::Path::new(r"C:\a\b\c\d\e")), want);
    }

    /// COLORREF 打成 #RRGGBB，失败信息里好认。
    fn hex(c: u32) -> String {
        format!("#{:02X}{:02X}{:02X}", c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF)
    }

    /// 色板只有三个色相：中性淡灰（不带色相）、墨、中性灰字，**外加一个蓝**。
    ///
    /// 2026-12-20 到 21 试了六版（深蓝、墨黑、暖灰），用户每版都嫌丑。第七版照搜狗参考图
    /// 重做：全白 + 极淡中性底 + 一个高饱和蓝。这条断言防止哪天又调回带色相的底色。
    #[test]
    fn 底色不带色相_只有蓝一处彩色() {
        const NEUTRAL: &[(&str, u32)] = &[
            ("HOVER", HOVER),
            ("SHADE", SHADE),
            ("TOGGLE_OFF", TOGGLE_OFF),
            ("CAPTION_BG", CAPTION_BG),
            ("SIDEBAR_BG", SIDEBAR_BG),
            ("SIDEBAR_HOVER", SIDEBAR_HOVER),
            ("SIDEBAR_SELECT", SIDEBAR_SELECT),
            ("SIDEBAR_RULE", SIDEBAR_RULE),
            ("CONTENT_BG", CONTENT_BG),
            ("CARD_BG", CARD_BG),
            ("FIELD_BG", FIELD_BG),
            ("BTN_FACE", BTN_FACE),
            ("BTN_HOVER", BTN_HOVER),
            ("BTN_PRESSED", BTN_PRESSED),
            ("GHOST_HOVER", GHOST_HOVER),
            ("DISABLED_BG", DISABLED_BG),
        ];
        // 中性 = 三个通道相差不超过 8（不带色相）
        let tinted: Vec<String> = NEUTRAL
            .iter()
            .filter(|(_, c)| *c != PAPER)
            .filter(|(_, c)| {
                let (r, g, b) = ((c & 0xFF) as i32, ((c >> 8) & 0xFF) as i32, ((c >> 16) & 0xFF) as i32);
                (r - g).abs() > 8 || (g - b).abs() > 8
            })
            .map(|(n, c)| format!("{n}={}", hex(*c)))
            .collect();
        assert!(tinted.is_empty(), "这些底色带了色相（要中性，三通道差 ≤ 8）：{tinted:?}");

        // 文字色也必须中性
        const TEXTISH: &[(&str, u32)] = &[
            ("INK", INK),
            ("CAPTION_TEXT", CAPTION_TEXT),
            ("SIDEBAR_TEXT", SIDEBAR_TEXT),
            ("SIDEBAR_MUTED", SIDEBAR_MUTED),
            ("SIDEBAR_STRONG", SIDEBAR_STRONG),
            ("TEXT", TEXT),
            ("TEXT_SECONDARY", TEXT_SECONDARY),
            ("TEXT_MUTED", TEXT_MUTED),
            ("BORDER", BORDER),
            ("BORDER_INPUT", BORDER_INPUT),
            ("DISABLED_TEXT", DISABLED_TEXT),
        ];
        let tinted_text: Vec<String> = TEXTISH
            .iter()
            .filter(|(_, c)| {
                let (r, g, b) = ((c & 0xFF) as i32, ((c >> 8) & 0xFF) as i32, ((c >> 16) & 0xFF) as i32);
                (r - g).abs() > 10 || (g - b).abs() > 10
            })
            .map(|(n, c)| format!("{n}={}", hex(*c)))
            .collect();
        assert!(tinted_text.is_empty(), "这些文字色带了色相（要中性）：{tinted_text:?}");
    }

    /// 标题栏颜色取自色板。
    ///
    /// 2026-12-16 的"决定 3"是"标题栏退回系统默认、不改色"。2026-12-20 用户圈出标题栏说丑
    /// —— 白色系统标题栏接深蓝侧栏，中间还有一条 3px 深色过渡带 —— 决定推翻。
    /// 现在用 DWM 属性涂成侧栏色；旧系统认不了 `DWMWA_CAPTION_COLOR` 时退回 immersive dark mode。
    /// 这条只钉住"颜色从色板取"，不钉死用哪个属性。
    #[test]
    fn 标题栏颜色取自色板() {
        let src = include_str!("main.rs");
        if src.contains("DwmSetWindowAttribute") {
            assert!(
                src.contains("theme::CAPTION_BG") && src.contains("theme::CAPTION_TEXT"),
                "标题栏的颜色没从色板取（要 CAPTION_BG + CAPTION_TEXT）"
            );
        }
    }

    /// 颜色只在 theme.rs 定义，业务代码不写颜色字面量。
    #[test]
    fn 业务代码不写颜色字面量() {
        assert!(!include_str!("main.rs").contains("theme::rgb("), "main.rs 里写了颜色字面量");
    }

    /// 读 ICO 里每一帧：(边长, 像素)。PNG 帧（256 档）的像素记 `None`；
    /// 32 位 DIB 帧按从上到下的顺序给出 `[b, g, r, a]`。不引依赖，只认本仓库生成器写出的格式。
    fn ico_dib_frames(bytes: &[u8]) -> Vec<(u32, Option<Vec<[u8; 4]>>)> {
        let u16_at = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]) as usize;
        let u32_at = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]) as usize;
        let count = u16_at(4);
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let e = 6 + i * 16;
            let side = if bytes[e] == 0 { 256 } else { bytes[e] as u32 };
            let off = u32_at(e + 12);
            if bytes[off..].starts_with(b"\x89PNG") {
                out.push((side, None));
                continue;
            }
            let bits = u16_at(off + 14);
            assert_eq!(bits, 32, "第 {i} 帧不是 32 位 DIB");
            let s = side as usize;
            let px = off + 40;
            let mut rows = Vec::with_capacity(s * s);
            for y in 0..s {
                let row = px + (s - 1 - y) * s * 4; // DIB 自下而上
                for x in 0..s {
                    let p = row + x * 4;
                    rows.push([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]]);
                }
            }
            out.push((side, Some(rows)));
        }
        out
    }

    /// 设置窗图标变体的路径（仓库里的生成物）。
    fn settings_ico() -> Vec<u8> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("installer")
            .join("inklink-settings.ico");
        std::fs::read(&p).unwrap_or_else(|e| panic!("读不到 {}：{e}", p.display()))
    }

    // 色板里的两档：ico 由 tools/draw-logo.py 的 SETTINGS_PLATE / SETTINGS_INK 生成，必须对得上
    const T_PLATE: u32 = ICON_PLATE;
    const T_GLYPH: u32 = ICON_GLYPH;

    /// 像素颜色到线段 a–b 的距离是否每通道都在 `tol` 以内（"只是 a 和 b 按覆盖率混出来的"）。
    fn on_segment(p: [u8; 3], a: u32, b: u32, tol: f32) -> bool {
        let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f32;
        let (a3, b3) = ([ch(a, 0), ch(a, 8), ch(a, 16)], [ch(b, 0), ch(b, 8), ch(b, 16)]);
        let d = [b3[0] - a3[0], b3[1] - a3[1], b3[2] - a3[2]];
        let pp = [p[0] as f32 - a3[0], p[1] as f32 - a3[1], p[2] as f32 - a3[2]];
        let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let t = ((pp[0] * d[0] + pp[1] * d[1] + pp[2] * d[2]) / len2).clamp(0.0, 1.0);
        (0..3).all(|i| (a3[i] + d[i] * t - p[i] as f32).abs() <= tol)
    }

    fn px_color(p: [u8; 4]) -> u32 {
        rgb(p[2], p[1], p[0])
    }

    /// 设置窗图标：九档齐全；不透明像素只有"底板色—冰蓝"的混色；字形里有正冰蓝；左侧中部是底板。
    #[test]
    fn 设置窗图标九档齐全且配色取自色板() {
        let bytes = settings_ico();
        let frames = ico_dib_frames(&bytes);
        let sides: Vec<u32> = frames.iter().map(|(s, _)| *s).collect();
        assert_eq!(sides, vec![16, 20, 24, 32, 40, 48, 64, 128, 256], "ICO 档位不对");
        for (side, px) in &frames {
            let Some(px) = px else { continue };
            let s = *side as usize;
            let mut glyph_hits = 0;
            for (i, p) in px.iter().enumerate() {
                if p[3] != 255 {
                    continue;
                }
                assert!(
                    on_segment([p[2], p[1], p[0]], T_PLATE, T_GLYPH, 2.0),
                    "{side} 档 ({}, {}) 像素 {:06X} 不在底板—冰蓝混色线上",
                    i % s,
                    i / s,
                    px_color(*p)
                );
                let g = [T_GLYPH & 0xFF, (T_GLYPH >> 8) & 0xFF, (T_GLYPH >> 16) & 0xFF];
                if (0..3).all(|k| (p[2 - k] as i32 - g[k] as i32).abs() <= 2) {
                    glyph_hits += 1;
                }
            }
            assert!(glyph_hits > 0, "{side} 档里找不到冰蓝字形");
            let probe = px[(s / 2) * s + s * 6 / 64];
            assert_eq!(px_color(probe), T_PLATE, "{side} 档左侧中部不是底板色");
        }
    }

    /// 半透明像素（只在四个圆角）的 RGB 必须正好是底板色：直通 alpha，
    /// 不能像原版那样写成预乘色（贴在同色深海蓝上会出一圈暗边）。
    #[test]
    fn 设置窗图标边缘没有暗边() {
        let bytes = settings_ico();
        for (side, px) in ico_dib_frames(&bytes) {
            let Some(px) = px else { continue };
            for p in px.iter().filter(|p| p[3] > 0 && p[3] < 255) {
                assert_eq!(px_color(*p), T_PLATE, "{side} 档半透明像素 α={} 颜色不是底板色", p[3]);
            }
        }
    }

    /// 开关开启态：圆点贴到胶囊右端时，不能被圆点的方形包围盒磨平右端圆角
    /// （曾经就是这么坏的：橙色溢出圆角之外、右端看起来是直边）。
    #[test]
    fn 开关圆点不磨掉胶囊圆角() {
        let (x, y) = (0, 0);
        let d = TOGGLE_H - 4;
        let cx = (x + TOGGLE_W - 2 - d / 2) as f32;
        let cy = (y + TOGGLE_H / 2) as f32;
        let rad = (d / 2) as f32;
        let at = |qx: i32, qy: i32| {
            knob_pixel(qx, qy, x, y, cx, cy, rad, CHECK_GLYPH, CHECK_ON, SHADE)
        };
        // 圆点包围盒之内、胶囊圆角之外：必须保持卡片底色
        assert_eq!(at(34, 1), SHADE, "胶囊右上圆角被圆点的包围盒盖掉了");
        assert_eq!(at(35, 0), SHADE, "胶囊右上角外侧被涂了轨道色");
        // 圆点圆心还是白点，胶囊左端还是轨道色
        assert_eq!(at(cx as i32, cy as i32), CHECK_GLYPH);
        assert_eq!(at(4, 10), CHECK_ON, "胶囊左端应保持轨道色");
    }
}
