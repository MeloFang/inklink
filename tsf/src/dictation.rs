//! 按住说话。仅前台输入线程的浮条注册热键，不安装键盘钩子。
//! 采集、模型与断句都在独立的 voice 进程。每轮独占管道和子进程句柄。
use crate::{TextServiceInner, bar, config};
use std::cell::{Cell, RefCell};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, TF_ES_ASYNC, TF_ES_READWRITE, TF_SD_LOADING,
    TF_SD_READONLY,
};
use windows::core::implement;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Pipes::PeekNamedPipe;
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetFocus, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, KillTimer, SetTimer,
};

pub const HOTKEY: i32 = 0x494e;
pub const TIMER: usize = 4;
thread_local! {
    static SERVICE: RefCell<Weak<TextServiceInner>> = const { RefCell::new(Weak::new()) };
    static REGISTERED: Cell<Option<u32>> = const { Cell::new(None) };
    static CONFLICT: Cell<Option<u32>> = const { Cell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

pub fn attach(service: &Rc<TextServiceInner>) {
    SERVICE.with(|s| s.replace(Rc::downgrade(service)));
}

pub fn detach() {
    release();
    SERVICE.with(|s| s.replace(Weak::new()));
}

fn foreground() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        !fg.is_null() && GetWindowThreadProcessId(fg, std::ptr::null_mut()) == GetCurrentThreadId()
    }
}

/// 无焦点时绝不回退到上一次按键的文档。COM 调用期间不要持锁。
fn focused() -> Option<(u32, ITfContext)> {
    let service = SERVICE.with(|s| s.borrow().upgrade())?;
    if !service.buffer.try_lock().ok()?.is_empty() {
        return None;
    }
    let mgr = service.thread_mgr.try_lock().ok()?.clone()?;
    let tid = *service.tid.try_lock().ok()?;
    Some((tid, unsafe { mgr.GetFocus().ok()?.GetTop().ok()? }))
}

#[derive(Clone, PartialEq)]
struct Target {
    generation: u64,
    tid: u32,
    window: HWND,
    focus: HWND,
    context: ITfContext,
}

impl Target {
    fn current() -> Option<Self> {
        if !foreground() || !crate::inklink_is_active_tip() {
            return None;
        }
        let (tid, context) = focused()?;
        unsafe {
            let focus = GetFocus();
            if focus.is_null()
                || context.GetStatus().ok()?.dwDynamicFlags & (TF_SD_LOADING | TF_SD_READONLY) != 0
            {
                return None;
            }
            Some(Self {
                generation: GENERATION.get(),
                tid,
                window: GetForegroundWindow(),
                focus,
                context,
            })
        }
    }

    fn commit(&self, text: String) {
        // 绑定按下时的文档。独立会话不会覆盖拼音输入或 AI 的 pending 槽位。
        let edit: ITfEditSession = Commit {
            target: self.clone(),
            text,
        }
        .into();
        let result = unsafe {
            self.context
                .RequestEditSession(self.tid, &edit, TF_ES_ASYNC | TF_ES_READWRITE)
        };
        if !result.is_ok_and(|hr| hr.is_ok()) {
            bar::set_status("此处无法输入", 1400);
        }
    }
}

#[implement(ITfEditSession)]
struct Commit {
    target: Target,
    text: String,
}

impl ITfEditSession_Impl for Commit_Impl {
    fn DoEditSession(&self, ec: u32) -> windows::core::Result<()> {
        // 即使切走后又切回同一输入框，也不允许旧的异步结果写入。
        if Target::current().as_ref() == Some(&self.target)
            && crate::insert_at_selection(&self.target.context, ec, &self.text) != "ok"
        {
            bar::set_status("此处无法输入", 1400);
        }
        Ok(())
    }
}

/// 激活时和浮条看门狗共用。热键被占用时不抢，稍后重试，提示只显示一次。
pub fn sync(hwnd: HWND) {
    let key = if !hwnd.is_null()
        && foreground()
        && unsafe { IsWindowVisible(hwnd) } != 0
        && SERVICE.with(|s| s.borrow().strong_count() != 0)
    {
        config::dictation_key()
    } else {
        None
    };
    if REGISTERED.get() == key {
        if key.is_none() {
            CONFLICT.set(None);
        }
        return;
    }
    release();
    if let Some(vk) = key {
        if unsafe { RegisterHotKey(hwnd, HOTKEY, MOD_NOREPEAT, vk) } != 0 {
            REGISTERED.set(key);
            CONFLICT.set(None);
        } else if CONFLICT.replace(key) != key {
            bar::set_status("听写键已被占用", 1800);
        }
    }
}

pub fn release() {
    GENERATION.set(GENERATION.get().wrapping_add(1));
    if REGISTERED.take().is_some() {
        unsafe { UnregisterHotKey(bar::hwnd() as HWND, HOTKEY) };
    }
    cancel();
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeyAction {
    Listen,
    Finish,
    Cancel,
}

pub fn key_action(held: bool, escape: bool, same_target: bool) -> KeyAction {
    if escape || !same_target {
        KeyAction::Cancel
    } else if held {
        KeyAction::Listen
    } else {
        KeyAction::Finish
    }
}

fn down(vk: u32) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

struct Session {
    target: Target,
    vk: u32,
    child: Child,
    pending: Vec<u8>,
    deadline: Instant,
    stopping: bool,
    done: bool,
    label: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        // 只操作自己拉起的进程，绝不凭一个旧 PID 结束别的进程，也不在 UI 线程 wait。
        if !self.done {
            let _ = self.child.kill();
        }
    }
}

