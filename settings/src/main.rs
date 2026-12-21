//! inklink 设置 —— 八页原生小窗（输入 / 外观 / 学习 / 词库 / AI / 会议 / 语音 / 关于），
//! 只改 `HKCU\Software\inklink\Config` 里那几个值。
//!
//! 界面结构（2026-12-14 重做）：左侧 212px 导航栏 + 右侧白色内容区 + 卡片分组 +
//! 底部固定操作区。侧栏与卡片由父窗口 `WM_PAINT` 画，按钮全部自绘（`WM_DRAWITEM`），
//! 输入框是"无边框 EDIT + 父窗口画 1px 圆角框"，颜色和字号集中在 `theme.rs`。
//!
//! 为什么分页：配置涨到十几项、还带着 AI 和笔记导入，挤在一页里普通用户分不清
//! 哪些该动、改完什么时候生效。
//!
//! 两个 Windows 的坑（都会表现成"控件凭空消失"，都踩过）：
//! · 窗口必须带 `WS_CLIPCHILDREN`，否则父窗口铺白底时会把子控件盖掉；
//! · 切页必须 `RedrawWindow(RDW_ALLCHILDREN)`，因为各页在同一个位置叠着各自的控件，
//!   只 `InvalidateRect` 时系统会认为"这块没变"而跳过重画。
//!
//! 代价：设置窗口固定浅色，不跟暗色设置走。
//!
//! 值的读写规则与 `tsf/src/config.rs`、`tsf/src/ai.rs` 必须一致，否则设置台和 DLL
//! 会各说各话：`Dark`/`Learn`/`AI_Enable` 是 DWORD（0/1），列数 3–9、行数 1–9、
//! 撤回窗口 0–10000，`AI_Endpoint`/`AI_Model` 是 SZ（引擎自己读那两个）。

use std::cell::RefCell;

use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_FILE_NOT_FOUND, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetDC, InvalidateRect, MapWindowPoints, RedrawWindow, ReleaseDC, SetBkColor, SetBkMode, SetTextColor, UpdateWindow,
    DT_CENTER, DT_LEFT, HDC, PAINTSTRUCT,
};
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_SETMARGINS, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::System::Pipes::WaitNamedPipeW;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegGetValueW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_EXPAND_SZ,
    REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRect, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GetDlgItem, GetMessageW, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
    IsDialogMessageW,
    MessageBoxW, PostQuitMessage, RegisterClassW, SendMessageW, SetWindowLongPtrW, SetWindowTextW,
    ShowWindow, TranslateMessage, BS_OWNERDRAW,
    CW_USEDEFAULT, ES_AUTOHSCROLL, ES_NUMBER,
    ES_READONLY, GWLP_USERDATA, GWLP_WNDPROC, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO, MSG,
    IDYES, SW_HIDE, SW_SHOW,
    WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_CREATE, WM_DESTROY,
    WM_DRAWITEM, WM_ERASEBKGND, WM_MOUSEMOVE, WM_PAINT,
    WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_OVERLAPPED, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE,
};
// SetTimer/KillTimer 轮询 asr.status 用
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

mod corpus;
mod theme;

const KEY_PATH: &str = r"Software\inklink\Config";

const ID_COLS: usize = 101;
const ID_ROWS: usize = 102;
const ID_DARK: usize = 103;
const ID_LEARN: usize = 104;
const ID_UNDO: usize = 105;
const ID_AI_ENABLE: usize = 106;
const ID_AI_ENDPOINT: usize = 107;
const ID_AI_MODEL: usize = 108;
/// 供应商单选（原先是下拉框；只有两个取值，单选更直观）
const ID_AI_PROVIDER_OLLAMA: usize = 134;
const ID_AI_PROVIDER_OPENAI: usize = 135;
const ID_HINT: usize = 113;
const ID_AI_KEY: usize = 112;
/// 会议页：邀请框、入会、线下录音开关、转写。
const ID_MEETING_INVITE: usize = 120;
const ID_MEETING_JOIN: usize = 121;
const ID_REC_DIR: usize = 124;
/// 会议记录目录（MeetingDir）。**不能与 ID_MEETING_JOIN_REC(125) 重号**：
/// 2026-12-02 加这个控件时撞号了——WM_COMMAND 按 ID 分发，在会议目录框里
/// 打字会误触「入会并听记」（真机上差点自动录会议）。
const ID_MEETING_DIR: usize = 126;
const ID_REC_TOGGLE: usize = 122;
const ID_REC_TRANSCRIBE: usize = 123;
const ID_MEETING_JOIN_REC: usize = 125;
/// 排期听记（会前 5 分钟提醒，用户可选自动入会）
const ID_MEETING_SCHEDULE: usize = 127;
/// 取消已排的听记任务（会议页）。128 是 127 紧邻的下一个空位。
const ID_MEETING_CANCEL: usize = 128;
/// 语音页两个档位的下载按钮（一个档位一个按钮，不是一个按钮选档位：
/// 用户是「我要会议转写」才点 229 MB，不该先选再确认）
const ID_VOICE_DICTATION: usize = 130;
const ID_VOICE_MEETING: usize = 131;

/// 提供商：ollama（本机）| openai（任意 OpenAI 兼容 API：DeepSeek/智谱/月暗/官方）
/// 语料表路径（笔记词汇进候选用的那张表）
const ID_CORPUS: usize = 109;
const ID_IMPORT: usize = 110;
const ID_SAVE: usize = 1001;
const ID_RESET: usize = 1002;
const ID_CLOSE: usize = 1003;

const COLS_RANGE: (u32, u32) = (3, 9);
const ROWS_RANGE: (u32, u32) = (1, 9);
const UNDO_RANGE: (u32, u32) = (0, 10_000);

/// 与 `tsf/src/config.rs` 的默认值保持一致：升级安装不能改变手感。
const DEF_COLS: u32 = 5;
const DEF_ROWS: u32 = 5;
const DEF_UNDO: u32 = 2000;

/// 与引擎 `rime-server.cc` 的 `ai_config()` 默认值一致：本机 Ollama。
const DEF_ENDPOINT: &str = "http://127.0.0.1:11434";
const DEF_MODEL: &str = "qwen2.5:7b";

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
}

/// 页签按钮的 ID：2001..2006，顺序就是页序。
const ID_TAB_FIRST: usize = 2001;
/// 六页的标题。改顺序要连带改 `build_ui` 里每个控件挂在哪一页。
const PAGE_TITLES: [&str; 8] = [
    "输入", "外观", "学习", "词库", "AI", "会议", "语音", "关于",
];
const PAGE_COUNT: usize = PAGE_TITLES.len();
const PAGE_INPUT: usize = 0;
const PAGE_LOOK: usize = 1;
const PAGE_LEARN: usize = 2;
const PAGE_CORPUS: usize = 3;
const PAGE_AI: usize = 4;
const PAGE_MEETING: usize = 5;
const PAGE_VOICE: usize = 6;
const PAGE_ABOUT: usize = 7;

/// 客户区大小：按控件最多的 AI 页定，切页不改窗口大小。
const CLIENT_W: i32 = 840;
const CLIENT_H: i32 = 620;
// ── 内容区几何 ────────────────────────────────────────────────
// 改排版先看这四行：内容区左边距 / 宽度、卡片间距、卡片内边距。
// 输入框的 1px 描边由父窗口在 WM_PAINT 里画（控件本身不带 WS_BORDER），
// 这样焦点态、圆角、颜色都能自己说了算。
/// 内容区左边缘 = 侧栏 + 内边距
const CONTENT_X: i32 = theme::SIDEBAR_W + theme::CONTENT_PAD;
/// 内容区宽度
const CONTENT_W: i32 = CLIENT_W - theme::SIDEBAR_W - 2 * theme::CONTENT_PAD;
/// 底部操作区高度（分隔线到窗口底）。状态行和按钮在同一行里，64 足够
const FOOTER_H: i32 = 64;
/// 卡片与卡片之间
const CARD_GAP: i32 = 16;
// ── 间距节奏（评审 4.2 / 6.4：4px 基数，只用 8/12/16/20/24）──
/// 标签（18px 高）到它下面那个控件
const GAP_LABEL_CTL: i32 = 6;
/// 控件到它下面那行说明文字
const GAP_CTL_HELP: i32 = 8;
/// 复选框 / 单选行（22px 高）到它下面那行说明
const GAP_CHECK_HELP: i32 = 8;
/// 字段组之间（上一组的控件底 → 下一组的标签顶）
const GAP_GROUP: i32 = 20;
/// 「生效时机」说明离最后一张卡片的距离
const GAP_NOTE: i32 = 12;
/// 标签自身的高度
const H_LABEL: i32 = 18;
/// 复选框 / 单选行自身的高度
const H_CHECK: i32 = 22;
/// 只读行（路径、网址）的高度
const H_READONLY: i32 = 20;
/// 卡片内边距
const CARD_PAD: i32 = theme::CARD_PAD;
/// 单行控件高度
const H_CTL: i32 = theme::H_CTL;
/// 按钮高度
const H_BTN: i32 = theme::H_BTN;
/// 页面内容起始 y（标题 18–54 / 短横 62–64 / 说明 72–92 之后）
const BODY_Y: i32 = 104;

// ── 品牌元素的位置（2026-12-16 设置窗视觉再设计：一本笔记）──────────
/// 侧栏品牌图标边长：必须是 ico 里有的一档（16/20/24/32/40/48/64/128/256）。
/// 用设置窗变体 `inklink-settings.ico`：底板就是侧栏的深海蓝，贴上去只看得见冰蓝手写 `i`。
/// 64px 太大了（占侧栏三分之一，把名字压得没分量），40px 才和 24px 的品牌名配得上。
const BRAND_ICON: i32 = 40;
/// 图标左上角。图标与文字块（y 22–68）的中线对齐
const BRAND_ICON_X: i32 = 20;
const BRAND_ICON_Y: i32 = 24;
/// 侧栏文字的左线（版本号）
const SIDE_TEXT_X: i32 = 24;
/// 导航第一项的 y、项高、行距
const NAV_Y: i32 = 100;
const NAV_H: i32 = 34;
const NAV_STEP: i32 = 36;
/// 导航项左边缘。左右各留 10px：选中时是一枚四边对称的书签，不是伸到侧栏右沿的色带
const NAV_X: i32 = 10;
/// 分组之间的额外空当（输入法 / 智能 / 关于）
const NAV_GROUP_GAP: i32 = 16;
/// 每页属于哪一组：0 输入法本体，1 智能，2 关于
const NAV_GROUPS: [usize; PAGE_COUNT] = [0, 0, 0, 0, 1, 1, 1, 2];
/// 关于页图标边长（同上，取 64 档）
const ABOUT_ICON: i32 = 64;
/// 页标题 STATIC 的 y 与高（仿宋 26px 的单元格比字高出一截，给足才不裁字）
const TITLE_Y: i32 = 18;
const TITLE_H: i32 = 36;
/// 标题下的品牌蓝短横：28×2。页头三级 = 墨字 / 蓝线 / 灰说明。
/// 原来在标题末尾挂一滴墨，看着像错位的句号；品牌色交给这道线，更克制。
const TITLE_RULE_Y: i32 = 62;
const TITLE_RULE_W: i32 = 28;
const TITLE_RULE_H: i32 = 2;
/// 页说明的 y
const DESC_Y: i32 = 72;
/// 导航文字的左内边距
const NAV_TEXT_PAD: i32 = 18;

/// 导航第 `i` 项的 y。前两组顺排，组与组之间多留一个 `NAV_GROUP_GAP`；
/// 「关于」钉在侧栏底部（版本号上方），不和上面两组挤在一起。
fn nav_y(i: usize) -> i32 {
    if i == PAGE_ABOUT {
        return CLIENT_H - 44 - 12 - NAV_H;
    }
    let mut y = NAV_Y;
    for &g in NAV_GROUPS.iter().take(i) {
        y += NAV_STEP;
        if g != NAV_GROUPS[i] {
            y += NAV_GROUP_GAP;
        }
    }
    y
}

/// 侧栏两条分组线的 y：第一组底与第二组顶的正中，以及「关于」上方。
fn nav_rules() -> [i32; 2] {
    let a = nav_y(PAGE_CORPUS) + NAV_H;
    let b = nav_y(PAGE_AI);
    [a + (b - a) / 2, nav_y(PAGE_ABOUT) - 12]
}

/// 当前停在第八页的哪一页。自绘导航项要它才知道谁该高亮。
static CURRENT_PAGE: AtomicUsize = AtomicUsize::new(0);

const PROJECT_URL: &str = "https://github.com/MeloFang/inklink";
const DIAGNOSE_PATH: &str = r"C:\Program Files\inklink\diagnose.cmd";

/// 页签按钮 ID → 页序；不是页签就 `None`。
fn page_of_tab(id: usize) -> Option<usize> {
    id.checked_sub(ID_TAB_FIRST).filter(|p| *p < PAGE_COUNT)
}

#[derive(Default, Clone)]
struct Ui {
    cols: HWND,
    rows: HWND,
    dark: HWND,
    learn: HWND,
    undo: HWND,
    ai_enable: HWND,
    ai_endpoint: HWND,
    ai_model: HWND,
    /// 供应商从「下拉框」改成两个单选：原生 COMBOBOX 在这个面板里显得很旧，
    /// 而且只有两个取值，单选更直观。
    ai_provider_ollama: HWND,
    ai_provider_openai: HWND,
    ai_key: HWND,
    hint: HWND,
    corpus: HWND,
    record_dir: HWND,
    /// 会议记录目录（MeetingDir）：会议纪要/转写稿归档到哪；留空 = 跟随笔记目录
    meeting_dir: HWND,

    meeting_invite: HWND,
    rec_toggle: HWND,
    rec_transcribe: HWND,
    meeting_join_rec: HWND,
    /// 语音页：两个档位的状态行、下载按钮、进度行、模型目录
    voice_state_dic: HWND,
    voice_state_meet: HWND,
    voice_dl_dic: HWND,
    voice_dl_meet: HWND,
    voice_progress: HWND,
    voice_dir: HWND,
    status: HWND,
    /// 本窗句柄（重绘时要用）
    hwnd: HWND,
    /// 左侧栏 8 个导航项（下标 = 页序）
    nav: Vec<HWND>,
    /// 每页的控件（下标 = 页序）。建窗时一次全建好，切页只改可见性，
    /// 所以 `read_form` 不管当前停在哪一页，都能读到八页的全部值。
    pages: [Vec<HWND>; PAGE_COUNT],
    /// 卡片边框矩形（页序 + 矩形）。父窗口画，子控件在上面 —— 这样卡片里
    /// 放原生控件也不用把每个控件都做成自绘。
    cards: Vec<(usize, RECT)>,
    /// 输入框的描边矩形，同上。焦点态在这里换成品牌色。
    frames: Vec<(usize, RECT)>,
    /// 卡片内的浅分隔线（页序 + 矩形）。语音页两档模型之间用
    dividers: Vec<(usize, RECT)>,
    /// 标签的专用文字色（控件 -> COLORREF）。`WM_CTLCOLORSTATIC` 靠它决定颜色：
    /// 小标题用 TEXT_SECONDARY、说明用 TEXT_MUTED，其余走默认 TEXT。
    labels: Vec<(HWND, u32)>,
    /// 关于页产品图标的位置（父窗口在 `paint` 里画；`None` = 还没建好）
    about_badge: Option<RECT>,
    /// 每个子控件落在哪一层（控件 -> 层）。`WM_CTLCOLOR*` 靠它返回同色的背景刷子，
    /// 自绘按钮靠它决定抗锯齿圆角往哪种底色上混。查不到的按内容区算。
    layers: Vec<(HWND, theme::Layer)>,
}

/// 控件落在哪一层；没登记的按内容区算（窗口类背景也是内容区色）。
fn layer_of(h: HWND) -> theme::Layer {
    UI.with(|u| {
        u.borrow()
            .layers
            .iter()
            .find(|(c, _)| *c == h)
            .map(|(_, l)| *l)
            .unwrap_or(theme::Layer::Content)
    })
}

/// 把界面上填的值收成配置。返回 `Err` 就弹提示、不写注册表。
fn read_form(ui: &Ui) -> Result<Config, String> {
    let cols = parse_in(ui.cols, "每页候选的列数", COLS_RANGE)?;
    let rows = parse_in(ui.rows, "每页候选的行数", ROWS_RANGE)?;
    let undo = parse_in(ui.undo, "撤回窗口毫秒数", UNDO_RANGE)?;
    Ok(Config {
        dark: checked(ui.dark),
        learn: checked(ui.learn),
        cols,
        rows,
        undo_ms: undo,
        ai_enabled: checked(ui.ai_enable),
        ai_endpoint: endpoint_or_default(&text_of(ui.ai_endpoint)),
        ai_model: model_or_default(&text_of(ui.ai_model)),
        ai_provider: if checked(ui.ai_provider_openai) {
            "openai".to_string()
        } else {
            "ollama".to_string()
        },
        ai_key: text_of(ui.ai_key).trim().to_string(),
        hint: checked(ui.hint),
        // 笔记目录可以留空（= 导入脚本用内置默认）
        corpus_path: text_of(ui.corpus).trim().to_string(),
        record_dir: text_of(ui.record_dir).trim().to_string(),
        meeting_dir: text_of(ui.meeting_dir).trim().to_string(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Config {
    dark: bool,
    learn: bool,
    cols: u32,
    rows: u32,
    undo_ms: u32,
    ai_enabled: bool,
    ai_endpoint: String,
    ai_model: String,
    /// ollama | openai
    ai_provider: String,
    /// openai 模式的 API key；ollama 忽略
    ai_key: String,
    /// 联想条开关（缺失=开）
    hint: bool,
    /// 笔记目录（Obsidian 库）；空 = 导入脚本用内置默认
    corpus_path: String,
    /// 录音目录（会议页用）；空 = %LOCALAPPDATA%\inklink\record
    record_dir: String,
    /// 会议记录目录（MeetingDir）：会议纪要归档到哪；空 = 跟随笔记目录
    /// 与 corpus_path（笔记目录/词库导入源）分开——2026-12-02 的教训：
    /// 以前只有 NotesDir，用户改会议归档位置把词库导入源一起改了。
    meeting_dir: String,
}

/// 地址留空就当默认值。**不能把空串写进注册表**：引擎那边空串也会退回默认，
/// 但设置窗再打开时输入框会空着，用户会以为坏了。
fn endpoint_or_default(s: &str) -> String {
    let t = s.trim().trim_end_matches('/');
    if t.is_empty() {
        DEF_ENDPOINT.to_string()
    } else {
        t.to_string()
    }
}

fn model_or_default(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        DEF_MODEL.to_string()
    } else {
        t.to_string()
    }
}

/// 实体表的默认位置（%LOCALAPPDATA%\inklink\entities.tsv）。
fn dirs_entities() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("inklink").join("entities.tsv")
}

/// 语料表的默认位置（%LOCALAPPDATA%\inklink\corpus.tsv）。
fn dirs_corpus() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("inklink").join("corpus.tsv")
}

// 自绘复选框 / 单选的勾选态。
//
// **为什么不用 `BM_GETCHECK` / `BM_SETCHECK`**：`BS_OWNERDRAW` 是 0x0B，
// `BS_AUTOCHECKBOX` 是 0x03、`BS_AUTORADIOBUTTON` 是 0x04 —— 位是重叠的，
// 两个或起来还是 0x0B。也就是说"自绘 + 自动勾选"根本组不出来：按钮变成普通自绘按钮，
// 既不自己翻状态，`BM_SETCHECK` 对它也无效（实测：设 1 之后 `BM_GETCHECK` 仍是 0）。
// 所以样式只留 `BS_OWNERDRAW`，勾选态存在这张表里，点击和空格都在 `BN_CLICKED` 里翻。
thread_local! {
    static CHECKS: RefCell<Vec<(HWND, bool)>> = const { RefCell::new(Vec::new()) };
}

fn check_register(h: HWND) {
    CHECKS.with(|v| v.borrow_mut().push((h, false)));
}

fn checked(h: HWND) -> bool {
    CHECKS.with(|v| v.borrow().iter().find(|(c, _)| *c == h).map(|(_, on)| *on).unwrap_or(false))
}

fn set_check_state(h: HWND, on: bool) {
    CHECKS.with(|v| {
        let mut v = v.borrow_mut();
        match v.iter_mut().find(|(c, _)| *c == h) {
            Some(slot) => slot.1 = on,
            None => v.push((h, on)),
        }
    });
    unsafe { InvalidateRect(h, std::ptr::null(), 0) };
}

fn text_of(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    let n = if n < 0 { 0 } else { n as usize };
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

/// 解析并夹到合法区间。空白直接当默认值（用户清空输入框是常见操作）。
fn parse_in(h: HWND, what: &str, range: (u32, u32)) -> Result<u32, String> {
    parse_clamped(&text_of(h), range)
        .ok_or_else(|| format!("{what} 要在 {} 到 {} 之间。", range.0, range.1))
}

/// 空白 → `None` 由调用方决定；这里只做"能不能解析成区间内的数"。
/// 抽成纯函数是为了能单测：UI 逻辑没法在这里跑。
fn parse_clamped(s: &str, range: (u32, u32)) -> Option<u32> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let v: u32 = t.parse().ok()?;
    if v < range.0 || v > range.1 {
        return None;
    }
    Some(v)
}

// ── 注册表 ─────────────────────────────────────────────────────

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn open_key(access: u32) -> Option<HKEY> {
    let path = wide(KEY_PATH);
    let mut h: HKEY = std::ptr::null_mut();
    let rc = RegCreateKeyExW(
        HKEY_CURRENT_USER,
        path.as_ptr(),
        0,
        std::ptr::null_mut(),
        REG_OPTION_NON_VOLATILE,
        access,
        std::ptr::null_mut(),
        &mut h,
        std::ptr::null_mut(),
    );
    if rc == 0 {
        Some(h)
    } else {
        None
    }
}

unsafe fn read_dword(h: HKEY, name: &str) -> Option<u32> {
    let n = wide(name);
    let mut ty = 0u32;
    let mut val = 0u32;
    let mut cb = 4u32;
    let rc = RegQueryValueExW(
        h,
        n.as_ptr(),
        std::ptr::null_mut(),
        &mut ty,
        &mut val as *mut u32 as *mut u8,
        &mut cb,
    );
    if rc == 0 && ty == REG_DWORD {
        Some(val)
    } else {
        None
    }
}

unsafe fn write_dword(h: HKEY, name: &str, v: u32) -> bool {
    let n = wide(name);
    RegSetValueExW(
        h,
        n.as_ptr(),
        0,
        REG_DWORD,
        &v as *const u32 as *const u8,
        4,
    ) == 0
}

unsafe fn read_sz(h: HKEY, name: &str) -> Option<String> {
    let n = wide(name);
    let mut ty = 0u32;
    let mut buf = [0u16; 512];
    let mut cb = (buf.len() * 2) as u32;
    let rc = RegQueryValueExW(
        h,
        n.as_ptr(),
        std::ptr::null_mut(),
        &mut ty,
        buf.as_mut_ptr() as *mut u8,
        &mut cb,
    );
    if rc != 0 || (ty != REG_SZ && ty != REG_EXPAND_SZ) {
        return None;
    }
    let len = ((cb as usize / 2).saturating_sub(1)).min(buf.len());
    let s: String = String::from_utf16_lossy(&buf[..len]);
    let s = s.trim_end_matches('\0').trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

unsafe fn write_sz(h: HKEY, name: &str, v: &str) -> bool {
    let n = wide(name);
    let data: Vec<u16> = v.encode_utf16().chain(std::iter::once(0)).collect();
    RegSetValueExW(
        h,
        n.as_ptr(),
        0,
        REG_SZ,
        data.as_ptr() as *const u8,
        (data.len() * 2) as u32,
    ) == 0
}

fn default_config() -> Config {
    Config {
        dark: false,
        learn: true,
        cols: DEF_COLS,
        rows: DEF_ROWS,
        undo_ms: DEF_UNDO,
        ai_enabled: false,
        ai_endpoint: DEF_ENDPOINT.to_string(),
        ai_model: DEF_MODEL.to_string(),
        ai_provider: "ollama".to_string(),
        ai_key: String::new(),
        hint: false,
        corpus_path: String::new(),
        record_dir: String::new(),
        meeting_dir: String::new(),
    }
}

fn load_config() -> Config {
    unsafe {
        let Some(h) = open_key(KEY_READ) else {
            return default_config();
        };
        // 缺省语义必须和 DLL 一致：Dark/AI_Enable 缺失=关（只有非 0 才算开），
        // Learn 缺失=开（只有明确写 0 才算关）。
        let dark = matches!(read_dword(h, "Dark"), Some(v) if v != 0);
        let learn = !matches!(read_dword(h, "Learn"), Some(0));
        let cols = read_dword(h, "Cols")
            .filter(|v| *v >= COLS_RANGE.0 && *v <= COLS_RANGE.1)
            .unwrap_or(DEF_COLS);
        let rows = read_dword(h, "Rows")
            .filter(|v| *v >= ROWS_RANGE.0 && *v <= ROWS_RANGE.1)
            .unwrap_or(DEF_ROWS);
        let undo = read_dword(h, "UndoMs")
            .filter(|v| *v <= UNDO_RANGE.1)
            .unwrap_or(DEF_UNDO);
        let ai_enabled = matches!(read_dword(h, "AI_Enable"), Some(v) if v != 0);
        let ai_endpoint = read_sz(h, "AI_Endpoint").unwrap_or_else(|| DEF_ENDPOINT.to_string());
        let ai_model = read_sz(h, "AI_Model").unwrap_or_else(|| DEF_MODEL.to_string());
        let ai_provider = read_sz(h, "AI_Provider").unwrap_or_else(|| "ollama".to_string());
        let ai_key = read_sz(h, "AI_ApiKey").unwrap_or_default();
        let hint = matches!(read_dword(h, "Hint"), Some(v) if v != 0);
        let corpus_path = read_sz(h, "NotesDir").unwrap_or_default();
        let record_dir = read_sz(h, "RecordDir").unwrap_or_default();
        let meeting_dir = read_sz(h, "MeetingDir").unwrap_or_default();
        RegCloseKey(h);
        Config {
            dark,
            learn,
            cols,
            rows,
            undo_ms: undo,
            ai_enabled,
            ai_endpoint,
            ai_model,
            ai_provider,
            ai_key,
            hint,
            corpus_path,
            record_dir,
            meeting_dir,
        }
    }
}

fn save_config(c: Config) -> bool {
    unsafe {
        let Some(h) = open_key(KEY_READ | KEY_WRITE) else {
            return false;
        };
        let ok = write_dword(h, "Dark", if c.dark { 1 } else { 0 })
            && write_dword(h, "Learn", if c.learn { 1 } else { 0 })
            && write_dword(h, "Cols", c.cols)
            && write_dword(h, "Rows", c.rows)
            && write_dword(h, "UndoMs", c.undo_ms)
            && write_dword(h, "AI_Enable", if c.ai_enabled { 1 } else { 0 })
            && write_sz(h, "AI_Endpoint", &c.ai_endpoint)
            && write_sz(h, "AI_Model", &c.ai_model)
            && write_sz(h, "AI_Provider", &c.ai_provider)
            && write_sz(h, "AI_ApiKey", &c.ai_key)
            && write_dword(h, "Hint", if c.hint { 1 } else { 0 })
            && write_sz(h, "NotesDir", &c.corpus_path)
            && write_sz(h, "RecordDir", &c.record_dir)
            && write_sz(h, "MeetingDir", &c.meeting_dir);
        RegCloseKey(h);
        ok
    }
}

// ── 窗口 ───────────────────────────────────────────────────────

fn wide_static(s: &str) -> &'static [u16] {
    // 控件文字要在窗口生命周期内一直有效；泄漏几个几十字节的 Vec 比管生命周期划算。
    Box::leak(wide(s).into_boxed_slice())
}

#[allow(clippy::too_many_arguments)] // Win32 建控件天然要一串坐标参数，拆结构体只会让调用点更长
unsafe fn child(
    class: &str,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: usize,
) -> HWND {
    let cls = wide(class);
    CreateWindowExW(
        0,
        cls.as_ptr(),
        wide_static(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        x,
        y,
        w,
        h,
        parent,
        id as *mut core::ffi::c_void,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    )
}

unsafe fn set_text(h: HWND, s: &str) {
    SetWindowTextW(h, wide_static(s).as_ptr());
}

fn set_check(h: HWND, on: bool) {
    set_check_state(h, on);
}

/// 把一份配置填进六页的控件。建窗（读注册表）和「恢复默认」（出厂值）共用这一个，
/// 这样两条路不会漏掉某一页；末尾同步 AI 四项的可用状态。
unsafe fn fill_form(ui: &Ui, c: &Config) {
    set_text(ui.cols, &c.cols.to_string());
    set_text(ui.rows, &c.rows.to_string());
    set_check(ui.hint, c.hint);
    set_check(ui.dark, c.dark);
    set_check(ui.learn, c.learn);
    set_text(ui.undo, &c.undo_ms.to_string());
    set_text(ui.corpus, &c.corpus_path);
    set_text(ui.record_dir, &c.record_dir);
    set_text(ui.meeting_dir, &c.meeting_dir);
    set_check(ui.ai_enable, c.ai_enabled);
    set_check(ui.ai_provider_ollama, c.ai_provider != "openai");
    set_check(ui.ai_provider_openai, c.ai_provider == "openai");
    set_text(ui.ai_endpoint, &c.ai_endpoint);
    set_text(ui.ai_model, &c.ai_model);
    set_text(ui.ai_key, &c.ai_key);
    apply_ai_enabled(
        ui.ai_enable,
        [ui.ai_provider_ollama, ui.ai_provider_openai],
        ui.ai_endpoint,
        ui.ai_model,
        ui.ai_key,
    );
}

/// 只显示第 `page` 页的控件，其余页全部隐藏；页签按下的状态跟着走。
/// 隐藏的控件拿不到焦点，Tab 顺序自然只在当前页里转。
unsafe fn show_page(ui: &Ui, page: usize) {
    for (i, group) in ui.pages.iter().enumerate() {
        let cmd = if i == page { SW_SHOW } else { SW_HIDE };
        for h in group {
            ShowWindow(*h, cmd);
            if i == page {
                // 各页的同位控件（比如每页的标题）矩形完全重合，切换时新旧两个
                // STATIC 互相顶替，Windows 只重画"新露出来的区域"，偶尔就留下
                // 一块空白（实测：学习页标题消失，切回去又好了）。
                // 显式整块重画一次，成本可以忽略（一页十几个控件）。
                InvalidateRect(*h, std::ptr::null(), 1);
            }
        }
    }
    // 当前页存进原子量：自绘导航项要知道谁高亮，`paint` 要知道画哪一页的卡片
    CURRENT_PAGE.store(page, Ordering::Relaxed);
    for h in &ui.nav {
        InvalidateRect(*h, std::ptr::null(), 0);
    }
    // 整窗 + 所有子控件强制立即重画。
    // 只靠 InvalidateRect 不够：各页在同一个位置放着各自的控件（标题、说明、
    // 底部那行「生效时机」矩形完全重合），Windows 判定"这块没变"就把新换上来的
    // STATIC 跳过，表现是文字随机消失、切回去又出现。RDW_ALLCHILDREN 逼所有子窗口
    // 都重画一遍，代价是切页时多几毫秒。
    RedrawWindow(
        ui.hwnd,
        std::ptr::null(),
        std::ptr::null_mut(),
        0x0001 /* INVALIDATE */ | 0x0004 /* ERASE */ | 0x0080 /* ALLCHILDREN */ | 0x0100, /* UPDATENOW */
    );
}

// ── 界面 ──────────────────────────────────────────────────────
//
// 结构：左侧 212px 导航栏 + 右侧内容区（白底、卡片分组、底部固定操作区）。
// 排版的全部数字在 BODY_Y / CARD_PAD / H_CTL / H_BTN 这几个常量里，别在页面里写魔数。
//
// 为什么输入框不带 WS_BORDER：系统给的是一圈深色 3D 边，和卡片完全不搭。
// 改成"控件无边框 + 父窗口在 WM_PAINT 里画 1px 圆角矩形"，焦点态换个颜色就行。


thread_local! {
    /// 鼠标悬停中的控件。自绘按钮靠它决定要不要垫一层浅灰。
    static HOVERED: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

fn is_hovered(h: HWND) -> bool {
    HOVERED.with(|v| v.borrow().contains(&h))
}

unsafe fn set_hovered(h: HWND, on: bool) {
    let changed = HOVERED.with(|v| {
        let mut v = v.borrow_mut();
        let had = v.contains(&h);
        if on && !had {
            v.push(h);
        }
        if !on && had {
            v.retain(|x| *x != h);
        }
        had != on
    });
    if changed {
        InvalidateRect(h, std::ptr::null(), 0);
    }
}

/// 自绘按钮的窗口过程：只补"悬停"这一件事，其余原样交回系统。
/// 原类过程地址存在 `GWLP_USERDATA`（按钮不用户那 8 字节，借用安全）。
unsafe extern "system" fn button_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    const WM_MOUSELEAVE: u32 = 0x02A3;
    match msg {
        WM_MOUSEMOVE => {
            set_hovered(h, true);
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut t);
        }
        WM_MOUSELEAVE => set_hovered(h, false),
        _ => {}
    }
    let old = GetWindowLongPtrW(h, GWLP_USERDATA);
    if old == 0 {
        return DefWindowProcW(h, msg, wp, lp);
    }
    let f: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
        std::mem::transmute(old);
    f(h, msg, wp, lp)
}

unsafe fn hook_button(h: HWND) {
    let old = GetWindowLongPtrW(h, GWLP_WNDPROC);
    SetWindowLongPtrW(h, GWLP_USERDATA, old);
    SetWindowLongPtrW(
        h,
        GWLP_WNDPROC,
        button_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT as usize
            as isize,
    );
}

/// 按钮长相。按 id 分流，不额外存一份状态。
#[derive(Clone, Copy, PartialEq)]
enum BtnKind {
    Nav,
    Primary,
    Secondary,
    /// 没有描边也没有面的文字按钮（破坏性、很少点的操作）
    Ghost,
    Check,
    Radio,
}

fn btn_kind(id: usize) -> BtnKind {
    if (ID_TAB_FIRST..ID_TAB_FIRST + PAGE_COUNT).contains(&id) {
        BtnKind::Nav
    } else if id == ID_SAVE {
        BtnKind::Primary
    } else if id == ID_RESET {
        BtnKind::Ghost
    } else if matches!(id, ID_HINT | ID_DARK | ID_LEARN | ID_AI_ENABLE) {
        BtnKind::Check
    } else if matches!(id, ID_AI_PROVIDER_OLLAMA | ID_AI_PROVIDER_OPENAI) {
        BtnKind::Radio
    } else {
        BtnKind::Secondary
    }
}

/// 自绘复选框 / 单选的勾选态由这里翻（原因见 `CHECKS` 上方的注释）。
/// 鼠标点击和键盘空格都会走到父窗口的 `BN_CLICKED`，所以两条路在这里统一处理。
unsafe fn toggle_owner_check(id: usize, parent: HWND) {
    match btn_kind(id) {
        BtnKind::Check => {
            let c = GetDlgItem(parent, id as i32);
            if !c.is_null() {
                set_check_state(c, !checked(c));
            }
        }
        BtnKind::Radio => {
            // 同一组里只留被点的这一个
            for other in [ID_AI_PROVIDER_OLLAMA, ID_AI_PROVIDER_OPENAI] {
                let c = GetDlgItem(parent, other as i32);
                if !c.is_null() {
                    set_check_state(c, other == id);
                }
            }
        }
        _ => {}
    }
}

/// 焦点是否落在某个描边框里。父窗口画框、子控件画字，靠这个把焦点态对上。
unsafe fn focus_in(hwnd: HWND, r: &RECT) -> bool {
    let f = GetFocus();
    if f.is_null() {
        return false;
    }
    let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if GetWindowRect(f, &mut wr) == 0 {
        return false;
    }
    let mut pts = [
        POINT { x: wr.left, y: wr.top },
        POINT { x: wr.right, y: wr.bottom },
    ];
    MapWindowPoints(std::ptr::null_mut(), hwnd, pts.as_mut_ptr(), 2);
    pts[0].x >= r.left - 2
        && pts[1].x <= r.right + 2
        && pts[0].y >= r.top - 2
        && pts[1].y <= r.bottom + 2
}

/// 整个窗口的重绘：左栏、内容底、页脚线、当前页的卡片与输入框描边。
/// 子控件是独立的窗口，它们自己画；这里只画"底和框"。
unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let cr = theme::client_rect(hwnd);

    // 左栏
    let side = RECT {
        left: 0,
        top: 0,
        right: theme::SIDEBAR_W,
        bottom: cr.bottom,
    };
    // 深蓝封面和白纸之间不画分线：颜色本身就是界线，选中的索引签要从这里无缝伸进纸面
    theme::fill(hdc, &side, theme::SIDEBAR_BG);

    // 内容区底色（纯白：卡片和输入框都落在这上面）
    let body = RECT {
        left: theme::SIDEBAR_W,
        top: 0,
        right: cr.right,
        bottom: cr.bottom,
    };
    theme::fill(hdc, &body, theme::CONTENT_BG);

    // 封面上的品牌：设置窗图标变体（深海蓝底板 + 冰蓝字形，1:1 原样贴）+ 仿宋品牌名。
    // 底板与侧栏同色（theme 单测钉着），看到的是印在封面上的冰蓝手写 `i`。
    // 只认变体：原版的品牌蓝底板贴在深海蓝上会是一块浅色方块，宁可不画。
    if let Some((h, theme::IconSource::Settings)) = theme::brand_icon(BRAND_ICON) {
        theme::draw_icon(hdc, BRAND_ICON_X, BRAND_ICON_Y, BRAND_ICON, h);
    }
    // 品牌名用随包的朱雀仿宋（产品里 AI 预览面板也用它）—— 侧栏这一处是全窗最有"墨味"的地方，
    // 用 UI 黑体写 "inklink" 就只是个普通软件名。字形右缘离图标 12px。
    let name_x = BRAND_ICON_X + BRAND_ICON + 12;
    let brand = RECT {
        left: name_x,
        top: 22,
        right: theme::SIDEBAR_W - 10,
        bottom: 50,
    };
    theme::text(hdc, &brand, "inklink", theme::Font::BrandSerif, theme::SIDEBAR_STRONG, DT_LEFT);
    let tag = RECT {
        left: name_x,
        top: 50,
        right: theme::SIDEBAR_W - 10,
        bottom: 68,
    };
    theme::text(hdc, &tag, "输入法设置", theme::Font::Small, theme::SIDEBAR_MUTED, DT_LEFT);
    // 侧栏两条分组线（输入法 / 智能、上面两组 / 关于）
    for y in nav_rules() {
        let rule = RECT {
            left: NAV_X + 8,
            top: y,
            right: theme::SIDEBAR_W - NAV_X - 8,
            bottom: y + 1,
        };
        theme::fill(hdc, &rule, theme::SIDEBAR_RULE);
    }
    let ver = RECT {
        left: SIDE_TEXT_X,
        top: cr.bottom - 40,
        right: theme::SIDEBAR_W - 16,
        bottom: cr.bottom - 18,
    };
    let ver_text = format!("版本 {}", env!("CARGO_PKG_VERSION"));
    theme::text(hdc, &ver, &ver_text, theme::Font::Small, theme::SIDEBAR_MUTED, DT_LEFT);

    // 页脚分隔线
    let line = RECT {
        left: theme::SIDEBAR_W,
        top: cr.bottom - FOOTER_H,
        right: cr.right,
        bottom: cr.bottom - FOOTER_H + 1,
    };
    theme::fill(hdc, &line, theme::BORDER);

    let page = CURRENT_PAGE.load(Ordering::Relaxed);

    // 标题下的品牌蓝短横（28×2）。画在标题 STATIC（y 18–54）下方，不被子控件盖住
    // —— 窗口带 WS_CLIPCHILDREN，父窗口画不到子控件的矩形里。
    let rule = RECT {
        left: CONTENT_X,
        top: TITLE_RULE_Y,
        right: CONTENT_X + TITLE_RULE_W,
        bottom: TITLE_RULE_Y + TITLE_RULE_H,
    };
    theme::fill(hdc, &rule, theme::RULE);

    // 当前页的卡片：霜白面 + 一圈霜线，比浅冰内容区亮一档
    let cards: Vec<(usize, RECT)> = UI.with(|u| u.borrow().cards.clone());
    let frames: Vec<(usize, RECT)> = UI.with(|u| u.borrow().frames.clone());
    let dividers: Vec<(usize, RECT)> = UI.with(|u| u.borrow().dividers.clone());
    for (p, r) in cards {
        if p == page {
            // 卡片 8px 圆角。GDI 的 RoundRect 在 8px 上 1px 描边会断口，
            // 所以改用自己算覆盖率的 aa_ring_fill（和输入框、按钮同一套原语）。
            theme::aa_ring_fill(
                hdc,
                &r,
                theme::RADIUS_CARD,
                1,
                theme::BORDER,
                theme::CARD_BG,
                theme::CONTENT_BG,
            );
        }
    }
    // 卡片内的浅分隔线（语音页两档模型之间）
    for (p, r) in dividers {
        if p == page {
            theme::fill(hdc, &r, theme::BORDER);
        }
    }
    // 关于页：卡片左上角放 64px 的图标（画在卡片面之上）。变体和原版都带深色底板，
    // 放在浅面上都成立；冰蓝字形始终压在深海蓝底板上，不会直接落到浅面上。
    if page == PAGE_ABOUT {
        if let Some(r) = UI.with(|u| u.borrow().about_badge) {
            let side = r.right - r.left;
            if let Some((h, _)) = theme::brand_icon(side) {
                theme::draw_icon(hdc, r.left, r.top, side, h);
            }
        }
    }
    // 当前页的输入框：凹槽灰面 + 圆角描边（EDIT 子窗口在框里内缩 6/4px，四个角归我们画，
    // 所以圆角不会像 SetWindowRgn 那样把字裁成锯齿）。得焦时边从 1px 变 2px 并换成品牌蓝 ——
    // "只换颜色"对色弱用户看不出来，加粗是双保险。
    for (p, r) in frames {
        if p != page {
            continue;
        }
        let focused = focus_in(hwnd, &r);
        let (width, edge) = if focused {
            (2, theme::ACCENT)
        } else {
            (1, theme::BORDER_INPUT)
        };
        theme::aa_ring_fill(hdc, &r, theme::RADIUS_CTL, width, edge, theme::FIELD_BG, theme::CARD_BG);
    }
    EndPaint(hwnd, &ps);
}