pub fn preview() -> Option<String> {
    SESSION.with_borrow(|s| s.as_ref().map(|s| s.label.clone()))
}

pub fn active() -> bool {
    SESSION.with_borrow(Option::is_some)
}

pub fn cancel() {
    if SESSION.take().is_some() {
        unsafe { KillTimer(bar::hwnd() as HWND, TIMER) };
        bar::set_status("已取消听写", 900);
    }
}

pub fn start(hwnd: HWND, vk: u32) {
    if active()
        || REGISTERED.get() != Some(vk)
        || config::dictation_key() != Some(vk)
        || !down(vk)
        || down(VK_ESCAPE.into())
    {
        return;
    }
    GENERATION.set(GENERATION.get().wrapping_add(1));
    let Some(target) = Target::current() else {
        bar::set_status("请先定位输入光标", 1400);
        return;
    };
    let dll = crate::registry::dll_path();
    let Some(dir) = std::path::Path::new(&dll)
        .parent()
        .filter(|p| p.is_absolute())
    else {
        return;
    };
    let Ok(child) = Command::new(dir.join("inklink-voice.exe"))
        .arg("hold")
        .arg(vk.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    else {
        bar::set_status("听写启动失败", 1600);
        return;
    };
    let session = Session {
        target,
        vk,
        child,
        pending: Vec::new(),
        deadline: Instant::now() + Duration::from_secs(10),
        stopping: false,
        done: false,
        label: "正在准备听写…".into(),
    };
    if unsafe { SetTimer(hwnd, TIMER, 35, None) } == 0 {
        bar::set_status("听写启动失败", 1600);
        return;
    }
    SESSION.set(Some(session));
    bar::request_redraw();
}

impl Session {
    /// 关闭写端给对方收尾信号，不等待模型退出。
    fn finish(&mut self) {
        if !self.stopping {
            self.stopping = true;
            self.child.stdin.take();
            self.deadline = Instant::now() + Duration::from_millis(1500);
            self.label = "正在识别…".into();
            bar::request_redraw();
        }
    }

    /// 先探可读字节数，再按零超时读取。跨块的 UTF-8 字符和半行留给下一轮。
    fn read(&mut self) -> Result<Option<String>, &'static str> {
        let pipe = self
            .child
            .stdout
            .as_ref()
            .ok_or("听写进程异常")?
            .as_raw_handle();
        let mut avail = 0;
        let null = std::ptr::null_mut();
        if unsafe {
            PeekNamedPipe(
                pipe,
                null,
                0,
                std::ptr::null_mut(),
                &mut avail,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err("听写进程已退出");
        }
        if avail == 0 {
            return Ok(None);
        }
        let n = avail.min(8192) as usize;
        let offset = self.pending.len();
        if offset + n > 65536 {
            return Err("听写内容过长");
        }
        self.pending.resize(offset + n, 0);
        if !unsafe { crate::ipc::read_exact_timeout(pipe, &mut self.pending[offset..], 0) } {
            return Err("听写读取失败");
        }
        while let Some(end) = self.pending.iter().position(|&b| b == b'\n') {
            let line = std::str::from_utf8(&self.pending[..end]).map_err(|_| "听写数据异常")?;
            let (kind, text) = line
                .trim_end_matches('\r')
                .split_once('|')
                .ok_or("听写数据异常")?;
            match kind {
                "done" => {
                    self.done = true;
                    return Ok(Some(text.to_string()));
                }
                "error" => {
                    return Err(match text {
                        "model" => "请检查省电档模型",
                        "mic" => "请检查麦克风",
                        "timeout" => "听写超时",
                        _ => "听写失败",
                    });
                }
                "ready" | "preview" if !self.stopping => {
                    self.deadline = Instant::now() + Duration::from_secs(121);
                    self.label = if text.is_empty() {
                        "听…  Esc 取消".to_string()
                    } else {
                        format!("听…{text}")
                    };
                    bar::request_redraw();
                }
                "ready" | "preview" => {}
                _ => return Err("听写数据异常"),
            }
            self.pending.drain(..=end);
        }
        Ok(None)
    }
}

pub fn key_up(vk: u32) -> bool {
    SESSION.with_borrow_mut(|slot| {
        if let Some(s) = slot
            && s.vk == vk
        {
            s.finish();
            return true;
        }
        false
    })
}

pub fn tick(hwnd: HWND) {
    // TSF 的焦点查询可能重入，先取快照再借用 SESSION。
    let target = Target::current();
    let Some(mut s) = SESSION.take() else { return };
    let same = target.as_ref() == Some(&s.target) && config::dictation_key() == Some(s.vk);
    match key_action(down(s.vk), down(VK_ESCAPE.into()), same) {
        KeyAction::Cancel => {
            unsafe { KillTimer(hwnd, TIMER) };
            bar::set_status("已取消听写", 900);
            return;
        }
        KeyAction::Finish => s.finish(),
        KeyAction::Listen => {}
    }
    let result = if Instant::now() >= s.deadline {
        Err("听写超时")
    } else {
        s.read()
    };
    if matches!(result, Ok(None)) {
        SESSION.set(Some(s));
        return;
    }
    unsafe { KillTimer(hwnd, TIMER) };
    match result {
        Ok(Some(text)) if !text.trim().is_empty() && s.stopping => {
            bar::request_redraw();
            s.target.commit(text);
        }
        Ok(_) => bar::set_status("未识别到语音", 1100),
        Err(msg) => bar::set_status(msg, 1600),
    }
}