/// 画一个自绘按钮。
unsafe fn draw_owner_button(di: &DRAWITEMSTRUCT) {
    let hdc = di.hDC;
    let r = di.rcItem;
    let id = di.CtlID as usize;
    let pressed = di.itemState & ODS_SELECTED != 0;
    let disabled = di.itemState & ODS_DISABLED != 0;
    // 键盘 Tab 到按钮时必须看得出来。自绘按钮不画焦点，键盘用户会完全失去位置感
    // （评审的 P0）。焦点环 1px、内缩 3px：深色面上用冰蓝，浅色面上用品牌蓝。
    let focused = di.itemState & ODS_FOCUS != 0;
    let label = text_of(di.hwndItem);
    let kind = btn_kind(id);
    // 按钮外面那层的底色：抗锯齿圆角往它上面混（页脚按钮在内容区，卡片里的小按钮在卡片面）
    let base = theme::layer_bg(layer_of(di.hwndItem));

    match kind {
        BtnKind::Nav => {
            let selected = id.checked_sub(ID_TAB_FIRST) == Some(CURRENT_PAGE.load(Ordering::Relaxed));
            theme::fill(hdc, &r, theme::SIDEBAR_BG);
            if selected {
                // 选中块：比封面抬起两档的蓝（1.61:1），四边对称内缩 10px。
                // 上一版是浅色书签 —— 整窗最亮的一块，太跳；深蓝块 + 冰蓝字更克制。
                // 圆角反差大，GDI 的 RoundRect 会出台阶，所以用抗锯齿版。
                theme::aa_round_fill(
                    hdc,
                    &r,
                    theme::RADIUS_CARD,
                    theme::SIDEBAR_SELECT,
                    theme::SIDEBAR_BG,
                    theme::CORNER_ALL,
                );
            } else if is_hovered(di.hwndItem) {
                theme::aa_round_fill(
                    hdc,
                    &r,
                    theme::RADIUS_CARD,
                    theme::SIDEBAR_HOVER,
                    theme::SIDEBAR_BG,
                    theme::CORNER_ALL,
                );
            }
            let tr = RECT {
                left: r.left + NAV_TEXT_PAD,
                right: r.right - 8,
                ..r
            };
            if focused {
                let ring = RECT {
                    left: r.left + 3,
                    top: r.top + 3,
                    right: r.right - 3,
                    bottom: r.bottom - 3,
                };
                // 侧栏上全是深色面，焦点环一律冰蓝
                theme::rect_frame(hdc, &ring, 1, theme::FOCUS_ON_DARK);
            }
            if selected {
                theme::text(hdc, &tr, &label, theme::Font::NavBold, theme::NAV_TEXT_SELECT, DT_LEFT);
            } else if disabled {
                theme::text(hdc, &tr, &label, theme::Font::Nav, theme::SIDEBAR_MUTED, DT_LEFT);
            } else if is_hovered(di.hwndItem) {
                // 悬停时字被冰蓝点亮
                theme::text(hdc, &tr, &label, theme::Font::Nav, theme::NAV_TEXT_HOVER, DT_LEFT);
            } else {
                theme::text(hdc, &tr, &label, theme::Font::Nav, theme::SIDEBAR_TEXT, DT_LEFT);
            }
        }
        BtnKind::Primary => {
            let hover = is_hovered(di.hwndItem);
            let (face, fg, font) = if disabled {
                (theme::DISABLED_BG, theme::DISABLED_TEXT, theme::Font::Button)
            } else if pressed {
                (theme::ACCENT_PRESSED, theme::PRIMARY_TEXT, theme::Font::ButtonBold)
            } else if hover {
                (theme::ACCENT_HOVER, theme::PRIMARY_TEXT, theme::Font::ButtonBold)
            } else {
                (theme::ACCENT, theme::PRIMARY_TEXT, theme::Font::ButtonBold)
            };
            // 浅面上的深蓝实心块：反差大，角用抗锯齿画，往所在层的底色上混
            theme::aa_round_fill(hdc, &r, theme::RADIUS_CTL, face, base, theme::CORNER_ALL);
            if focused && !disabled {
                let ring = RECT {
                    left: r.left + 3,
                    top: r.top + 3,
                    right: r.right - 3,
                    bottom: r.bottom - 3,
                };
                theme::rect_frame(hdc, &ring, 1, theme::FOCUS_ON_DARK);
            }
            theme::text(hdc, &r, &label, font, fg, DT_CENTER);
        }
        BtnKind::Secondary => {
            let hover = is_hovered(di.hwndItem);
            let (edge, face, fg) = if disabled {
                (theme::BORDER, theme::DISABLED_BG, theme::DISABLED_TEXT)
            } else if pressed {
                (theme::BORDER_INPUT, theme::BTN_PRESSED, theme::TEXT)
            } else if hover {
                (theme::BORDER_INPUT, theme::BTN_HOVER, theme::TEXT)
            } else {
                (theme::BORDER_INPUT, theme::BTN_FACE, theme::TEXT)
            };
            // 描边 + 面一次画完，四角往所在层的底色上混（原来四角露出擦背景的白）
            theme::aa_bordered_fill(hdc, &r, theme::RADIUS_CTL, edge, face, base);
            if focused && !disabled {
                let ring = RECT {
                    left: r.left + 3,
                    top: r.top + 3,
                    right: r.right - 3,
                    bottom: r.bottom - 3,
                };
                theme::rect_frame(hdc, &ring, 1, theme::FOCUS_ON_LIGHT);
            }
            theme::text(hdc, &r, &label, theme::Font::Button, fg, DT_CENTER);
        }
        BtnKind::Ghost => {
            // 幽灵按钮：常态只有字，悬停才垫一层浅面 —— 破坏性操作不必是最响的那个
            let hover = is_hovered(di.hwndItem);
            let fg = if disabled { theme::DISABLED_TEXT } else { theme::GHOST_TEXT };
            theme::fill(hdc, &r, base);
            if hover && !disabled {
                theme::aa_round_fill(hdc, &r, theme::RADIUS_CTL, theme::GHOST_HOVER, base, theme::CORNER_ALL);
            }
            if focused && !disabled {
                let ring = RECT {
                    left: r.left + 3,
                    top: r.top + 3,
                    right: r.right - 3,
                    bottom: r.bottom - 3,
                };
                theme::rect_frame(hdc, &ring, 1, theme::FOCUS_ON_LIGHT);
            }
            theme::text(hdc, &r, &label, theme::Font::Button, fg, DT_CENTER);
        }
        BtnKind::Check => {
            // 开关：文字在左边的 STATIC 里，这里只画那枚胶囊。
            // 自绘控件必须自己把整块底铺掉：父窗口带 WS_CLIPCHILDREN，不会画到子控件里。
            let on = checked(di.hwndItem);
            theme::fill(hdc, &r, base);
            theme::toggle(hdc, r.left, r.top, on, disabled, base);
            if focused && !disabled {
                let ring = RECT {
                    left: r.left - 3,
                    top: r.top - 3,
                    right: r.right + 3,
                    bottom: r.bottom + 3,
                };
                theme::rect_frame(hdc, &ring, 1, theme::FOCUS_ON_LIGHT);
            }
        }
        BtnKind::Radio => {
            let on = checked(di.hwndItem);
            let hover = is_hovered(di.hwndItem);
            theme::fill(hdc, &r, base);
            if hover && !disabled {
                theme::aa_round_fill(hdc, &r, theme::RADIUS_CTL, theme::BTN_HOVER, base, theme::CORNER_ALL);
            }
            let box_y = (r.top + r.bottom) / 2 - theme::CHECK_SIDE / 2;
            theme::radio_box(hdc, r.left + 2, box_y, on, disabled, base);
            let tr = RECT {
                left: r.left + 2 + theme::CHECK_SIDE + 8,
                right: r.right,
                ..r
            };
            let fg = if disabled { theme::DISABLED_TEXT } else { theme::TEXT };
            theme::text(hdc, &tr, &label, theme::Font::Body, fg, DT_LEFT);
            if focused && !disabled {
                let ring = RECT {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                };
                theme::rect_frame(hdc, &ring, 1, theme::FOCUS_ON_LIGHT);
            }
        }
    }
}

/// 排版游标：一次只往一个页面里放控件，y 由调用方推进。
///
/// 用 `&RefCell<...>` 而不是 `&mut` 是为了让这些方法都能取 `&self` ——
/// 否则每写一个控件都要在借用检查器里绕一圈。
struct Form<'a> {
    hwnd: HWND,
    pages: &'a RefCell<[Vec<HWND>; PAGE_COUNT]>,
    labels: &'a RefCell<Vec<(HWND, u32)>>,
    frames: &'a RefCell<Vec<(usize, RECT)>>,
    cards: &'a RefCell<Vec<(usize, RECT)>>,
    dividers: &'a RefCell<Vec<(usize, RECT)>>,
    /// 每个控件落在哪一层（`WM_CTLCOLOR*` 与自绘按钮按它取底色）
    layers: &'a RefCell<Vec<(HWND, theme::Layer)>>,
    page: usize,
    y: i32,
    top: i32,
    /// 正在 `begin()`..`end()` 之间：这时建的控件都在卡片面上
    in_card: bool,
}

impl<'a> Form<'a> {
    #[allow(clippy::too_many_arguments)] // 七张表都是同一个 Ui 的字段，逐个传比再包一层结构体直白
    fn new(
        hwnd: HWND,
        pages: &'a RefCell<[Vec<HWND>; PAGE_COUNT]>,
        labels: &'a RefCell<Vec<(HWND, u32)>>,
        frames: &'a RefCell<Vec<(usize, RECT)>>,
        cards: &'a RefCell<Vec<(usize, RECT)>>,
        dividers: &'a RefCell<Vec<(usize, RECT)>>,
        layers: &'a RefCell<Vec<(HWND, theme::Layer)>>,
        page: usize,
    ) -> Self {
        Form {
            hwnd,
            pages,
            labels,
            frames,
            cards,
            dividers,
            layers,
            page,
            y: BODY_Y,
            top: BODY_Y,
            in_card: false,
        }
    }

    fn ix(&self) -> i32 {
        CONTENT_X + CARD_PAD
    }
    fn iw(&self) -> i32 {
        CONTENT_W - 2 * CARD_PAD
    }

    unsafe fn put(
        &self,
        class: &str,
        text: &str,
        style: u32,
        (x, y, w, h): (i32, i32, i32, i32),
        id: usize,
        f: theme::Font,
    ) -> HWND {
        let c = child(class, text, style, x, y, w, h, self.hwnd, id);
        SendMessageW(c, 0x0030 /* WM_SETFONT */, theme::font(f) as usize, 1);
        if class == "BUTTON" {
            hook_button(c);
        }
        if class == "EDIT" {
            // 单行输入框左右各留 8px，不然字贴着描边
            SendMessageW(c, EM_SETMARGINS, 0x0003, 8 | (8 << 16));
        }
        self.pages.borrow_mut()[self.page].push(c);
        let readonly = style & ES_READONLY as u32 != 0;
        self.layers
            .borrow_mut()
            .push((c, theme::layer_for(class, readonly, self.in_card)));
        c
    }

    unsafe fn title(&self, t: &str) {
        // 宽度收窄到正好包住字：`paint` 要在字的右上方点一滴墨，
        // STATIC 若占满整行，那一点会被子控件裁掉（WS_CLIPCHILDREN）。
        let hdc = GetDC(self.hwnd);
        let w = theme::text_w(hdc, t, theme::Font::Title) + 2;
        ReleaseDC(self.hwnd, hdc);
        let c = self.put(
            "STATIC",
            t,
            0,
            (CONTENT_X, TITLE_Y, w.min(CONTENT_W), TITLE_H),
            0,
            theme::Font::Title,
        );
        // 标题用墨色（TEXT），品牌色交给下面那道短横 —— 墨字 + 一点蓝
        self.label(c, theme::TEXT);
    }

    unsafe fn desc(&self, t: &str) {
        let c = self.put(
            "STATIC",
            t,
            0,
            (CONTENT_X, DESC_Y, CONTENT_W, 20),
            0,
            theme::Font::Small,
        );
        self.label(c, theme::TEXT_MUTED);
    }

    /// 给标签定文字色（不是"淡色小字名单"，而是每个标签自己的色）
    fn label(&self, h: HWND, color: u32) {
        self.labels.borrow_mut().push((h, color));
    }

    /// 字段标签（控件上方那一行）。
    ///
    /// 和"勾选行的文字"用同一号字（14px），只靠颜色降一级 —— 之前用 12px 灰字，
    /// 同一张卡片里 14px 深色和 12px 灰字交替出现，层级读不出来。
    unsafe fn caption(&self, t: &str, x: i32, y: i32, w: i32) -> HWND {
        let c = self.put("STATIC", t, 0, (x, y, w, 18), 0, theme::Font::Body);
        self.label(c, theme::TEXT_SECONDARY);
        c
    }

    /// 说明文字。`lines` 是行数，行高固定 20px（评审 4.3：辅助说明统一约 20px 行高，
    /// 避免出现"只剩两个字"的短末行时行距跟着跳）。
    unsafe fn help(&self, t: &str, y: i32, lines: i32) {
        let c = self.put(
            "STATIC",
            t,
            0,
            (self.ix(), y, self.iw(), lines * theme::LINE_HELP),
            0,
            theme::Font::Small,
        );
        self.label(c, theme::TEXT_MUTED);
    }

    /// 卡片内的一条浅分隔线（父窗口画）
    fn divider(&self, y: i32) {
        self.dividers.borrow_mut().push((
            self.page,
            RECT {
                left: self.ix(),
                top: y,
                right: self.ix() + self.iw(),
                bottom: y + 1,
            },
        ));
    }

    /// 开关行：左边一行文字（独立 STATIC），右边一枚 toggle 胶囊。
    ///
    /// 参考图里所有开关都是"标签在左、开关在右"的行式，比"方框 + 文字"更像现代桌面应用。
    /// 样式只能写 `BS_OWNERDRAW`（和 `BS_AUTOCHECKBOX` 的位重叠，写两个等于只写前者），
    /// 勾选态在 `CHECKS` 里，点击 / 空格由 `toggle_owner_check` 翻。
    unsafe fn check(&self, t: &str, y: i32, id: usize) -> HWND {
        let lab = self.put(
            "STATIC",
            t,
            0,
            (self.ix(), y, self.iw() - theme::TOGGLE_W - 12, H_CHECK),
            0,
            theme::Font::Body,
        );
        self.label(lab, theme::TEXT);
        let c = self.put(
            "BUTTON",
            "",
            WS_TABSTOP | BS_OWNERDRAW as u32,
            (
                self.ix() + self.iw() - theme::TOGGLE_W,
                y + 1,
                theme::TOGGLE_W,
                theme::TOGGLE_H,
            ),
            id,
            theme::Font::Body,
        );
        check_register(c);
        c
    }

    unsafe fn radio(&self, t: &str, x: i32, y: i32, w: i32, id: usize) -> HWND {
        let c = self.put(
            "BUTTON",
            t,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            (x, y, w, 22),
            id,
            theme::Font::Body,
        );
        check_register(c);
        c
    }

    /// 单行输入框。视觉高度 H_CTL，控件本体 20px 居中放置。
    unsafe fn edit(&self, x: i32, y: i32, w: i32, id: usize, num: bool) -> HWND {
        self.edit_with(x, y, w, id, num, theme::Font::Body)
    }

    /// 路径 / URL / 接口地址这类技术信息的输入框：等宽字体（评审 6.2）
    unsafe fn edit_mono(&self, x: i32, y: i32, w: i32, id: usize) -> HWND {
        self.edit_with(x, y, w, id, false, theme::Font::Mono)
    }

    unsafe fn edit_with(
        &self,
        x: i32,
        y: i32,
        w: i32,
        id: usize,
        num: bool,
        f: theme::Font,
    ) -> HWND {
        let mut style = WS_TABSTOP | ES_AUTOHSCROLL as u32;
        if num {
            style |= ES_NUMBER as u32;
        }
        let c = self.put("EDIT", "", style, (x + 6, y + 4, w - 12, 20), id, f);
        self.frames.borrow_mut().push((
            self.page,
            RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + H_CTL,
            },
        ));
        c
    }

    unsafe fn edit_multi(&self, x: i32, y: i32, w: i32, h: i32, id: usize) -> HWND {
        const ES_MULTILINE: u32 = 0x0004;
        const ES_AUTOVSCROLL: u32 = 0x0040;
        // 故意不加 WS_VSCROLL：它会让滚动条常显，空框里也挂一条；
        // 只留 ES_AUTOVSCROLL，内容超了系统自己给滚动条。
        let style = WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_MULTILINE | ES_AUTOVSCROLL;
        let c = self.put(
            "EDIT",
            "",
            style,
            (x + 6, y + 5, w - 12, h - 10),
            id,
            theme::Font::Body,
        );
        self.frames.borrow_mut().push((
            self.page,
            RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
        ));
        c
    }

    /// 和输入框同高的小按钮（放在输入框右边成对出现）
    unsafe fn small_button(&self, t: &str, x: i32, y: i32, w: i32, id: usize) -> HWND {
        self.put(
            "BUTTON",
            t,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            (x, y, w, H_CTL),
            id,
            theme::Font::Button,
        )
    }

    /// 只读、可选中复制的一行字（路径、网址）。等宽字体（评审 6.2）
    unsafe fn readonly(&self, t: &str, x: i32, y: i32, w: i32) -> HWND {
        // EDIT 有 8px 左内边距（`put` 里设的 EM_SETMARGINS），不往左挪这 8px，
        // 这段路径就会比上面的标签右移 8px，左边缘永远对不齐。
        self.put(
            "EDIT",
            t,
            (ES_READONLY | ES_AUTOHSCROLL) as u32,
            (x - 8, y, w + 8, H_READONLY),
            0,
            theme::Font::Mono,
        )
    }

    fn begin(&mut self) {
        self.top = self.y;
        self.y += CARD_PAD;
        self.in_card = true;
    }

    fn end(&mut self) {
        self.in_card = false;
        // 上下内边距同值（评审 4.2：卡片内边距 20px）。原来底边是 CARD_PAD - 8，
        // 上 18 下 10，视觉上卡片头重脚轻。
        let bottom = self.y + CARD_PAD;
        self.cards.borrow_mut().push((
            self.page,
            RECT {
                left: CONTENT_X,
                top: self.top,
                right: CONTENT_X + CONTENT_W,
                bottom,
            },
        ));
        self.y = bottom + CARD_GAP;
    }

    /// 「生效时机」：贴在最后一张卡片下面 12px，和卡片组成一个完整的阅读组。
    ///
    /// 评审 4.1：原来固定在页脚分隔线上方，内容少的页（输入 / 外观）卡片挤在上半部、
    /// 一句话孤零零悬在底部，中间一大片无组织空白。贴在卡片下面之后，下面那块留白
    /// 才有了明确边界。页脚只留全局保存提示和三个按钮。
    /// 会议页内容多，不调用它。高 40：最长的一条（词库 / 语音页）要折成两行。
    unsafe fn note(&self, t: &str) {
        let y = self.y - CARD_GAP + GAP_NOTE;
        let c = self.put(
            "STATIC",
            t,
            0,
            (CONTENT_X, y, CONTENT_W, theme::LINE_HELP),
            0,
            theme::Font::Small,
        );
        self.label(c, theme::TEXT_MUTED);
    }

    /// 两行的「生效时机」：手动在语义标点处断行。
    ///
    /// 评审 4.3：让 STATIC 自动换行会把「会议转写档」拆成「会议转 / 写档。」这种孤行。
    /// 文案一个字不改，只是不让系统去猜在哪里断。
    unsafe fn note2(&self, t1: &str, t2: &str) {
        let y = self.y - CARD_GAP + GAP_NOTE;
        for (i, t) in [t1, t2].iter().enumerate() {
            let c = self.put(
                "STATIC",
                t,
                0,
                (
                    CONTENT_X,
                    y + i as i32 * theme::LINE_HELP,
                    CONTENT_W,
                    theme::LINE_HELP,
                ),
                0,
                theme::Font::Small,
            );
            self.label(c, theme::TEXT_MUTED);
        }
    }
}

unsafe fn build_ui(hwnd: HWND) {
    // 先摆一个空的：下面每个页块都通过 `UI.with` 往里写单个句柄，
    // 最后再补上句柄表（nav / pages / cards…）。不然页块里的写入会被末尾的
    // `*u = Ui { .. }` 整个覆盖掉 —— 那种 bug 编译不会报，只会表现为"控件拿不到"。
    UI.with(|u| *u.borrow_mut() = Ui::default());
    let pages: RefCell<[Vec<HWND>; PAGE_COUNT]> = RefCell::new(Default::default());
    let labels: RefCell<Vec<(HWND, u32)>> = RefCell::new(Vec::new());
    let frames: RefCell<Vec<(usize, RECT)>> = RefCell::new(Vec::new());
    let cards: RefCell<Vec<(usize, RECT)>> = RefCell::new(Vec::new());
    let dividers: RefCell<Vec<(usize, RECT)>> = RefCell::new(Vec::new());
    let layers: RefCell<Vec<(HWND, theme::Layer)>> = RefCell::new(Vec::new());

    // 不属于任何页的控件（左栏导航、页脚）：单独一个工厂，层由调用方说
    let chrome = |class: &str,
                  text: &str,
                  style: u32,
                  (x, y, w, h): (i32, i32, i32, i32),
                  id: usize,
                  f: theme::Font,
                  layer: theme::Layer|
     -> HWND {
        let c = child(class, text, style, x, y, w, h, hwnd, id);
        unsafe {
            SendMessageW(c, 0x0030, theme::font(f) as usize, 1);
            if class == "BUTTON" {
                hook_button(c);
            }
        }
        layers.borrow_mut().push((c, layer));
        c
    };

    // ── 左侧栏 ────────────────────────────────────────────
    let mut nav = Vec::with_capacity(PAGE_COUNT);
    for (i, t) in PAGE_TITLES.iter().enumerate() {
        let c = chrome(
            "BUTTON",
            t,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            (NAV_X, nav_y(i), theme::SIDEBAR_W - 2 * NAV_X, NAV_H),
            ID_TAB_FIRST + i,
            theme::Font::Nav,
            theme::Layer::Sidebar,
        );
        nav.push(c);
    }

    // ── 1 输入 ────────────────────────────────────────────
    {
        let p = PAGE_INPUT;
        let mut f = Form::new(hwnd, &pages, &labels, &frames, &cards, &dividers, &layers, p);
        f.title("输入");
        f.desc("候选怎么排，上屏之后要不要接着给联想。");

        f.begin();
        let mut cy = f.y;
        // 评审 5（2001）：等宽双列网格，数字框统一 88px，说明横跨整组
        let colw = (f.iw() - 20) / 2;
        let col2 = f.ix() + colw + 20;
        f.caption("候选列数", f.ix(), cy, colw);
        f.caption("候选行数", col2, cy, colw);
        cy += H_LABEL + GAP_LABEL_CTL;
        let cols = f.edit(f.ix(), cy, 88, ID_COLS, true);
        let rows = f.edit(col2, cy, 88, ID_ROWS, true);
        cy += H_CTL + GAP_CTL_HELP;
        f.help(
            "列 3–9，行 1–9。候选窗收起时只显示 1 行，展开后显示这里设的行数。",
            cy,
            1,
        );
        cy += theme::LINE_HELP;
        f.y = cy;
        f.end();

        f.begin();
        cy = f.y;
        let hint = f.check("上屏一个词后，在下方给出后面常接的词", cy, ID_HINT);
        cy += H_CHECK + GAP_CHECK_HELP;
        f.help("默认关：它挡在光标下方，只想安静打字就不用开。", cy, 1);
        cy += theme::LINE_HELP;
        f.y = cy;
        f.end();
        f.note("生效时机：立即。点「保存」后，下一次按键、下一次上屏就按新设置来，不用重启。");

        UI.with(|u| {
            let mut u = u.borrow_mut();
            u.cols = cols;
            u.rows = rows;
            u.hint = hint;
        });
    }

    // ── 2 外观 ────────────────────────────────────────────
    {
        let p = PAGE_LOOK;
        let mut f = Form::new(hwnd, &pages, &labels, &frames, &cards, &dividers, &layers, p);
        f.title("外观");
        f.desc("候选窗、浮条、菜单的配色。");
        f.begin();
        let mut cy = f.y;
        let dark = f.check("暗色主题（候选窗、浮条、菜单一起变）", cy, ID_DARK);
        cy += H_CHECK + GAP_CHECK_HELP;
        f.help(
            "设置窗口固定浅色；暗色只作用于输入法自己的窗口。",
            cy,
            1,
        );
        cy += theme::LINE_HELP;
        f.y = cy;
        f.end();
        f.note("生效时机：立即。点「保存」后，候选窗、浮条、菜单下一次重绘时换成新主题。");
        UI.with(|u| u.borrow_mut().dark = dark);
    }

    // ── 3 学习 ────────────────────────────────────────────
    {
        let p = PAGE_LEARN;
        let mut f = Form::new(hwnd, &pages, &labels, &frames, &cards, &dividers, &layers, p);
        f.title("学习");
        f.desc("从你的输入里攒个人词库，还是只查不学。");
        f.begin();
        let mut cy = f.y;
        let learn = f.check("从我的输入里学词（关掉就完全不记，只查不学）", cy, ID_LEARN);
        cy += H_CHECK + GAP_CHECK_HELP;
        f.help("学到的词只存在本机，不上传。", cy, 1);
        cy += theme::LINE_HELP;
        f.y = cy;
        f.end();

        f.begin();
        cy = f.y;
        f.caption("误选撤回窗口（毫秒）", f.ix(), cy, 260);
        cy += H_LABEL + GAP_LABEL_CTL;
        let undo = f.edit(f.ix(), cy, 96, ID_UNDO, true);
        cy += H_CTL + GAP_CTL_HELP;
        f.help(
            "上屏之后在这段时间内用退格把刚打出来的字删光，输入法就当作选错了，这次选择不会被记住。0 = 关掉，最大 10000。",
            cy,
            2,
        );
        cy += 2 * theme::LINE_HELP;
        f.y = cy;
        f.end();
        f.note("生效时机：立即。点「保存」后，下一次选词、下一次退格就按新设置来。");
        UI.with(|u| {
            let mut u = u.borrow_mut();
            u.learn = learn;
            u.undo = undo;
        });
    }

    // ── 4 词库 ────────────────────────────────────────────
    {
        let p = PAGE_CORPUS;
        let mut f = Form::new(hwnd, &pages, &labels, &frames, &cards, &dividers, &layers, p);
        f.title("词库");
        f.desc("把 Obsidian 笔记里的词导进候选。");
        f.begin();
        let mut cy = f.y;
        f.caption("笔记目录（Obsidian 库 · 留空 = 不启用）", f.ix(), cy, 460);
        cy += H_LABEL + GAP_LABEL_CTL;
        // 路径用等宽字体；输入框与右侧按钮同高（都是 H_CTL），基线自然对齐
        let corpus = f.edit_mono(f.ix(), cy, f.iw() - 112, ID_CORPUS);
        let _import = f.small_button("立即导入", f.ix() + f.iw() - 104, cy, 104, ID_IMPORT);
        cy += H_CTL + GAP_CTL_HELP;
        f.help(
            "导入会把笔记里的词整理成语料表，只存在本机，之后就能出现在候选里。",
            cy,
            2,
        );
        // 评审 5（2004）：两段说明之间 8px，不要更松
        cy += 2 * theme::LINE_HELP + GAP_CTL_HELP;
        f.help("点「保存」时如果填了目录，也会顺手导入一次。结果显示在窗口下方。", cy, 1);
        cy += theme::LINE_HELP;
        f.y = cy;
        f.end();
        f.note2(
            "生效时机：立即。导入成功后会自动重启输入引擎（几秒），之后打字就能出现笔记里的词；",
            "那一下正在打的拼音会被打断。",
        );
        UI.with(|u| u.borrow_mut().corpus = corpus);
    }

    // ── 5 AI ──────────────────────────────────────────────
    {
        let p = PAGE_AI;
        let mut f = Form::new(hwnd, &pages, &labels, &frames, &cards, &dividers, &layers, p);
        f.title("AI");
        f.desc("选中一段文字，再点浮条里的翻译 / 改写 / 续写。");
        f.begin();
        let mut cy = f.y;
        // 评审 5（2005）：只靠间距分成 启用项 / 提供商单选组 / 接口字段组，
        // 不再靠零散的加粗和不等距来分组
        let ai_enable = f.check("启用 AI（会连到你填的接口地址）", cy, ID_AI_ENABLE);
        cy += H_CHECK + GAP_GROUP;

        f.caption("提供商", f.ix(), cy, 200);
        cy += H_LABEL + GAP_LABEL_CTL;
        let prov_ollama = f.radio("本机 Ollama", f.ix(), cy, 150, ID_AI_PROVIDER_OLLAMA);
        let prov_openai = f.radio("OpenAI 兼容接口", f.ix() + 150, cy, 220, ID_AI_PROVIDER_OPENAI);
        cy += H_CHECK + GAP_GROUP;

        f.caption("接口地址", f.ix(), cy, 200);
        cy += H_LABEL + GAP_LABEL_CTL;
        let ai_endpoint = f.edit_mono(f.ix(), cy, f.iw(), ID_AI_ENDPOINT);
        cy += H_CTL + GAP_GROUP;

        f.caption("模型名", f.ix(), cy, 200);
        cy += H_LABEL + GAP_LABEL_CTL;
        let ai_model = f.edit(f.ix(), cy, f.iw(), ID_AI_MODEL, false);
        cy += H_CTL + GAP_GROUP;

        f.caption("API Key", f.ix(), cy, 200);
        cy += H_LABEL + GAP_LABEL_CTL;
        let ai_key = f.edit(f.ix(), cy, f.iw(), ID_AI_KEY, false);
        cy += H_CTL + GAP_CTL_HELP;

        f.help(
            "ollama 不用填 Key。Key 只存在本机注册表（HKCU）里，不写日志、不上传。",
            cy,
            1,
        );
        cy += theme::LINE_HELP;
        f.y = cy;
        f.end();
        f.note("生效时机：下一次 AI 请求。点「保存」后，下次在浮条里点翻译 / 改写 / 续写就用新设置。");
        UI.with(|u| {
            let mut u = u.borrow_mut();
            u.ai_enable = ai_enable;
            u.ai_provider_ollama = prov_ollama;
            u.ai_provider_openai = prov_openai;
            u.ai_endpoint = ai_endpoint;
            u.ai_model = ai_model;
            u.ai_key = ai_key;
        });
    }

    // ── 6 会议 ────────────────────────────────────────────
    {
        let p = PAGE_MEETING;
        let mut f = Form::new(hwnd, &pages, &labels, &frames, &cards, &dividers, &layers, p);
        f.title("会议");
        f.desc("线上会议一键入会听记，线下会议录音后转写。");

        f.begin();
        let mut cy = f.y;
        f.caption(
            "线上会议：把邀请整段粘进来（微信 / 短信里的文字都行）",
            f.ix(),
            cy,
            460,
        );
        cy += H_LABEL + GAP_LABEL_CTL;
        let meeting_invite = f.edit_multi(f.ix(), cy, f.iw(), 72, ID_MEETING_INVITE);
        cy += 72 + GAP_CTL_HELP;
        // 四个按钮同规格同字重（评审 3.4 的第二个选项）：这一组没有唯一主操作，
        // 靠加粗某一个建立层级只会让人猜
        let _join = f.small_button("解析并入会", f.ix(), cy, 108, ID_MEETING_JOIN);
        let join_rec = f.small_button("入会并听记", f.ix() + 116, cy, 108, ID_MEETING_JOIN_REC);
        let _schedule = f.small_button("排期听记", f.ix() + 232, cy, 96, ID_MEETING_SCHEDULE);
        let _cancel = f.small_button("取消排期", f.ix() + 336, cy, 96, ID_MEETING_CANCEL);
        cy += H_CTL + GAP_CTL_HELP;
        f.help(
            "排期会在会前 5 分钟弹框问你要不要替你入会；选替你就自动入会、录音、到点自动停、转写归档。",
            cy,
            1,
        );
        cy += theme::LINE_HELP;
        f.y = cy;
        f.end();

        f.begin();
        cy = f.y;
        f.caption("录音目录（留空 = %LOCALAPPDATA%\\inklink\\record）", f.ix(), cy, 460);
        cy += H_LABEL + GAP_LABEL_CTL;
        let record_dir = f.edit_mono(f.ix(), cy, f.iw(), ID_REC_DIR);
        cy += H_CTL + GAP_GROUP;
        f.caption("会议记录目录（留空 = 跟随词库页的笔记目录）", f.ix(), cy, 460);
        cy += H_LABEL + GAP_LABEL_CTL;
        let meeting_dir = f.edit_mono(f.ix(), cy, f.iw(), ID_MEETING_DIR);
        cy += H_CTL + GAP_CTL_HELP;
        let rec_toggle = f.small_button("开始录音", f.ix(), cy, 108, ID_REC_TOGGLE);
        let rec_transcribe = f.small_button("转写录音", f.ix() + 116, cy, 108, ID_REC_TRANSCRIBE);
        cy += H_CTL;
        f.y = cy;
        f.end();

        // 会议页控件多，这一页不放「生效时机」（会和卡片挤在一起）
        UI.with(|u| {
            let mut u = u.borrow_mut();
            u.meeting_invite = meeting_invite;
            u.meeting_join_rec = join_rec;
            u.record_dir = record_dir;
            u.meeting_dir = meeting_dir;
            u.rec_toggle = rec_toggle;
            u.rec_transcribe = rec_transcribe;
        });
    }

    // ── 7 语音 ────────────────────────────────────────────
    {
        let p = PAGE_VOICE;
        let mut f = Form::new(hwnd, &pages, &labels, &frames, &cards, &dividers, &layers, p);
        f.title("语音");
        f.desc("语音要模型才能用。只下一次，之后全程离线：不上传、不联网。");
        f.begin();
        let mut cy = f.y;

        // 评审 5（2007）：每档一行两列网格 —— 左侧「标题 + 状态」，右侧按钮；
        // 两档之间一条浅分隔线，「模型目录」再单独拉开一组。
        let btn_w = 104;
        let state_w = f.iw() - btn_w - 20;

        f.caption("省电档听写 · 约 30 MB · 说话上屏用，词准度一般", f.ix(), cy, 460);
        cy += H_LABEL + GAP_LABEL_CTL;
        let state_dic = f.put(
            "STATIC",
            "未检测",
            0,
            (f.ix(), cy + 6, state_w, H_READONLY),
            0,
            theme::Font::Small,
        );
        labels.borrow_mut().push((state_dic, theme::TEXT_SECONDARY));
        let dl_dic = f.small_button("下载", f.ix() + f.iw() - btn_w, cy, btn_w, ID_VOICE_DICTATION);
        cy += H_CTL + GAP_GROUP;
        f.divider(cy - GAP_GROUP / 2);

        f.caption("会议转写 · 约 229 MB · 会议纪要、录音转写用，专有名词准得多", f.ix(), cy, 460);
        cy += H_LABEL + GAP_LABEL_CTL;
        let state_meet = f.put(
            "STATIC",
            "未检测",
            0,
            (f.ix(), cy + 6, state_w, H_READONLY),
            0,
            theme::Font::Small,
        );
        labels.borrow_mut().push((state_meet, theme::TEXT_SECONDARY));
        let dl_meet = f.small_button("下载", f.ix() + f.iw() - btn_w, cy, btn_w, ID_VOICE_MEETING);
        cy += H_CTL + GAP_GROUP;
        f.divider(cy - GAP_GROUP / 2);

        f.caption("模型目录", f.ix(), cy, 200);
        cy += H_LABEL + GAP_LABEL_CTL;
        let voice_dir = f.readonly("", f.ix(), cy, f.iw());
        cy += H_READONLY + GAP_CTL_HELP;

        let progress = f.put(
            "STATIC",
            "",
            0,
            (f.ix(), cy, f.iw(), 2 * theme::LINE_HELP),
            0,
            theme::Font::Small,
        );
        labels.borrow_mut().push((progress, theme::TEXT_SECONDARY));
        cy += 2 * theme::LINE_HELP;
        f.y = cy;
        f.end();
        f.note2(
            "生效时机：下完就能用，不用重启。浮条麦克风 →「语音上屏」用省电档；",
            "「会议录音」会后转写用会议转写档。",
        );
        UI.with(|u| {
            let mut u = u.borrow_mut();
            u.voice_state_dic = state_dic;
            u.voice_state_meet = state_meet;
            u.voice_dl_dic = dl_dic;
            u.voice_dl_meet = dl_meet;
            u.voice_dir = voice_dir;
            u.voice_progress = progress;
        });
    }

    // ── 8 关于 ────────────────────────────────────────────
    {
        let p = PAGE_ABOUT;
        let mut f = Form::new(hwnd, &pages, &labels, &frames, &cards, &dividers, &layers, p);
        f.title("关于");
        f.desc("Windows 上的开源中文输入法。");
        f.begin();
        let mut cy = f.y;
        // 左边 64px 产品图标（父窗口画），右边两行：名字版本 + 许可证，整块与图标垂直居中
        let badge = RECT {
            left: f.ix(),
            top: cy,
            right: f.ix() + ABOUT_ICON,
            bottom: cy + ABOUT_ICON,
        };
        let tx = f.ix() + ABOUT_ICON + 16;
        let tw = f.iw() - ABOUT_ICON - 16;
        f.put(
            "STATIC",
            &format!("inklink {}", env!("CARGO_PKG_VERSION")),
            0,
            (tx, cy + 12, tw, 22),
            0,
            theme::Font::Section,
        );
        // 许可证是辅助文字（评审 5（2008））
        let lic = f.put(
            "STATIC",
            "许可证：GPL-3.0（基础词库衍生自 rime-ice，同为 GPL-3.0）",
            0,
            (tx, cy + 38, tw, H_LABEL),
            0,
            theme::Font::Small,
        );
        f.label(lic, theme::TEXT_MUTED);
        cy += ABOUT_ICON + GAP_GROUP;

        // 三组信息统一 20px 组间距、6px 标签到内容；路径与网址走等宽字体
        f.caption("出问题时运行诊断工具，它会生成一份报告", f.ix(), cy, 420);
        cy += H_LABEL + GAP_LABEL_CTL;
        f.readonly(DIAGNOSE_PATH, f.ix(), cy, f.iw());
        cy += H_READONLY + GAP_GROUP;
        f.caption("项目主页", f.ix(), cy, 200);
        cy += H_LABEL + GAP_LABEL_CTL;
        f.readonly(PROJECT_URL, f.ix(), cy, f.iw());
        cy += H_READONLY;
        f.y = cy;
        f.end();
        UI.with(|u| u.borrow_mut().about_badge = Some(badge));
    }

    // ── 底部：状态行和三个按钮排在同一行 ────────────────────
    // 左：状态行（点完「保存」/「导入」之后的结果写在这里）。
    // 右：幽灵「全部恢复默认」· 次按钮「关闭」· 主按钮「保存」—— 一屏只有一支实心按钮。
    let by = CLIENT_H - FOOTER_H + 16;
    let save_x = CONTENT_X + CONTENT_W - 92;
    let close_x = save_x - 8 - 76;
    // 评审 3.4：「全部恢复默认」是低强调操作，和「关闭」拉开 20px，别像一排等权按钮
    let reset_x = close_x - 20 - 112;
    let status = chrome(
        "STATIC",
        "改完点「保存」。多数改动立即生效。",
        0,
        (CONTENT_X, by, reset_x - CONTENT_X - 16, H_BTN),
        0,
        theme::Font::Small,
        theme::Layer::Content,
    );
    labels.borrow_mut().push((status, theme::TEXT_MUTED));

    let _save = chrome("BUTTON", "保存", WS_TABSTOP | BS_OWNERDRAW as u32, (save_x, by, 92, H_BTN), ID_SAVE, theme::Font::Button, theme::Layer::Content);
    let _close = chrome("BUTTON", "关闭", WS_TABSTOP | BS_OWNERDRAW as u32, (close_x, by, 76, H_BTN), ID_CLOSE, theme::Font::Button, theme::Layer::Content);
    let _reset = chrome("BUTTON", "全部恢复默认", WS_TABSTOP | BS_OWNERDRAW as u32, (reset_x, by, 112, H_BTN), ID_RESET, theme::Font::Button, theme::Layer::Content);

    UI.with(|u| {
        let mut u = u.borrow_mut();
        u.status = status;
        u.hwnd = hwnd;
        u.nav = nav;
        u.pages = pages.into_inner();
        u.cards = cards.into_inner();
        u.dividers = dividers.into_inner();
        u.frames = frames.into_inner();
        u.labels = labels.into_inner();
        u.layers = layers.into_inner();
    });
    fill_form(&UI.with(|u| u.borrow().to_snapshot()), &load_config());
    show_page(&UI.with(|u| u.borrow().to_snapshot()), PAGE_INPUT);
}

// ── 导入后重启引擎（任务 C，方案 1）────────────────────────────
//
// 引擎只在启动时读 corpus.tsv / entities.tsv，导入完不重启就等于没导。
// 这里结束旧引擎后**立刻自己拉起新的**，不留给 DLL 的 ensure_engine：那条路是在
// 宿主应用的 UI 线程里拉引擎，最多要等 2 秒，会让用户打下一个字时卡一下。

/// 引擎管道名，和 `tsf/src/ipc.rs` 的 `PIPE_NAME` 一致。
const ENGINE_PIPE: &str = r"\\.\pipe\inklink-engine";
/// 和 `tsf/src/ipc.rs` 的 `engine_exe_path()` 同一个回退位置。
const ENGINE_FALLBACK: &str = r"C:\inklink-engine\rime-server.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 引擎可执行文件：`HKLM\SOFTWARE\inklink\EnginePath` > 默认安装位置（与 DLL 同一规则）。
fn engine_exe_path() -> Option<std::path::PathBuf> {
    let key = wide(r"SOFTWARE\inklink");
    let value = wide("EnginePath");
    let mut buf = [0u16; 512];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: 标准注册表读取，缓冲区大小按字节给出
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut core::ffi::c_void,
            &mut size,
        )
    };
    if rc == 0 {
        let len = (size as usize / 2).saturating_sub(1).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        if !s.trim().is_empty() {
            return Some(std::path::PathBuf::from(s.trim()));
        }
    }
    let p = std::path::Path::new(ENGINE_FALLBACK);
    p.exists().then(|| p.to_path_buf())
}

/// 管道还在不在（有实例就算在，哪怕实例都忙）。
fn engine_pipe_exists() -> bool {
    let name = wide(ENGINE_PIPE);
    // SAFETY: 纯查询；1ms 是为了不落到 0 = "用管道的默认超时"
    unsafe { WaitNamedPipeW(name.as_ptr(), 1) != 0 || GetLastError() != ERROR_FILE_NOT_FOUND }
}

fn wait_until(limit: std::time::Duration, cond: impl Fn() -> bool) -> bool {
    let start = std::time::Instant::now();
    loop {
        if cond() {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// 结束旧引擎、拉起新引擎，返回给状态行的一句话。
fn restart_engine() -> String {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let Some(exe) = engine_exe_path() else {
        return "没找到输入引擎（rime-server.exe），新词要等引擎下次启动才生效。".into();
    };
    // /F：引擎没有"请退出"的报文。它写词库都是先写临时文件再换名，强杀不会留下半个文件
    let _ = Command::new("taskkill")
        .args(["/IM", "rime-server.exe", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    // 等旧进程的管道消失（单例互斥量随进程一起释放），否则新进程会以为"已有实例"直接退出
    if !wait_until(std::time::Duration::from_secs(3), || !engine_pipe_exists()) {
        return "旧的输入引擎没能结束（可能是权限不够），新词要等重启电脑后生效。".into();
    }
    // 两次机会：旧进程刚死、互斥量还没完全释放时，新进程会自己退出，再拉一次就好
    for _ in 0..2 {
        let child = Command::new(&exe)
            .arg("--serve")
            .current_dir(exe.parent().unwrap_or(std::path::Path::new(".")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => return format!("输入引擎没能重启（{e}），下一次按键会自动再拉起。"),
        };
        let up = wait_until(std::time::Duration::from_secs(5), engine_pipe_exists);
        if up {
            return "输入引擎已重启，现在打字就能打出笔记里的词。".into();
        }
        if !matches!(child.try_wait(), Ok(Some(_))) {
            // 进程还活着，只是 librime 初始化慢（首次部署会多花几秒）
            return "输入引擎正在重启，过几秒再打字就能打出笔记里的词。".into();
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    "输入引擎没能重启，下一次按键会自动再拉起。".into()
}

/// 语料相关的三个文件此刻的内容（读不到算空）。用来判断导入有没有真的改变什么。
fn corpus_snapshot() -> Vec<Vec<u8>> {
    let ent = dirs_entities();
    let next = ent.with_file_name("entities-next.tsv");
    [dirs_corpus(), ent, next]
        .iter()
        .map(|p| std::fs::read(p).unwrap_or_default())
        .collect()
}

/// 导入，导入成功且语料确实变了就重启引擎，让新词立刻生效。
///
/// 语料没变（比如只改了列数又点了保存）就不重启：重启会打断正在打的拼音，没必要。
fn import_and_reload(notes: &str, exe_dir: &std::path::Path) -> String {
    let before = corpus_snapshot();
    let msg = import_all(notes, exe_dir);
    if msg.starts_with("导入失败") {
        return msg;
    }
    if corpus_snapshot() == before {
        return format!("{msg}语料没有变化，不用重启引擎。");
    }
    set_status_now(&format!("{msg}正在重启输入引擎…"));
    format!("{msg}{}", restart_engine())
}

/// 改状态行并立刻重绘：导入和重启引擎期间消息循环是停着的，不手动刷就看不到进度。
fn set_status_now(msg: &str) {
    UI.with(|u| unsafe {
        let h = u.borrow().status;
        set_text(h, msg);
        UpdateWindow(h);
    });
}
/// 只导入、不保存设置：给用户一个"我现在就想生成"的按钮。
fn on_import() {
    let ui = UI.with(|u| u.borrow().to_snapshot());
    let notes = text_of(ui.corpus).trim().to_string();
    if notes.is_empty() {
        set_status("先在上面填笔记目录，再点导入。");
        return;
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .unwrap_or_default();
    set_status_now("正在导入笔记…");
    let msg = import_and_reload(&notes, &exe_dir);
    set_status(&msg);
}

/// 生成语料表 + 实体表，返回一句人话（状态行直接显示）。
///
/// 实体是 M3 的东西：抽不到不算失败（笔记里没有 `负责人：` 这类结构很正常），
/// 只在有结果时附在后面。
fn import_all(notes: &str, exe_dir: &std::path::Path) -> String {
    let dir = std::path::Path::new(notes);
    let corpus_out = dirs_corpus();
    let mut msg = match corpus::rebuild(dir, &corpus_out, exe_dir) {
        Ok(r) => format!("导入完成：{} 篇笔记 / {} 条语料", r.files, r.entries),
        Err(e) => return format!("导入失败：{e}"),
    };
    let entities_out = dirs_entities();
    if let Ok(r) = corpus::extract_entities(dir, &entities_out, exe_dir) {
        if r.entries > 0 {
            msg.push_str(&format!(" / {} 个实体", r.entries));
        }
        if r.next_edges > 0 {
            msg.push_str(&format!(" / {} 条关联", r.next_edges));
        }
    }
    msg.push('。');
    msg
}

// ── 会议页（M5.5）────────────────────────────────────────────
// 这一页只做两件事：把邀请变成"客户端入会"，把麦克风声音变成录音文件。
// 干活的脚本随安装包放在 exe 同目录：inklink-meeting.exe / record-voice.ps1 / asr-sensevoice.py。

static REC_CHILD: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

fn local_inklink_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    base.join("inklink")
}

/// 录音目录：用户在设置里填了就用它，没填走默认。每次现读注册表，
/// 所以改完点「保存」立刻生效，不用重启设置窗。
fn record_dir() -> std::path::PathBuf {
    let custom = load_config().record_dir;
    let t = custom.trim();
    if !t.is_empty() {
        return std::path::PathBuf::from(t);
    }
    local_inklink_dir().join("record")
}

fn rec_stop_file() -> std::path::PathBuf {
    local_inklink_dir().join("rec.stop")
}

/// 有 recorder 正占着 `rec.lock` 吗？
///
/// 录音脚本用 `FileShare.None` 的独占句柄持有这个文件，第二个进程打不开就只能等。
/// 这里用 `share_mode(0)` 探一口气：只有真的共享冲突才算"有"。
/// 注意：这不是"文件存在"判断 —— 进程崩了句柄由系统释放，文件留着也不会误判。
fn recorder_running() -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let path = local_inklink_dir().join("rec.lock");
    match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&path)
    {
        Ok(_) => false,
        Err(e) => e.raw_os_error() == Some(ERROR_SHARING_VIOLATION),
    }
}

/// 多行文本框的内容（邀请可能几百字，`text_of` 的 512 缓冲不够）。
fn text_of_long(h: HWND) -> String {
    let mut buf = vec![0u16; 8192];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    let n = if n < 0 { 0 } else { n as usize };
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

fn exe_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .unwrap_or_default()
}

/// 排期听记：把邀请交给 meeting-schedule.ps1，按会议时间排「会前 N 分钟提醒」。
///
/// 为什么不在设置窗里自己算时间：解析/时区/格式差异都在 PowerShell 脚本里处理过，
/// 设置窗只负责"把邀请写过去、把结果念给用户听"（脚本输出带 OK:/FAIL: 前缀）。
fn on_meeting_schedule() {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let ui = UI.with(|u| u.borrow().to_snapshot());
    let text = text_of_long(ui.meeting_invite);
    if text.trim().is_empty() {
        set_status("先把会议邀请粘到上面的框里（要含会议时间，比如 2026-12-03 10:30）。");
        return;
    }
    let script = exe_dir().join("meeting-schedule.ps1");
    if !script.is_file() {
        set_status("找不到 meeting-schedule.ps1 —— 重新部署一次再试。");
        return;
    }
    let inv = std::env::temp_dir().join("inklink-invite.txt");
    if std::fs::write(&inv, text.as_bytes()).is_err() {
        set_status("写临时文件失败，检查 %TEMP% 权限。");
        return;
    }
    set_status_now("正在排期…");
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script)
        .arg("-InviteFile")
        .arg(&inv)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let line = stdout
                .lines()
                .find(|l| l.starts_with("OK:") || l.starts_with("FAIL:"))
                .unwrap_or("排期没有输出结果");
            let msg = line.trim_start_matches("OK: ").trim_start_matches("FAIL: ");
            set_status(msg);
        }
        Err(e) => set_status(&format!("排期脚本没跑起来：{e}")),
    }
}

fn on_meeting_join() {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let ui = UI.with(|u| u.borrow().to_snapshot());
    let text = text_of_long(ui.meeting_invite);
    if text.trim().is_empty() {
        set_status("先把会议邀请粘到上面的框里（整段，含会议号）。");
        return;
    }
    let exe = exe_dir().join("inklink-meeting.exe");
    if !exe.is_file() {
        set_status("找不到 inklink-meeting.exe —— 重新部署一次（tools\\deploy-local.ps1）再试。");
        return;
    }
    // 命令行转义在 Windows 上很脆：邀请写临时文件，让解析器自己读
    let inv = std::env::temp_dir().join("inklink-invite.txt");
    if std::fs::write(&inv, text.as_bytes()).is_err() {
        set_status("写临时文件失败，检查 %TEMP% 权限。");
        return;
    }
    set_status_now("正在解析邀请并唤起客户端…");
    match Command::new(&exe)
        .arg(&inv)
        .arg("--launch")
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) => {
            let s = String::from_utf8_lossy(&out.stdout);
            let mut parts: Vec<String> = Vec::new();
            for line in s.lines() {
                let t = line.trim();
                if t.starts_with("客户端") || t.starts_with("目标") || t.contains("已唤起") {
                    parts.push(t.to_string());
                }
            }
            let msg = if parts.is_empty() {
                "已发出入会请求，看看会议客户端起来没有。".to_string()
            } else {
                parts.join(" ｜ ")
            };
            set_status(&msg);
        }
        Err(e) => set_status(&format!("唤起失败：{e}")),
    }
}

fn on_meeting_join_rec(hwnd: HWND) {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    // 已在听记中（编排子进程还活着）：这一刀是"停止"——写 rec.stop 让录音收尾、
    // 触发脚本自动转写。不在听记中：起一条完整链路。
    let running = {
        let mut g = MEETREC_CHILD.lock().unwrap_or_else(|p| p.into_inner());
        match g.as_mut() {
            None => false,
            Some(c) => match c.try_wait().ok().flatten() {
                Some(_) => {
                    *g = None;
                    false
                }
                None => true,
            },
        }
    };
    if running {
        let _ = std::fs::write(rec_stop_file(), b"stop");
        set_status("正在停止：录音收尾后会自动转写出 .md。");
        return;
    }

    let ui = UI.with(|u| u.borrow().to_snapshot());
    let text = text_of_long(ui.meeting_invite);
    if text.trim().is_empty() {
        set_status("先把会议邀请粘到上面的框里（整段，含会议号）。");
        return;
    }
    let script = exe_dir().join("meeting-record.ps1");
    if !script.is_file() {
        set_status("找不到 meeting-record.ps1 —— 重新部署一次再试。");
        return;
    }
    let inv = std::env::temp_dir().join("inklink-invite.txt");
    if std::fs::write(&inv, text.as_bytes()).is_err() {
        set_status("写临时文件失败，检查 %TEMP% 权限。");
        return;
    }
    let stage = local_inklink_dir().join("meeting.stage");
    let spawned = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&script)
        .arg("-InviteFile")
        .arg(&inv)
        .arg("-StageFile")
        .arg(&stage)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    match spawned {
        Ok(c) => {
            // 编排脚本内部会调 record-voice / asr，各自有超时与锁兜底（见 #2/#3/#4）。
            *MEETREC_CHILD.lock().unwrap_or_else(|p| p.into_inner()) = Some(c);
            unsafe { SetTimer(hwnd, TIMER_MEET, 1000, None) };
            set_status("听记中…入会后自动录音，点「停止听记」结束。");
            UI.with(|u| unsafe { set_text(u.borrow().meeting_join_rec, "停止听记") });
        }
        Err(e) => set_status(&format!("听记没能启动：{e}")),
    }
}

/// 正在跑的听记编排子进程（同一时刻只允许一个）。
static MEETREC_CHILD: std::sync::Mutex<Option<std::process::Child>> =
    std::sync::Mutex::new(None);
const TIMER_MEET: usize = 3;

/// WM_TIMER 每秒调一次：把 meeting.stage 最后一条刷到状态行；子进程退出即收尾。
fn poll_meeting_stage(hwnd: HWND) {
    let line = std::fs::read_to_string(local_inklink_dir().join("meeting.stage"))
        .ok()
        .and_then(|s| {
            s.lines()
                .next_back()
                .filter(|l| !l.trim().is_empty())
                .map(|l| l.split('|').next().unwrap_or("").to_string())
        });
    if let Some(l) = line {
        set_status(&l);
    }
    let exited = {
        let mut g = MEETREC_CHILD.lock().unwrap_or_else(|p| p.into_inner());
        match g.as_mut() {
            None => true,
            Some(c) => c.try_wait().ok().flatten().is_some(),
        }
    };
    if exited {
        let _ = unsafe { KillTimer(hwnd, TIMER_MEET) };
        *MEETREC_CHILD.lock().unwrap_or_else(|p| p.into_inner()) = None;
        UI.with(|u| unsafe { set_text(u.borrow().meeting_join_rec, "入会并听记") });
    }
}

fn on_rec_toggle() {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let mut slot = REC_CHILD.lock().unwrap_or_else(|p| p.into_inner());
    // 别的入口（浮条 / 另一个设置窗）起的录音也算"在录"：此时再点就是停它，
    // 而不是并排再起一个 recorder —— 后者会抢同一个 wav 目录、互相覆盖。
    if slot.is_some() || recorder_running() {
        let _ = std::fs::write(rec_stop_file(), b"stop");
        if let Some(mut c) = slot.take() {
            let _ = c.try_wait();
        }
        let _ = std::fs::remove_file(local_inklink_dir().join("recording.on"));
        UI.with(|u| unsafe { set_text(u.borrow().rec_toggle, "开始录音") });
        set_status("已停止录音。");
        return;
    }
    let dir = record_dir();
    let _ = std::fs::create_dir_all(&dir);
    let script = exe_dir().join("record-voice.ps1");
    if !script.is_file() {
        set_status("找不到 record-voice.ps1 —— 重新部署一次再试。");
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let wav = dir.join(format!("rec-{stamp}.wav"));
    let _ = std::fs::remove_file(rec_stop_file());
    let child = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script)
        .arg("-Source")
        .arg("mic")
        .arg("-Out")
        .arg(&wav)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    match child {
        Ok(c) => {
            *slot = Some(c);
            UI.with(|u| unsafe { set_text(u.borrow().rec_toggle, "停止录音") });
            set_status("录音中…再点一次「停止录音」结束。");
        }
        Err(e) => set_status(&format!("录音没能启动：{e}")),
    }
}

fn on_rec_transcribe(hwnd: HWND) {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    // 同一时刻只跑一个转写：上一个还没退出就先问一句，不并行抢模型。
    {
        let mut g = ASR_CHILD.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(c) = g.as_mut() {
            if c.try_wait().ok().flatten().is_none() {
                set_status("上一次转写还没跑完，等它结束再点。");
                return;
            }
        }
        *g = None;
    }
    let dir = record_dir();
    let latest = std::fs::read_dir(&dir).ok().and_then(|it| {
        it.flatten()
            .filter(|e| e.path().extension().map(|x| x == "wav").unwrap_or(false))
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
            .map(|e| e.path())
    });
    let Some(wav) = latest else {
        set_status("还没有录音文件，先点「开始录音」。");
        return;
    };
    let status_file = local_inklink_dir().join("asr.status");
    // 优先 inklink-voice.exe（Rust+ONNX，ADR-0011）：模型自带、无需 Python。
    // 模型目录按 exe 同目录 models\（M5.2 发布布局）。
    let voice = exe_dir().join("inklink-voice.exe");
    let spawned = if voice.is_file() {
        let model_dir = exe_dir().join("models");
        let ok = model_dir.join("model.int8.onnx").is_file();
        if !ok {
            set_status("voice.exe 在，但 models\\ 里没有模型 —— 先放模型或等 Python 兜底。");
            None
        } else {
            Command::new(&voice)
                .arg("transcribe")
                .arg(&wav)
                .arg("--model-dir")
                .arg(&model_dir)
                .arg("--threads")
                .arg("4")
                // 归档：落到 <笔记目录>\会议记录\YYYY-MM-DD-<录音名>.md（协议与 Python 版一致）
                .arg("--archive")
                .arg("--status")
                .arg(&status_file)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .ok()
        }
    } else {
        None
    };
    // 兜底：老 Python 路径（voice.exe 或模型缺失时——同事的 2.2.26 机器）
    let spawned = match spawned {
        Some(c) => Some(c),
        None => {
            let script = exe_dir().join("asr-sensevoice.py");
            if !script.is_file() {
                set_status("找不到 inklink-voice.exe 和 asr-sensevoice.py —— 重新部署一次再试。");
                return;
            }
            Command::new("python")
                .arg(&script)
                .arg("--wav")
                .arg(&wav)
                .arg("--seconds")
                .arg("7200")
                .arg("--archive")
                .arg("--status")
                .arg(&status_file)
                .env("ASR_STATUS_FILE", &status_file)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .ok()
        }
    };
    match spawned {
        Some(c) => {
            // 定时器只在转写期间开：每秒读一次 asr.status 最后一条刷新状态行，
            // 到终态就关表。SenseVoice 没有流式进度，给的是诚实的阶段文本。
            *ASR_CHILD.lock().unwrap_or_else(|p| p.into_inner()) = Some(c);
            unsafe { SetTimer(hwnd, TIMER_ASR, 1000, None) };
            set_status("转写中：启动…");
            UI.with(|u| unsafe { set_text(u.borrow().rec_transcribe, "转写中…") });
        }
        None => set_status("转写没能启动（voice.exe 与 python 都没成）"),
    }
}

/// 正在跑的转写子进程（同一时刻只允许一个，见 on_rec_transcribe）。
static ASR_CHILD: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);
const TIMER_ASR: usize = 2;

/// WM_TIMER 每秒调一次：把 asr.status 最后一条阶段文本刷到状态行；
/// 进程退出后关定时器（终态行本身已由脚本写进状态文件，用户还能回看）。
fn poll_asr_status(hwnd: HWND) {
    let line = std::fs::read_to_string(local_inklink_dir().join("asr.status"))
        .ok()
        .and_then(|s| {
            s.lines().next_back().map(|l| {
                let mut it = l.splitn(2, '|');
                let stage = it.next().unwrap_or("").to_string();
                let arg = it.next().unwrap_or("").to_string();
                match stage.as_str() {
                    "完成" if !arg.is_empty() => format!("转写完成：{arg}"),
                    "失败" if !arg.is_empty() => format!("转写失败：{arg}"),
                    _ => stage,
                }
            })
        });
    if let Some(l) = line {
        set_status(&l);
    }
    let exited = {
        let mut g = ASR_CHILD.lock().unwrap_or_else(|p| p.into_inner());
        match g.as_mut() {
            None => true,
            Some(c) => c.try_wait().ok().flatten().is_some(),
        }
    };
    if exited {
        let _ = unsafe { KillTimer(hwnd, TIMER_ASR) };
        *ASR_CHILD.lock().unwrap_or_else(|p| p.into_inner()) = None;
        UI.with(|u| unsafe { set_text(u.borrow().rec_transcribe, "转写录音") });
    }
}

// ── 语音页：模型状态与下载（ADR-0011 的「模型下载器」）────────────
//
// 分工：本文件只做界面和编排，真正的下载在 inklink-voice.exe fetch-model 里
// （WinHTTP + Range 续传 + 大小校验）。选独立进程而不是在设置窗里开线程，
// 是为了让「点下载 → 关掉设置窗」也能继续下——子进程不跟着窗口死。

/// 正在跑的下载子进程（同一时刻只允许一个）
static VOICE_CHILD: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);
const TIMER_MODEL: usize = 4;

fn voice_exe() -> Option<std::path::PathBuf> {
    let p = exe_dir().join("inklink-voice.exe");
    p.is_file().then_some(p)
}

/// 模型目录：和 voice 主程序查的第一顺位一致（%LOCALAPPDATA%\inklink\models）。
fn voice_models_dir() -> std::path::PathBuf {
    local_inklink_dir().join("models")
}

fn fmt_mb(bytes: u64) -> String {
    if bytes >= 100 * 1024 * 1024 {
        format!("{:.0} MB", bytes as f64 / 1048576.0)
    } else if bytes >= 10 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / 1048576.0)
    } else {
        format!("{} KB", bytes / 1024)
    }
}

/// 问 voice.exe 两个档位就绪没有（同步，几十毫秒），把结果刷到页面上。
fn voice_refresh() {
    use std::os::windows::process::CommandExt;
    let ui = UI.with(|u| u.borrow().to_snapshot());
    unsafe { set_text(ui.voice_dir, &voice_models_dir().display().to_string()) };
    let mut dic = "未检测".to_string();
    let mut meet = "未检测".to_string();
    let mut dic_ok = false;
    let mut meet_ok = false;
    match voice_exe() {
        None => {
            dic = "找不到 inklink-voice.exe —— 重新部署一次".to_string();
            meet = String::new();
        }
        Some(exe) => {
            let out = std::process::Command::new(&exe)
                .arg("check-model")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            match out {
                Ok(o) => {
                    for line in String::from_utf8_lossy(&o.stdout).lines() {
                        let mut it = line.split('|');
                        let state = it.next().unwrap_or("");
                        let key = it.next().unwrap_or("");
                        let arg = it.next().unwrap_or("");
                        let (label, ok) = if state == "ready" {
                            (
                                format!("已就绪（{}）", fmt_mb(arg.parse().unwrap_or(0))),
                                true,
                            )
                        } else {
                            let n = arg.split(',').filter(|x| !x.is_empty()).count();
                            (format!("未下载（缺 {n} 个文件）"), false)
                        };
                        match key {
                            "dictation" => {
                                dic = label;
                                dic_ok = ok;
                            }
                            "meeting" => {
                                meet = label;
                                meet_ok = ok;
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) => {
                    dic = format!("问不了 voice.exe：{e}");
                    meet = String::new();
                }
            }
        }
    }
    unsafe {
        set_text(ui.voice_state_dic, &dic);
        set_text(ui.voice_state_meet, &meet);
        // 已就绪也给按钮：文件大小不对时「重新下载」是唯一的修复手段
        set_text(ui.voice_dl_dic, if dic_ok { "重新下载" } else { "下载" });
        set_text(ui.voice_dl_meet, if meet_ok { "重新下载" } else { "下载" });
    }
}

fn voice_busy() -> bool {
    let mut g = VOICE_CHILD.lock().unwrap_or_else(|p| p.into_inner());
    match g.as_mut() {
        None => false,
        Some(c) => !matches!(c.try_wait(), Ok(Some(_))),
    }
}

fn on_voice_download(hwnd: HWND, tier: &str) {
    use std::os::windows::process::CommandExt;
    let ui = UI.with(|u| u.borrow().to_snapshot());
    if voice_busy() {
        set_status("已经有一个下载在跑了，等它完。");
        return;
    }
    let exe = match voice_exe() {
        Some(e) => e,
        None => {
            set_status("找不到 inklink-voice.exe —— 重新部署一次再试。");
            return;
        }
    };
    let status = local_inklink_dir().join("model.status");
    let _ = std::fs::remove_file(&status);
    let child = std::process::Command::new(&exe)
        .args(["fetch-model", tier, "--status"])
        .arg(&status)
        // 输出全丢：进度走 model.status，错误也在里面。管道不读会把子进程堵死。
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    match child {
        Ok(c) => {
            *VOICE_CHILD.lock().unwrap_or_else(|p| p.into_inner()) = Some(c);
            let name = if tier == "meeting" { "会议转写" } else { "省电档听写" };
            unsafe {
                enable_window(ui.voice_dl_dic, 0);
                enable_window(ui.voice_dl_meet, 0);
                set_text(ui.voice_progress, &format!("开始下载{name}…"));
                SetTimer(hwnd, TIMER_MODEL, 500, None);
            }
            set_status("下载在后台跑，关掉这个窗口也会继续。");
        }
        Err(e) => set_status(&format!("下载器没能启动：{e}")),
    }
}

/// WM_TIMER 500ms：把 model.status 的最后一行翻成人话，子进程退出后收尾。
fn poll_model_status(hwnd: HWND) {
    let ui = UI.with(|u| u.borrow().to_snapshot());
    let line = std::fs::read_to_string(local_inklink_dir().join("model.status"))
        .ok()
        .and_then(|s| s.lines().next_back().map(|l| l.to_string()));
    if let Some(l) = line {
        let f: Vec<&str> = l.split('|').collect();
        let state = f.first().copied().unwrap_or("");
        let file = f.get(2).copied().unwrap_or("");
        let done: u64 = f.get(3).and_then(|x| x.parse().ok()).unwrap_or(0);
        let total: u64 = f.get(4).and_then(|x| x.parse().ok()).unwrap_or(0);
        let msg = f.get(5).copied().unwrap_or("");
        let text = match state {
            "downloading" => {
                let what = if file.is_empty() { "模型" } else { file };
                if total > 0 {
                    format!(
                        "正在下载 {what}\n{} / {}（{}%）",
                        fmt_mb(done),
                        fmt_mb(total),
                        done * 100 / total
                    )
                } else {
                    format!("正在下载 {what}\n{}", fmt_mb(done))
                }
            }
            "done" => {
                if msg.is_empty() {
                    "下载完成。".to_string()
                } else {
                    format!("下载完成（{msg}）")
                }
            }
            "fail" => format!("下载失败：{}", if msg.is_empty() { file } else { msg }),
            _ => l.clone(),
        };
        unsafe { set_text(ui.voice_progress, &text) };
    }
    if !voice_busy() {
        unsafe {
            KillTimer(hwnd, TIMER_MODEL);
            enable_window(ui.voice_dl_dic, 1);
            enable_window(ui.voice_dl_meet, 1);
        }
        *VOICE_CHILD.lock().unwrap_or_else(|p| p.into_inner()) = None;
        voice_refresh();
    }
}

/// 取消已排的听记任务（会议页）。排期靠 Windows 计划任务，所以取消也是它。
fn on_meeting_cancel() {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let script = exe_dir().join("meeting-schedule.ps1");
    if !script.is_file() {
        set_status("找不到 meeting-schedule.ps1 —— 重新部署一次再试。");
        return;
    }
    set_status_now("正在取消排期…");
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script)
        .arg("-Cancel")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let line = stdout
                .lines()
                .find(|l| l.starts_with("OK:") || l.starts_with("FAIL:"))
                .unwrap_or("取消排期没有输出结果");
            set_status(line.trim_start_matches("OK: ").trim_start_matches("FAIL: "));
        }
        Err(e) => set_status(&format!("取消排期脚本没跑起来：{e}")),
    }
}

fn set_status(msg: &str) {
    UI.with(|u| unsafe { set_text(u.borrow().status, msg) });
}

fn on_save(hwnd: HWND) {
    let ui = UI.with(|u| u.borrow().to_snapshot());
    match read_form(&ui) {
        Ok(c) => {
            let notes = c.corpus_path.clone();
            if save_config(c) {
                if notes.trim().is_empty() {
                    UI.with(|u| unsafe {
                        set_text(u.borrow().status, "已保存 —— 下一次按键生效。")
                    });
                } else {
                    // 顺手把笔记目录转成语料表 + 实体表：用户只要填目录，不用再跑脚本
                    let exe_dir = std::env::current_exe()
                        .ok()
                        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
                        .unwrap_or_default();
                    set_status_now("正在导入笔记…");
                    let msg = import_and_reload(&notes, &exe_dir);
                    UI.with(|u| unsafe { set_text(u.borrow().status, &msg) });
                }
            } else {
                unsafe {
                    let msg = wide("写注册表失败。\n\n可能是权限问题，试试以管理员身份运行。");
                    MessageBoxW(
                        hwnd,
                        msg.as_ptr(),
                        wide("inklink").as_ptr(),
                        MB_OK | MB_ICONERROR,
                    );
                }
            }
        }
        Err(e) => unsafe {
            let msg = wide(&e);
            MessageBoxW(
                hwnd,
                msg.as_ptr(),
                wide("inklink").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        },
    }
}

impl Ui {
    fn to_snapshot(&self) -> Ui {
        self.clone()
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            build_ui(hwnd);
            unsafe { paint_caption_bar(hwnd) };
            0
        }
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            let note = ((wp >> 16) & 0xFFFF) as u32;
            // BN_CLICKED(0)：自绘复选框 / 单选先在这里翻状态，后面的 id 分发才拿得到新值
            if note == 0 {
                unsafe { toggle_owner_check(id, hwnd) };
            }
            match id {
                ID_SAVE => on_save(hwnd),
                // IsDialogMessageW 会把 Enter 翻成 IDOK(1)、Esc 翻成 IDCANCEL(2)。
                // 不接这两个 id 的话，键盘用户按 Esc 关不掉窗口、按 Enter 也不保存。
                1 => on_save(hwnd),
                2 => {
                    DestroyWindow(hwnd);
                }
                ID_RESET => {
                    // 这是**全局**重置：八页一起回出厂值。原来按钮叫「恢复默认」，
                    // 停在哪页就像在重置哪页，而且点一下就把 AI Key 清空、没有确认。
                    let ok = unsafe {
                        let msg = wide(
                            "把八页全部恢复成出厂值？\n\n注意：AI 接口地址、模型名、API Key，以及词库/录音/会议记录目录都会被清空。\n\n这一步只是填回表单，还要点一次「保存」才会写进注册表。",
                        );
                        MessageBoxW(
                            hwnd,
                            msg.as_ptr(),
                            wide("inklink 设置").as_ptr(),
                            MB_YESNO | MB_ICONWARNING,
                        )
                    };
                    if ok == IDYES {
                        // 出厂值用 default_config()，和首次安装同一个来源
                        let ui = UI.with(|u| u.borrow().to_snapshot());
                        fill_form(&ui, &default_config());
                        set_text(ui.status, "已填回出厂值 —— 还要点一次「保存」才写进去。");
                    }
                }
                ID_CLOSE => {
                    DestroyWindow(hwnd);
                }
                ID_AI_ENABLE => {
                    // 勾上/取消都立刻反映到输入框的可用状态
                    let ui = UI.with(|u| u.borrow().to_snapshot());
                    apply_ai_enabled(
                        ui.ai_enable,
                        [ui.ai_provider_ollama, ui.ai_provider_openai],
                        ui.ai_endpoint,
                        ui.ai_model,
                        ui.ai_key,
                    );
                }
                ID_IMPORT => on_import(),
                ID_MEETING_JOIN => on_meeting_join(),
                ID_REC_TOGGLE => on_rec_toggle(),
                ID_REC_TRANSCRIBE => on_rec_transcribe(hwnd),
                ID_MEETING_JOIN_REC => on_meeting_join_rec(hwnd),
                ID_MEETING_SCHEDULE => on_meeting_schedule(),
                ID_MEETING_CANCEL => on_meeting_cancel(),
                ID_VOICE_DICTATION => on_voice_download(hwnd, "dictation"),
                ID_VOICE_MEETING => on_voice_download(hwnd, "meeting"),
                id => {
                    if let Some(page) = page_of_tab(id) {
                        let ui = UI.with(|u| u.borrow().to_snapshot());
                        show_page(&ui, page);
                        // 切到语音页就重新问一次「缺什么」——用户可能刚在别处补过模型
                        if page == PAGE_VOICE {
                            voice_refresh();
                        }
                    }
                }
            }
            // 输入框 / 复选框的焦点变化：描边和焦点态要跟着变。
            // 通知码在高 16 位，被上面的 `wp & 0xFFFF` 丢掉了，所以这里单独取。
            if matches!(note, 0x0100 | 0x0200 | 0x0006 | 0x0007) {
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            unsafe { paint(hwnd) };
            0
        }
        WM_DRAWITEM => {
            if lp != 0 {
                unsafe { draw_owner_button(&*(lp as *const DRAWITEMSTRUCT)) };
            }
            0
        }
        // 子控件的底 = 它所在那一层的底色（卡片里取霜白、卡片外取浅冰、输入框取纸白），
        // 字色按 `labels` 走。系统默认给的是按钮灰（COLOR_BTNFACE）；原来一律给白刷子，
        // 内容区换成浅冰蓝以后，每个标签、复选框背后都会露出一块白矩形。
        //
        // 一律 OPAQUE + 字底 = 层色：EDIT 删字、滚动时靠字底擦掉旧字形，TRANSPARENT 会留残影；
        // STATIC 与复选框的字底和刷子同色，看不出区别。只读 / 禁用的 EDIT 发的是
        // WM_CTLCOLORSTATIC，按句柄查层，所以描边以内始终只有一种颜色。
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT => {
            let hdc = wp as HDC;
            let ctl = lp as HWND;
            let tint = UI.with(|u| {
                u.borrow()
                    .labels
                    .iter()
                    .find(|(h, _)| *h == ctl)
                    .map(|(_, c)| *c)
                    .unwrap_or(theme::TEXT)
            });
            let layer = layer_of(ctl);
            unsafe {
                SetTextColor(hdc, tint);
                SetBkColor(hdc, theme::layer_bg(layer));
                SetBkMode(hdc, 2 /* OPAQUE */);
            }
            theme::layer_brush(layer) as LRESULT
        }
        WM_TIMER => {
            if wp == TIMER_ASR {
                poll_asr_status(hwnd);
            } else if wp == TIMER_MEET {
                poll_meeting_stage(hwnd);
            } else if wp == TIMER_MODEL {
                poll_model_status(hwnd);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// windows-sys 0.61 的 WindowsAndMessaging 里没有 EnableWindow（被裁掉了），
// 自己声明一次：只是 user32 的一个普通导出，签名和 Win32 文档一致。
#[link(name = "user32")]
extern "system" {
    fn EnableWindow(hwnd: HWND, enable: i32) -> i32;
}

// dwmapi 的 DwmSetWindowAttribute 同理自己声明。返回值是 HRESULT，>= 0 才算成功。
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: HWND,
        attribute: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_TEXT_COLOR: u32 = 36;

/// 把系统标题栏涂成深海蓝（`CAPTION_BG`），标题栏文字换成 `CAPTION_TEXT`。
///
/// 2026-12-16 的"决定 3"是"标题栏退回系统默认、不改色"。2026-12-20 用户圈出标题栏说丑：
/// 白色系统标题栏（`#EEF4F9`）直接接深蓝侧栏，中间还夹一条 3px 的深色过渡带，
/// 是"白 → 黑 → 深蓝"三段式 —— 决定推翻。
///
/// 标题栏用深海蓝、侧栏用品牌蓝：上面最深、左边浅一档、右边（内容区）最浅。
///
/// `DWMWA_CAPTION_COLOR` 是 Win11 22H2 才有的；认不了就退回 `DWMWA_USE_IMMERSIVE_DARK_MODE`
/// （Win10 20H1+），标题栏变深灰而不是深蓝 —— 比白的好，且不会把窗口弄坏。
unsafe fn paint_caption_bar(hwnd: HWND) {
    let set_color = |attr: u32, color: u32| -> i32 {
        let v = color;
        DwmSetWindowAttribute(hwnd, attr, &v as *const u32 as *const core::ffi::c_void, 4)
    };
    if set_color(DWMWA_CAPTION_COLOR, theme::CAPTION_BG) >= 0 {
        set_color(DWMWA_TEXT_COLOR, theme::CAPTION_TEXT);
        set_color(DWMWA_BORDER_COLOR, theme::CAPTION_BG);
    } else {
        let on: i32 = 1;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &on as *const i32 as *const core::ffi::c_void,
            4,
        );
    }
}

fn enable_window(h: HWND, on: i32) {
    unsafe {
        EnableWindow(h, on);
    }
}

/// 按「启用 AI」的勾选状态决定接口/模型/Key 能不能编辑。
///
/// 默认未勾选就全部灰掉：只想当输入法用的人看到的只是一行复选框，
/// 不会以为「必须先填接口才能打字」。
fn apply_ai_enabled(
    enable: HWND,
    providers: [HWND; 2],
    endpoint: HWND,
    model: HWND,
    key: HWND,
) {
    let on = checked(enable);
    for h in [providers[0], providers[1], endpoint, model, key] {
        enable_window(h, if on { 1 } else { 0 });
    }
}

fn main() {
    // 命令行模式：`inklink-settings.exe --import <笔记目录>`
    // 给自动化/排错用 —— 不开窗，直接跑一遍抽取并把结果打到 stdout。
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--import") {
        let Some(dir) = args.get(i + 1) else {
            eprintln!("用法：inklink-settings.exe --import <笔记目录>");
            std::process::exit(2);
        };
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .unwrap_or_default();
        let msg = import_all(dir, &exe_dir);
        println!("{msg}");
        std::process::exit(if msg.starts_with("导入失败") {
            1
        } else {
            0
        });
    }
    unsafe {
        let cls = wide("inklink-settings");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: std::ptr::null_mut(),
            hIcon: std::ptr::null_mut(),
            hCursor: windows_sys::Win32::UI::WindowsAndMessaging::LoadCursorW(
                std::ptr::null_mut(),
                windows_sys::Win32::UI::WindowsAndMessaging::IDC_ARROW,
            ),
            // 底色 = 内容区色；侧栏、卡片、输入框由 WM_PAINT 画（见 paint()）
            hbrBackground: theme::layer_brush(theme::Layer::Content),
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        // 客户区固定 CLIENT_W × CLIENT_H，外框按标题栏/边框的实际尺寸反推
        // WS_CLIPCHILDREN 必须加：父窗口在 WM_PAINT 里铺满整块白底，没有这个标志
        // 会把子控件的绘制盖掉（开了视觉样式之后子控件是延迟绘制的，表现就是
        // "所有文字和按钮都消失"）。踩过一次，记在这里。
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: CLIENT_W,
            bottom: CLIENT_H,
        };
        AdjustWindowRect(&mut rc, style, 0);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            wide_static("inklink 设置").as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rc.right - rc.left,
            rc.bottom - rc.top,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        // 标题栏 / 任务栏 / Alt+Tab 的图标：用设置窗变体（品牌蓝底板 + 白字形），
        // 读不到就退回原版 inklink.ico，再不行不发 WM_SETICON（系统显示默认窗口图标）。
        // 按系统要的两档尺寸各取一帧（DPI 非感知下是 16 / 32），不让系统拿一帧去缩放。
        // 底板是品牌蓝，比标题栏的深海蓝浅一档 —— 在标题栏上是一块清楚的应用图标。
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetSystemMetrics, ICON_BIG, ICON_SMALL, SM_CXICON, SM_CXSMICON, WM_SETICON,
            };
            for (which, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                if let Some((h, _)) = theme::brand_icon(GetSystemMetrics(metric)) {
                    SendMessageW(hwnd, WM_SETICON, which as usize, h as LPARAM);
                }
            }
        }
        ShowWindow(hwnd, SW_SHOW);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 数字要在区间内才算数() {
        assert_eq!(parse_clamped("5", COLS_RANGE), Some(5));
        assert_eq!(parse_clamped("  5 ", COLS_RANGE), Some(5));
        assert_eq!(parse_clamped("3", COLS_RANGE), Some(3));
        assert_eq!(parse_clamped("9", COLS_RANGE), Some(9));
        assert_eq!(parse_clamped("2", COLS_RANGE), None);
        assert_eq!(parse_clamped("10", COLS_RANGE), None);
        assert_eq!(parse_clamped("", COLS_RANGE), None);
        assert_eq!(parse_clamped("abc", COLS_RANGE), None);
        assert_eq!(parse_clamped("5.5", COLS_RANGE), None);
        assert_eq!(parse_clamped("-1", COLS_RANGE), None);
    }

    #[test]
    fn 撤回窗口允许_0_表示关掉() {
        assert_eq!(parse_clamped("0", UNDO_RANGE), Some(0));
        assert_eq!(parse_clamped("2000", UNDO_RANGE), Some(2000));
        assert_eq!(parse_clamped("10000", UNDO_RANGE), Some(10000));
        assert_eq!(parse_clamped("10001", UNDO_RANGE), None);
    }

    #[test]
    fn 地址留空就用默认值且去掉尾部斜杠() {
        assert_eq!(endpoint_or_default(""), DEF_ENDPOINT);
        assert_eq!(endpoint_or_default("   "), DEF_ENDPOINT);
        assert_eq!(endpoint_or_default("http://127.0.0.1:11434/"), DEF_ENDPOINT);
        assert_eq!(
            endpoint_or_default(" http://192.168.1.9:8080 "),
            "http://192.168.1.9:8080"
        );
    }

    #[test]
    fn 模型名留空就用默认值() {
        assert_eq!(model_or_default(""), DEF_MODEL);
        assert_eq!(model_or_default("  "), DEF_MODEL);
        assert_eq!(model_or_default(" qwen3:8b "), "qwen3:8b");
    }

    #[test]
    fn 页签_id_对应全部页_别的_id_不算() {
        // M5.2 加了「语音」页后共 8 页（输入/外观/学习/词库/AI/会议/语音/关于）。
        assert_eq!(page_of_tab(2001), Some(0));
        assert_eq!(page_of_tab(2006), Some(5));
        assert_eq!(page_of_tab(2007), Some(6));
        assert_eq!(page_of_tab(2008), Some(7));
        assert_eq!(page_of_tab(2009), None);
        assert_eq!(PAGE_TITLES[PAGE_VOICE], "语音");
        assert_eq!(page_of_tab(2000), None);
        assert_eq!(page_of_tab(ID_SAVE), None);
        assert_eq!(PAGE_TITLES[PAGE_ABOUT], "关于");
    }
}
