# 续接文档：inklink

## 指定调试虚拟机（2026-12-31 用户确认）

- 用户指定 **VMware Workstation → Windows 11 开发** 供 Codex 部署和调试 inklink。宿主机上的配置文件为 `E:\VMware\项目开发\Windows 11 开发.vmx`。
- 部署前核对虚拟机名称与路径。实验版只装在这台开发机，保留宿主机和 `Win11-Office` 的输入法环境。
- 仓库 `vm/README.md` 中的「Windows 11 开发环境」及 PowerShell Direct 命令属于旧 Hyper-V 环境。不要将旧测试账号、快照或引擎路径套用到 VMware 开发机。
- 用户要求后台调试，优先用 SSH 执行命令、SCP 传包，避免占用宿主机的鼠标、键盘和前台窗口。VMware 命令行另需虚拟机加密密码。
- 开发机的 OpenSSH 服务已运行。已把虚拟机内 `ssh-keygen -lf C:\ProgramData\ssh\ssh_host_ed25519_key.pub` 的 ED25519 指纹与宿主机收到的公钥指纹逐字核对，结果一致。专用公钥登录和 SCP 实测成功。已核对 SSH 防火墙仅允许 VMnet8 宿主机，公钥授权限定当前开发机账号及该来源，未修改管理员共用公钥文件。需要撤销时，在开发机用同一账号的管理员 PowerShell 运行桌面 `inklink-ssh.ps1 -Undo`。
- 宿主机当前用户的 `%LOCALAPPDATA%\inklink\dev-vm\` 保存加密的连接资料 `connection.dpapi` 和专用私钥 `inklink-vm-ed25519.dpapi`。`connection.dpapi` 解密后的 `UserName`、`HostName` 和 `Port` 为实测连接参数。连接时使用同目录的 `known_hosts`、`HostKeyAlias=inklink-dev-vm` 和 `StrictHostKeyChecking=yes`。指纹变化时停止连接，回虚拟机重新核对。
- **推送前必须加密**。完整指纹记录和连接资料不得以明文进入 Git 历史，密码、私钥及本机连接文件均不得提交。仅通过 HTTPS 或 SSH 推送。下方密文由宿主机当前 Windows 用户用 DPAPI 加密，换机或换账号后请重新核验。

<details>
<summary>2026-12-31 核验的 SSH 主机指纹（DPAPI CurrentUser，Base64）</summary>

```text
AQAAANCMnd8BFdERjHoAwE/Cl+sBAAAAoi1TZRzHS0KIIdUa0a+O2AAAAAACAAAAAAAQZgAAAAEAACAAAACxSxl4Aaz6xMbqvxbYFuBEY7gunfgdS6d93TSNbqrVKQAAAAAOgAAAAAIAACAAAADy4gNEaQYgyK46ZInULtOc/Sz44CqgdZKSiCIYFbSdR2AAAABTC+CE4tKe7UIP6RvL/2iE/csK0TNAVnVFRYUSi2pHLfqprAOy+mQYtaZhhD0VQKILlZoT6sG1OMDpm+Hs3cpuwQVWkuSMMUgm0tm4boBmHgx5Y5xO7LJkh5Xzsk+hGFJAAAAA3qbNehKYAsqQc3GuUGNc+anGGYYB5C5PP+5XukEaIpjs3bpS0A5w34j3owH3fy00xPxL4i5BwmzXOeSqGu5VoA==
```

</details>

## 最新：M5.1 全局按住听写（2026-12-31，已部署开发机，待桌面验收）

- 「设置 → 语音 → 按住听写」保存 `HKCU\Software\inklink\Config\DictationKey`（DWORD，虚拟键码）。缺失、0、非法值都关闭。支持 F1–F11、F13–F24，占用时浮条提示。
- `tsf/src/dictation.rs` 让前台浮条注册 `RegisterHotKey`，用按键松开事件和 35ms 定时器收尾。无键盘钩子，无新增 DLL 工作线程。按住时只预览尾部，Esc、点浮条、切走窗口或失活时取消。松开后使用绑定原上下文的独立 TSF 编辑会话，复核焦点与拼音状态后再调用 `insert_at_selection`。
- `inklink-voice.exe hold <vk>` 独立开麦，在匿名管道输出 ready、preview、done、error。松键或 stdin 断开时收回音频尾块，完成解码。超时保护为启动 10 秒、单次采集 120 秒、松键后等待定稿 1.5 秒。旧浮条点击入口继续用 mic 和状态文件。
- 验证环境缺少完整 MSVC / Windows SDK。用临时 Rust 1.101 Windows GNU + LLVM LLD 构建三模块，release 测试 TSF 172、设置 27、语音 18 项通过。验证未按键时匿名管道返回空定稿、普通键与 F12 被拒绝。MSVC 目标 cargo check 通过（TSF x86 / x64，设置及语音 x64）。TSF 格式检查通过。严格 Clippy 在设置模块通过，TSF 和语音仍有旧代码告警。
- 本次测试环境的 GNU 默认链接器配 LLVM 导入库时，旧提交 576aeac 也会在 `display::tests::只认自己的_guid` 的错误返回路径报 0xc0000005。换用 LLD 后原测试及完整回归通过，没有改显示属性代码。
- 开发机已安装 `dist\inklink-2.2.38-m51-9c2f5bb-vm-x64-fix1.zip`（SHA-256 `639547A1F1DA1FC4C8C85017F05C2484FD972723FF290770A4C60D881815F3CB`）。这是 2.2.38 的 x64 调试包，更新了 64 位 TSF、设置和语音，32 位 TSF 沿用原包。未更改 VERSION，未发布。旧的同名无 `-fix1` 包会在全新系统第 5 步失败。
- 首次安装复现 Windows PowerShell 5.1 删除不存在的旧预热任务时报错。安装器改为先按根路径和完整任务名查询，存在时才移除。在同一台开发机重跑返回 0，13 项自检通过。语言列表保留原微软拼音并新增 inklink，x64 和 x86 独立进程均可实例化 COM 组件。引擎自检 77 项通过，`nihao`、`xiangmu`、`zhongguo` 首选分别是“你好”“项目”“中国”。SSH 会话 0 的自检引擎已退出，由桌面按需启动。
- 经用户同意，仅在开发机从 Hugging Face 官方仓库安装 14M 中文听写模型，`check-model` 返回 `ready|dictation|30975688`。未按下 F9 时 `hold 120` 返回空定稿，F12、A 被拒绝。未实际开麦，快捷键保留默认关闭。
- 用开发机系统中文语音合成的三句话验证 `listen`。直接输入音频时出现漏字和重复字词。按 16 kHz 单声道 16 位 PCM 补齐块并加约 0.3 秒前置、0.9 秒尾部静音复测，“今天天气很好”“我们一起去北京”正确，“你好世界”识别为“好世界”。每句只有一个 final。样本量小，不能据此推断真人准确率或故障原因。
- 在开发机继续模拟 9 组实时输入。Windows 中文合成语音按 100 ms 一块（3200 字节）送入已安装的 `inklink-voice.exe listen`，各句补齐整块，末尾追加 900 ms 静音。单句分别追加 0、300 ms 前置静音。双句前置 300 ms，句间额外加 1800 ms 静音。两句不同内容均正确，重复“今天天气很好”时第二句输出“今天天天气很好”。两种双句都恰好返回两条 final。单独输入 1 秒静音没有预览或定稿。
- 另做 23 组对照，保持音频分块，取消实时等待。前置静音取 0、100、200、300、400、500 ms。“你好世界”无一完全匹配（“好世界”或“拟好世界”），“今天天气很好”仅在 200、300 ms 完全匹配，“我们一起去北京”仅在 0 ms 重复“北京”。固定前置 300 ms，重复同一段“今天天气很好”，句间追加 1400、1600、1800、2000、2200 ms 静音，只有 2000 ms 两句都正确，其余第二句多一个“天”。每种条件只测一次。已在识别输出复现重字，不能据此判定 TSF 是否重复提交，也不能把固定补静音当作通用修复。
- 下一步在开发机桌面切到 inklink，设置 → 语音 → 按住听写，选择空闲功能键。按 PLAN 的 M5.1 手测清单核对真实麦克风、句首与尾音、Esc 取消、焦点切换和松键延迟。

## 修浮条误显示——搜狗在用，inklink 浮条还飘在桌面上（2026-12-21 深夜，v2.2.38）

用户两次附截图反馈：当前输入法是搜狗（任务栏橙色 S），屏幕上方却还飘着 inklink 的五格浮条。

**根因**：浮条在每个加载过 `inklink_tsf.dll` 的宿主进程里各有一份（桌面 explorer、托盘/后台程序、
聊天软件……）。`Activate` 时 `bar::show()`，之后每 600ms 的 `TIMER_WATCH` 看门狗用
`show_with_foreground(foreground_is_self)` 判断要不要继续显示——但 `foreground_is_self` 只问
「本进程是不是前台」。用户切到搜狗/微软拼音时，TSF 不会给旧宿主逐个发 `Deactivate`；一旦
Alt+Tab 切回桌面这类旧宿主，看门狗就以为该把浮条露出来，于是两家的浮条同时飘着。
当时 EnumWindows 查实 `inklink-bar` 窗口存在于 explorer(15872) 与 AcPowerNotification(14876)。

**修复**：

- `tsf/src/lib.rs` 新增 `pub(crate) fn inklink_is_active_tip() -> bool`：
  `CoCreateInstance(CLSID_TF_InputProcessorProfiles)` 拿 `ITfInputProcessorProfileMgr`，
  调 `GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut p)`，仅当 `p.clsid == CLSID_INKLINK_TSF` 为 true；
  取不到/出错一律 false（宁可不显）。
- `tsf/src/bar.rs` 新增 `fn should_show() -> bool { foreground_is_self() && crate::inklink_is_active_tip() }`；
  `show()` 改走 `show_with_foreground(should_show)`，看门狗改 `drive_this_thread(hwnd, Trigger::Tick, should_show)`。
  `hide()` 仍只判 `foreground_is_self`。
- `tsf/Cargo.toml`：windows crate 补 `Win32_UI_Input_KeyboardAndMouse` 特性——
  `GetActiveProfile` 与 `TF_INPUTPROCESSORPROFILE` 在这个特性门控下，缺了报
  `no method named GetActiveProfile` / `unresolved import TF_INPUTPROCESSORPROFILE`。

**验证 / 部署**：

- tsf `cargo test --release` → 170 passed；版本升到 **2.2.38**（deploy-local 自动 bump）。
- 64 位 `inklink_tsf_2.2.38.dll`（622,080 B）与 32 位 `inklink_tsf32_2.2.38.dll`（460,288 B）已铺进
  `C:\Program Files\inklink\`，注册表 InprocServer32 已指向 2.2.38；引擎 `rime-server` 已确认存活。
- 重启 explorer 后新 explorer 在搜狗激活时根本不加载 inklink 的 TSF DLL，截屏确认桌面浮条消失。
- ⚠️ 已加载旧 DLL 的宿主（微信、DeepSeek Harness、WorkBuddy、Kimi Code 等）要重启才会换成 2.2.38；
  重启前它们仍可能按旧逻辑弹浮条。

**踩坑**：在后台 job 里跑 `deploy-local.ps1` 时，脚本尾部 `apply-fuzzy.ps1` 重启的 `rime-server`
继承了输出管道，外层 `Select-Object` 等不到 EOF，job 一直显示 running——部署其实早已全部落盘
（DLL、注册表、warm、模糊音、引擎），查完产物可直接结束 job。

## 最新：撤掉会议功能 + 控件全面转蓝（2026-12-21 下午）

用户看完第七轮截图后给了三条结论：「把会议功能删掉」、「这些按钮的底色还是橙色，没有改成蓝色」、
「（开关）颜色填充超过按钮的区域了」。随后三个选项各拍一次：**蓝 `#1F5FD0`**、**橙色全部转蓝**、
**连 meeting crate 一起删**。

**界面变化**

- 侧栏从八项变七项：输入 / 外观 / 学习 / 词库 / AI / 语音 / 关于。`PAGE_MEETING` 与整个会议页删除。
- 会议页里**和录音有关的三件套没有丢**，搬到「语音」页底部：录音目录、开始录音、转写录音
  （录音是语音栈的一部分，跟会议邀请无关）。`RecordDir` 配置保留；`MeetingDir` 删掉，
  `voice/src/archive.rs` 里对它做的那级回退保留（读不到就落 `NotesDir`，向后兼容）。
- 颜色：`theme::BLUE = #1F5FD0`、`theme::BLUE_DEEP = #174AA6`。`RULE`（标题短横）、`CHECK_ON`
  （开关/单选）、`ACCENT`（主按钮 + 输入框得焦边）全部指向蓝；`ORANGE`/`ORANGE_DEEP` 已删除。
- 主按钮白字对蓝只有 **5.82:1**，到不了原先主按钮要求的 AAA 7:1 → 该组阈值改成 4.5（AA）。
  这是**有意的让步**：用户点名要这枚明快蓝，配色以品牌为准，不许为凑 7:1 把蓝调暗。

**代码/脚本变化**

- `settings/src/main.rs`：删 `PAGE_MEETING`、六个 `ID_MEETING_*`、`Ui::{meeting_dir,meeting_invite,
  meeting_join_rec}`、`Config::meeting_dir`、四个 `on_meeting_*`、`poll_meeting_stage`、
  `text_of_long`、`Form::edit_multi`、`TIMER_MEET`；录音三件套挂到语音页。
- 删除 `meeting/` crate（`git rm -r`）与 `tools/meeting-{record,schedule,remind}.ps1`。
- `tools/deploy-local.ps1`、`tools/release.ps1`、`installer/install.ps1`：只再拷
  `record-voice.ps1` + `asr-sensevoice.py`；完整性清单同步。
- `tools/shot-settings.ps1`：页表改 2001–2007；`tools/check-settings-shots.py` 的 R5 从"橙"改成
  "蓝"（`#1F5FD0`/`#174AA6`）。
- 验证：`cargo clippy --release` 0 警告，`cargo test --release` **26 passed**，
  七页截图 `docs/design/proposed/` 全部重拍，像素检查 **7/7 通过**。

**踩到的坑（写下来省下一次）**

1. `apply_patch` 改写 `.ps1` 会**剥掉 UTF-8 BOM**。PowerShell 5.1 没有 BOM 就按 GBK 读，
   整个脚本变乱码、报 `Unexpected token`。改完 `.ps1` 必须补 BOM：
   `[IO.File]::WriteAllBytes($p, [byte[]](0xEF,0xBB,0xBF) + [IO.File]::ReadAllBytes($p))`。
2. 会议页撤掉后 `Form::edit_multi` 没人用，`dead_code` 会挡 clippy —— 该删就删，别 `#[allow]`。

## 本轮第七轮：照搜狗输入法设置窗重做（2026-12-21 凌晨，接上一节）

用户连着给了四张**搜狗输入法设置窗**的截图当参考：「参考一下这个帮我全部重新改下吧」。
上一版（全浅色暖调）用户只说了四个字「暖灰白也很丑」。

**从参考图里读出来的骨架**（前面六版的共同错误是**都在用色块** —— 深蓝、墨黑、暖灰；
用户嫌的不是哪种色块，是色块本身）：

1. **没有深色块**：侧栏和标题栏淡到几乎和白融为一体，内容区纯白。
2. **每个设置行是一条独立的淡色圆角条**，靠留白和圆角分层，不靠边框、不靠大卡片。
3. **单一高饱和橙**是唯一的颜色，用在开关、当前页文字、logo 上。

**改了什么**

| 项 | 改成 |
|---|---|
| 配色 | 侧栏/标题栏 `#F3F5F8`、内容区**纯白**、设置行块 `#F3F5F8`；文字 `#1F2329`/`#5B6169`/`#6A717B`；**唯一彩色 = 橙**（亮橙 `#F26B1D` 当图形、深橙 `#C2410C` 当文字）；控件边 `#6A6A6A` 中性灰（偏蓝的边在白底上显硬） |
| 复选框 → **开关 toggle** | 新原语 `theme::toggle`（36×20 胶囊，开启橙底白点靠右、关闭灰底白点靠左）；`Form::check` 改成"标签在左 STATIC、开关在右"的行式 |
| 单选选中态 | 灰环+橙点 → **橙实心圆 + 白勾**（参考图那样） |
| 侧栏宽度 | 212 → **180**（参考图侧栏只占窗口宽 12% 左右，212 是 25%） |
| 卡片圆角 | 8 → 10 |
| 当前页导航 | 白块 + **品牌蓝**粗体字，**不挂墨滴**（用户 2026-12-21 要求：选中字也用 logo 的蓝、前面的水滴造型去掉） |

**⚠️ logo 不能改色、选中字也用品牌蓝（用户 2026-12-21 明确要求）**

我中途把图标底板改成了深橙，用户立刻叫停。**已恢复成产品图标原版的品牌蓝 `#062657` 底板 +
白字**（`tools/draw-logo.py` 的 `SETTINGS_PLATE` / `SETTINGS_INK`，并重新生成 ico）。
`theme.rs` 里新增 `BRAND` 常量并注明"只给 logo 用，界面配色不出现蓝色"，
单测 `标题栏与侧栏同色_图标保持品牌色` 钉住这一条。

随后用户又圈了选中的导航项：「这个也用logo的蓝色，然后前面那个小水滴造型也不要了」。
→ `NAV_TEXT_SELECT` 从深橙改成**品牌蓝**（白块上 14.76:1），删掉选中项前面的墨滴
（`NAV_DROP` 常量、`NAV_DROP_DX`/`NAV_DROP_R`、绘制代码全删），文字左内边距 26→18。
现在的分工：**蓝 = 品牌与当前位置**（logo、选中导航），**橙 = 操作状态**（开关、单选选中、焦点环、标题短横）。

**和参考图还差的地方**（本轮没做）：行与行之间是 1px 白线而不是真缝隙（参考图每行独立成条、
中间 4px 白缝）；没有分组小标题（参考图有"输入切换"这类灰色小标题）；侧栏导航没有图标。
这三项都要动 8 页的排版结构，改动面大，先没做。

**验证**：`cargo test --release` 25 项全过；八页截图在 `docs/design/proposed/`。
**没验证**：125% DPI 真机观感、Win11 22H2 以下的标题栏退回路径、键盘 Tab 顺序。

## 本轮第六轮：配色再推翻 —— 全浅色暖调，整窗无蓝（2026-12-21 凌晨，接上一节）

用户对上一版（墨 `#0A1220` + 宣纸 + 朱砂橙）只说了一句：「不行更丑了，**这个蓝色是不是有点丑**」。

**这一句是根因**：从 2026-12-20 到 21 一共试了五版带深色侧栏的方案
（浅冰蓝 / 蓝底白卡 / 三段深蓝 / 墨黑 + 宣纸），用户每次都嫌丑。问题从来不是深浅、不是层次，
是**蓝色本身**。上一版的墨 `#0A1220` 已经是"偏蓝的墨黑"，用户照样一眼看出是蓝。

**新方案：纸与墨。整窗没有一寸蓝色，全暖调（R > G > B）。**

| 角色 | 颜色 | 用在哪 |
|---|---|---|
| **纸**（暖灰白） | 悬停 `#DFDCD3` / 选中 `#E2DFD7` / 侧栏+标题栏 `#E9E6DF` / 内容区 `#F8F7F4` / 凹槽 `#F3F1EC` / 白 `#FFFFFF` | 靠明度差和 1px 线分层，**不靠色块** |
| **墨**（暖黑） | `#1F1E1C` | 文字、主按钮、复选框选中面、图标字形、输入框得焦边；侧栏字 `#3A3733`、次要 `#57544F`、淡 `#69655D` |
| **朱砂** | `#C8431A` | 唯一的彩色，只两处：侧栏当前页的墨滴、页标题下那道 28×2 短横 |

- **深色侧栏这个框架一起去掉了**。侧栏和标题栏连成一片浅暖灰，选中项靠"比底暗一档 + 墨字加粗
  + 朱砂墨滴"认出来（浅色界面里选中项反过来靠深一档）。
- 图标重新生成：底板 `#E9E6DF`（= 侧栏底）+ 字形墨 `#1F1E1C`（`py tools/draw-logo.py --settings`）。
- 品牌蓝 `#062657` 不在设置窗出现，只留在浮条、候选窗和 logo 素材里。

**单测跟着改的**：`墨族冷纸族暖` → **`色板全是暖调`**（R > G > B，纯白例外；这条就是防止
哪天顺手又调回冷色）；`浅色层上没有朱砂橙` → `朱砂只当图形用`（在 `COMBOS` 里阈值必须是 3.0
不是 4.5）；`色阶由深到浅` 改成 悬停 < 选中 < 侧栏 < 内容区 < 白卡片。

**验证**：`cargo test --release` 25 项全过；八页截图在 `docs/design/proposed/`。
**没验证**：125% DPI 真机观感、Win11 22H2 以下的标题栏退回路径、键盘 Tab 顺序。

## 本轮第五轮：配色推翻重做 —— 墨与纸（2026-12-21 凌晨，接上一节）

用户原话：「感觉这个三个颜色搭配在一起很丑，你审美比我好，你帮我做个修改，**可以摒弃原有的框架**」。

**诊断**：前面试过三版（浅冰蓝糊成一片 / 蓝底白卡 / 标题栏深→侧栏浅→内容区最浅的三段深度），
用户都说丑。根因是同一个 —— **深蓝 + 冷灰**这套组合本身不成立：
两个深蓝只差 1.21:1，看着像色块没铺满；深蓝配冷灰是"水泥墙"，医院和政务后台的配色。

**新方案：全窗只有三个颜色。**

| 角色 | 颜色 | 用在哪 |
|---|---|---|
| **墨** `#0A1220` | 偏蓝的墨黑（色相与品牌蓝同源） | 侧栏 + 标题栏**连成一整块**（不再分两档）、主按钮、复选框选中面、图标底板 |
| **宣纸** `#F2EFE8` / 白卡片 / 凹槽 `#F5F3EE` | 暖白，不是冷灰 | 内容区、卡片、输入框 |
| **朱砂橙** `#FF9E3D` | 浮条 / 候选窗暗色主题的激活色，不是新造的 | **只**出现在侧栏当前页的墨滴上 |

- 品牌蓝 `#062657` 从设置窗**退场**，只留在浮条、候选窗和 logo 素材里。设置窗用它的"同一支笔的
  另一种浓度"（墨）。
- 墨底上的台阶：悬停 `#182236`、选中 `#24324C`、分隔线 `#232B3A`；侧栏字 `#B4B9C2` / `#7E848E`。
- 纸面文字：`#16181D` / `#4A4F57` / `#636870`；卡片边 `#E3DFD4`、控件边 `#666158`（暖灰）。
- 图标重新生成：底板墨 `#0A1220` + 字形纸白 `#F6F4EF`（`py tools/draw-logo.py --settings`）。
- 导航墨滴放大 r 3.2 → 4.0（橙色是全窗唯一点缀，太小站不住）。

**单测跟着改的**：`色板全是冷蓝` → `墨族冷纸族暖`（墨族 B>G>R，纸族 R>G>B，朱砂橙/纯白/危险色例外）；
`浅色层上没有冰蓝` → `浅色层上没有朱砂橙`；`标题栏比侧栏深` → `标题栏与侧栏同色`。
`BORDER_INPUT` 是暖灰，属于纸族不是墨族（第一遍放错，被单测抓到）。

**验证**：`cargo test --release` 25 项全过；八页截图在 `docs/design/proposed/`。
**没验证**：125% DPI 真机观感、Win11 22H2 以下的标题栏退回路径、键盘 Tab 顺序。

## 本轮第四轮：按 `docs/design/proposed/settings-aesthetic-review.md` 统一规格（2026-12-20 夜）

评审报告给了 8 页的逐条问题。**照做的部分**：

| 评审条目 | 改了什么 |
|---|---|
| 3.3 控件规格 | 输入框与按钮同高 `H_CTL` 30→**32**；卡片圆角 6→**8**（卡片改用 `aa_ring_fill` 自己算覆盖率，GDI 的 `RoundRect` 在 8px 上 1px 描边会断口）；复选框/单选 16px 已是 |
| 3.2 辅助文字 | `TEXT_MUTED` `#5C6A80`→`#5B6472`（更中性，对比度 5.09/5.93/5.42）；侧栏未选中字 `#B9CBE3`→`#C4D3E6` 提亮 |
| 3.4 按钮层级 | 「全部恢复默认」与「关闭」间距 8→**20**；会议页四个按钮本来就同规格同字重，保持不变 |
| 4.1 稀疏页面 | 「生效时机」从"固定在页脚分隔线上方"改成**贴在最后一张卡片下面 12px**（`Form::note` 改成读 `self.y`）；页脚只留全局提示与三个按钮 |
| 4.2 间距节奏 | 卡片内边距 18→**20**（上下同值，原来上 18 下 10）；卡片间距 14→**16**；标签→控件 6、控件→说明 8、字段组之间 20，全部抽成 `GAP_*` 常量 |
| 4.3 页脚与孤行 | 说明行高统一 20px；词库/语音两条长说明改用 `note2` **手动在分号处断行**（自动换行会把「会议转写档」拆成「会议转 / 写档。」） |
| 4.4 侧栏选中态 | 选中底 `#124A94`→**`#0F3F7E`**，向品牌蓝收敛、不比主按钮更亮 |
| 6.2 字体 | 新增 `theme::Font::Mono`（Consolas 13px），只读路径/网址 + 笔记目录/录音目录/会议记录目录/接口地址四个输入框用等宽 |
| 5 逐页 | 输入页改**等宽双列网格**（每列 `(iw-20)/2`，数字框 88px）；词库两段说明间距 8px；AI 页只靠 20px 组间距分组；语音页改**两列网格 + 卡片内分隔线**（新增 `Ui::dividers`）；关于页三组统一 20px 组间距 |

**没照做的一处**：3.1 建议"页标题统一用中文 UI 无衬线字体"。保留朱雀仿宋 24px ——
内容区就这一处有墨味，用户前面几轮一直在往更有性格的方向调，砍掉会退回通用 Windows 设置页。
字号按建议从 26 降到 24。

**验证**：`cargo test --release` 25 项全过；构建只有原有 2 条警告；八页截图在 `docs/design/proposed/`。
顺手修掉一条新警告（`thread_local!` 上方的 `///` 文档注释对宏无效，改成 `//`），
并删了因 `note2` 而失效的 `CORPUS_WHEN` 常量。
**没验证**：125% DPI 真机观感、键盘 Tab 顺序。

## 本轮第三轮：三段深度 + 图标 `i` 换回白色（2026-12-20 深夜，接上一节）

用户原话：「上面用深色，左边用稍微浅一点，右边更浅，这样就可以吧 logo 中间的 i 换回白色」。

**三段深度**：标题栏（最上面）最深 → 侧栏浅一档 → 内容区最浅。

| 区域 | 颜色 | 相对上一档 |
|---|---|---|
| 标题栏 | 深海蓝 `#03163A` | — |
| 侧栏 | 品牌蓝 `#062657`（原来也是深海蓝） | 1.21:1 |
| 内容区 | 纸灰 `#E9EDF3` | 已是全窗最浅，未动 |

连带要重排的台阶（侧栏变亮后，原来的悬停/选中底反而比侧栏暗）：
- 悬停底 `#08224A` → **品牌 800 `#0C3672`**（侧栏上 1.41:1）
- 选中底 `#0E3A78` → **`#124A94`**（侧栏上 1.71:1）
- 新增 `theme::CAPTION_BG` / `CAPTION_TEXT`，标题栏不再借用 `SIDEBAR_BG`

**图标 `i` 换回白色**：`tools/draw-logo.py` 的 `SETTINGS_PLATE` `#03163A`→`#062657`、
`SETTINGS_INK` `#8FD3FF`→`#FFFFFF`，用 `py tools/draw-logo.py --settings` 重新生成
`installer/inklink-settings.ico`（**必须用 `py`，那个 Python 才带 Pillow**；沙盒里的 `python` 没有）。
变体和原版 `inklink.ico` 现在只差 alpha：变体是直通 alpha（圆角半透明像素的 RGB 就是底板色，
贴同色侧栏不出暗边），原版是预乘色 —— 所以仍然需要变体，不能直接用原版。
`theme::ICON_PLATE` / `ICON_GLYPH` 跟着改成 `BRAND` / `PAPER`。

⚠️ **又推翻了 2026-12-16 的"决定 1：侧栏比品牌蓝更深"**。`theme.rs` 那条单测改成
`标题栏比侧栏深_且图标底板就是侧栏色`。

**验证**：`cargo test --release` 25 项全过（含读 ico 核对底板/字形/无暗边的两条）；
八页截图在 `docs/design/proposed/`。
**没验证**：125% DPI 真机观感、Win11 22H2 以下的标题栏退回路径。

## 本轮第二轮：标题栏 / 品牌区 / 页头（2026-12-20 晚，接上一节）

用户圈了四处说还是丑：系统标题栏、标题栏与客户区之间那条深色带、侧栏品牌区、页标题 + 墨滴。
量过像素后确认**前两处是同一件事**：系统标题栏是浅色 `#EEF4F9`，直接接深蓝侧栏，中间还夹
3px 的深色过渡带（`#A3ACBB` → `#3F4E69` → `#1D2E4E`），是"白 → 黑 → 深蓝"三段式。

**改了什么**

1. **标题栏涂成侧栏的深海蓝**（`main.rs` 的 `paint_caption_bar`，`WM_CREATE` 里调）。
   用 `DwmSetWindowAttribute`：`DWMWA_CAPTION_COLOR(35)` + `DWMWA_TEXT_COLOR(36)` +
   `DWMWA_BORDER_COLOR(34)`；这三个是 **Win11 22H2 才有**的，认不了就退回
   `DWMWA_USE_IMMERSIVE_DARK_MODE(20)`（Win10 20H1+，标题栏变深灰而不是深蓝）。
   `dwmapi` 是自己 `#[link]` 声明的（和 `EnableWindow` 一样，windows-sys 0.61 里没有）。
   ⚠️ **推翻了 2026-12-16 的"决定 3：标题栏退回系统默认、不改色"**，`theme.rs` 里那条单测
   改成了 `标题栏颜色取自色板`（只钉住颜色来源，不钉死用哪个属性）。
2. **品牌区**：图标 64px → **40px**（64 占侧栏三分之一，把名字压得没分量）；
   "inklink" 从雅黑 600 18px 换成**朱雀仿宋 24px**（新增 `theme::Font::BrandSerif`，
   没装仿宋退回雅黑 22px/600）。侧栏这一处是全窗最有墨味的地方。
3. **页头**：标题从品牌蓝改**墨色**、仿宋 30px → 26px；**标题末尾的墨滴删掉**，
   换成标题下方一道 **28×2 的品牌蓝短横**。页头三级 = 墨字 / 蓝线 / 灰说明。
   `BODY_Y` 96 → 104（会议页内容到 y≈488，页脚线 556，仍有余量）。
4. 导航整体上移：`NAV_Y` 112 → 100（品牌区变矮后补回节奏）。

**验证**：`cargo test --release` 25 项全过；`cargo build --release` 通过（dwmapi 链得上）；
八页截图在 `docs/design/proposed/`，标题栏深蓝在 `PrintWindow` 抓的图里就是深蓝，说明是真实合成结果。
**没验证**：Win11 22H2 以下的机器（退回 immersive dark mode 那条路）、窗口失焦/获得焦点时
标题栏会不会被系统调暗、125% DPI 真机观感。

## 本轮：设置窗配色重做 —— 墨与纸（2026-12-20，2.2.35 之上，未发版）

用户原话：「现在的颜色搭配太丑了」。主色（深海蓝 `#03163A` / 品牌蓝 `#062657` / 冰蓝 `#8FD3FF`）不动，其余配色重做。

**诊断**：上一版内容区是整片浅钢蓝 + 白卡 + 深蓝侧栏 —— 蓝色铺满整窗，是最常见的企业后台配色，没有墨感。

**这一轮做了什么**

1. **蓝色收进侧栏和强调**。内容区、卡片、输入框全部落到同一支中性冷灰阶上（B 只比 R 高 6–12）：
   内容区 `#E9EDF3`、卡片 `#FDFEFF`、输入框凹槽 `#F1F4F8`；文字 `#101A2B` / `#46546A` / `#5C6A80`；
   卡片边 `#DCE2EB`，控件边 `#5A687F`。蓝色只剩四处：侧栏、主按钮、复选框选中面、墨点。
2. **输入框从"白底 + 直角深边"改成"凹槽灰 + 圆角边"**。新原语 `aa_ring_fill`（1px/2px 边通用，抗锯齿）；
   得焦时边 1px→2px 并换品牌蓝。EDIT 子窗口在框里内缩 6/4px，四个角归父窗口画，所以圆角不会裁字。
3. **侧栏导航分组**：输入法（输入/外观/学习/词库）· 智能（AI/会议/语音）· 关于（钉在侧栏底部，版本号上方），
   组间一条 `#1B3A66` 细线。选中态从"伸到侧栏右沿的浅色带"改成四边对称内缩 10px 的深蓝块 `#0E3A78`
   + 冰蓝字 + 冰蓝墨滴（原来那块浅色是整窗最亮处，太跳）。
4. **页脚重排**：`FOOTER_H` 78→64，状态行与按钮同一行；「全部恢复默认」降级成幽灵按钮（无描边无面）；
   「生效时机」贴到页脚分隔线上方（原来固定 y=460 悬在半空）。
5. **复选框 / 单选自绘**（换掉系统 `#0078D4` 亮蓝方块）。
6. **标题墨点**从字顶移到基线上，读作"写完落笔的一点"；卡片圆角 8→6（GDI 的 1px 圆角描边 8px 会断口）。

### ⚠️ 自绘复选框踩到的坑（下次一定先看这条）

`BS_OWNERDRAW` 是 **0x0B**，`BS_AUTOCHECKBOX` 是 0x03、`BS_AUTORADIOBUTTON` 是 0x04 —— **位是重叠的**。
`WS_TABSTOP | BS_AUTOCHECKBOX | BS_OWNERDRAW` 或起来还是 0x0B，控件变成普通自绘按钮：
既不自己翻勾选态，`BM_SETCHECK` / `BM_GETCHECK` 对它**完全无效**（实测设 1 之后读回来仍是 0）。

所以：样式只写 `BS_OWNERDRAW`；勾选态存在 `main.rs` 的 `CHECKS`（thread_local `Vec<(HWND, bool)>`）里，
`checked()` / `set_check()` 读写这张表，点击和空格统一在 `WM_COMMAND` 的 `BN_CLICKED` 里
`toggle_owner_check` 翻（单选在那里做互斥）。外部进程读不到勾选态，回归只能靠截图或看注册表。

### 验证到了哪一级

- `cargo test --release`：**25 项全过**（原来 23 项，新增圆头线段判定、抗锯齿原语不越界）。
  对比度闸门全部守住：文字 ≥4.5、控件边原始色 ≥4:1（125% DPI 稀释后仍 ≥3:1）、主按钮字 ≥7。
- 逐页截图八张（`docs/design/proposed/`）：从 `C:\Users\Public\inkshot\` 干净目录跑的，
  **没有部署到 Program Files**。
- 真鼠标消息点过复选框与单选：勾选翻转、单选互斥都正常（截图确认）。
- 点「保存」前后比对 `HKCU:\Software\inklink\Config`：**逐项一致**，保存链路没被改坏，主人配置没动。
- **没验证**：键盘空格翻复选框、Tab 焦点顺序、`AI_Provider` 单选写进注册表的端到端（只验证了幂等保存）；
  125% DPI 真机观感。

### 已知小问题

`tools/shot-settings.ps1` 截第一页时，页脚的「关闭」按钮**偶发空白**（八页里只有第一张会中）。
重截一次就好 —— 是 `PrintWindow` 抓到了按钮重绘前的表面，不是界面问题（和上一轮记录的坑同源）。
`tools/check-settings-shots.py` 还没接这个检查。

### 部署

本轮只改了 `settings/src/theme.rs` 与 `settings/src/main.rs`，没动 `settings` 以外的东西，
`tools/deploy-local.ps1` / `release.ps1` / `install.ps1` 不需要同步。要装到本机：

```powershell
Get-Process inklink-settings -ErrorAction SilentlyContinue | Stop-Process -Force
Copy-Item C:\dsh\work\inklink\settings\target\release\inklink-settings.exe "C:\Program Files\inklink\inklink-settings.exe" -Force
```

## 本轮：设置六页化 + 安装覆盖旧版 + 导入后热重载（2026-11-22，2.2.17）

按 `docs/交接-设置六页化与安装自动覆盖.md` 做的三件事：

- **B 安装器**（`installer/setup/src/main.rs`）：DLL 装成 `inklink_tsf_<版本>.dll` / `inklink_tsf32_<版本>.dll`，
  COM 指向实际写入的路径；旧 DLL 等注册表改指新文件后再清理（`retire_old_dlls`），删不掉的登记重启删除。
  同版本重装：内容相同跳过，内容不同且被占用写 `<名>-<秒>.dll`。`--extract` 保持原名（CI 要），
  `--extract <目录> --versioned` 按安装时的名字解出。`install.ps1` 同步，`diagnose.ps1` 不再查固定名。
- **A 设置窗**（`settings/src/main.rs`）：六页（输入/外观/学习/词库/AI/关于），页签是 ID 2001–2006 的
  BS_PUSHLIKE 单选按钮；控件一次建好按页分组，切页只改可见性；读写注册表的四个函数没动。
  「恢复默认」改用 `default_config()`（联想条回到关，之前会被勾上）。
- **C 热重载**（方案 1）：导入成功且语料文件确实变了 → 设置窗 taskkill 旧引擎、自己拉起新引擎并等管道就绪。
  语料没变不重启。`--import` 命令行不重启引擎。
- **坑**：DSH 会话里从仓库目录启动的 exe 写 HKCU / %TEMP% 会被拒（同一个 2.2.16 设置窗放在 Program Files
  能保存，拷进仓库目录就报「写注册表失败」）。验证设置窗要先拷到 `C:\Users\Public\inkprobe\` 再跑。
- **未验证（需要真机）**：开着微信/explorer 双击 setup 覆盖安装；装完注册表 `InprocServer32` 指向
  `inklink_tsf_2.2.17.dll`；重开的程序日志里 `activate … version=2.2.17`；设置窗的视觉排版（文字是否被截断）。
## 本轮功能：可编辑、可滚动原文（2026-11-11）

- 原文预览框点击后打开原生多行 EDIT 窗口；点粘贴也会进入该窗口，可自动换行、滚动、选择和修改。
- 「应用修改」通过 `set_source_pasted` 更新 AI 原文并清除旧结果；取消不应用修改。沿用 AI 输入字数上限，超限保留编辑器内容并提示。
- 编辑器为独立可激活窗口，避免给 WS_EX_LAYERED/NOACTIVATE 面板塞子控件导致焦点/绘制问题。不调用 PostQuitMessage，避免退出宿主消息循环。
- Rust lib 回归通过；仍需真机验证粘贴长文、滚轮浏览、修改后 AI 请求使用修改稿。

## 本轮修复：AI 粘贴文字越界（2026-11-11）

- 根因：`ai_panel::text` 自绘混排没有按传入矩形裁剪，长文超出原文/结果区域；CRLF/LF 也被当成普通 token。
- 修复：SaveDC → IntersectClipRect → 绘制 → RestoreDC；显式处理换行，超过矩形高度停止排版。
- 验证：现有 GDI 测试接缝新增长篇中英混排像素检查，框外像素必须保持背景；全套 Rust lib 测试通过。
- 边界：超出框高度的内容裁剪显示，本轮不新增滚动控件。原文/结果数据不截断。


> **最后更新**：2026-11-06（1.1.43） ｜ **当前阶段**：M0/M1 完成，产品化 P0–P1、P3、P4、P5 已做完 ｜ **总体进度**：M0 ✅ M1 ✅ P1 ✅ P2a ✅ P3 ✅ **P4a ✅ P4b ✅（1.1.38）** P5 ✅（仓库已公开，CI 出过 v1.1.27/28/29）｜ 下一步 **M2 切片 1**（笔记术语进候选，ADR-0009 + PLAN），P2b 设置台看后面还要不要 ｜ **已知问题**：单次查询引擎侧 ~2ms（带 app 段），老客户端 15ms；AI 失败静默、无进度提示，选区 >2000 字不处理

---

## 一、这个程序现在是什么

**inklink 是一个 TSF 输入法**（不再是热键面板）。架构（ADR-0006 决定）：

```
应用进程（记事本/WPS/浏览器…）
  └─ inklink_tsf.dll（薄壳：收键、查候选、上屏，无词库）
         │  \\.\pipe\inklink-engine  往返 <1ms
         ▼
     inklink.exe --serve（词库 8 万条 + 切分 + 排序，独立进程）
```

**铁律**（AGENTS.md 已改）：引擎绝不进别人进程；DLL 只能是薄壳，`DllMain` 不做事、`DllCanUnloadNow` 恒 `S_FALSE`。

上一轮失败复盘 + TSF 蓝图见 `docs/tsf-plan.md` 和 `docs/adr/0006`。

---

## 二、做到了哪一步

| 里程碑 | 内容 | 状态 |
|:---|:---|:---|
| T1 | 注册成 TSF 输入法，出现在 Win+Space 列表 | ✅ |
| T2 | 按键流打通到 OnKeyDown | ✅ |
| T3 | 能打中文（查词库→候选→上屏），快捷键/退格/错误恢复 | ✅ |
| T4 | 组合串显示（拼音显示在光标处）+ 候选窗（收起 1×5 / 展开 5×5） | ✅ |
| T5 | 兼容与兜底（引擎进程生命周期、32 位、安装器、标点/英文模式） | ✅ |
| M1 | 用户词库学习（`码 → 词 → 次数`，自建记忆层；误选撤回、整句学习、跨应用记账、分词边界） | ✅ 1.0.13 |
| M1 续 | 组合串按音节显示分隔符（`xian` → `xi'an`） | ✅ 1.0.14 |
| M2 | Obsidian 语料（用户笔记进词库） | ⬜ 未开始（P6） |
| M3 | AI（离线词库体检、润色/续写/翻译） | ⬜ 未开始（P4 壳 / P6 实体） |
| T5d | 拼音下划线（`ITfDisplayAttributeProvider`） | ✅ 1.0.15 |
| P0 | 全局状态（中英 + 中文标点开关，注册表） | ✅ 1.0.17 |
| P1 | 浮条（中/英、标点、☰、拖动记忆；1.1.10 起由 DLL 在宿主进程内自绘，去托盘/开机自启） | ✅ 1.1.0（1.1.10 改进程内） |
| P3 | 配置外置 + 候选窗暗色（`HKCU\Software\inklink\Config`；列数/行数/撤回窗口/学习开关） | ✅ 1.1.21 |
| P5 | 发布工程化（一键取 librime、裁 data、引擎编译脚本、CI 出包、单文件安装器） | ✅ （CI 未实跑：仓库还没 remote） |

### 已完成的细节（实测验证）

- `xiangmu`+空格 → 「项目」；`nihao`→「你好」；`zgrm`→「中国人民」（简拼）
- 快捷键 Ctrl+A/C/V、Shift 打大写、CapsLock 打英文、Tab/回车/方向键正常
- 打错字（`xiangmm`）→ 前缀回退出候选，上屏后多余字母自动删除
- 回车 = 原样上屏拼音（恢复通道）
- 引擎管道用 NULL DACL（Box 持有，防悬垂指针），跨用户可连

### 代码位置

| 文件 | 作用 |
|:---|:---|
| `tsf/src/lib.rs` | COM 骨架 + 注册 + 按键状态机 + 查询/上屏 |
| `tsf/src/ipc.rs` | 命名管道客户端 + SendInput 上屏 |
| `tsf/src/bin/probe.rs` | 诊断工具（枚举语言配置 + 测试实例化） |
| `app/src-tauri/src/engine_server.rs` | `--serve` 引擎服务（管道服务器 + NULL DACL） |
| `app/src-tauri/src/engine/` | 词库/切分/排序（复用，未动） |
| `vm/deploy.ps1` `uninstall.ps1` `diag.ps1` | VM 部署/卸载/诊断脚本 |

---

## 三、怎么接着做（T4：组合串显示）

**目标**：打 `xiangmu` 时拼音直接显示在文档光标处、带虚线下划线，和搜狗/微软拼音一样。

**子步骤**：

1. **拿到光标处的 ITfRange**——已知坑：windows-rs 的 `ITfContext::GetSelection` 只返回字符位置（`TS_SELECTION_ACP`）、`GetStart` 返回 `IAnchor`，都**不是**标准 TSF 的 `TF_SELECTION.range`。需要先搞清楚 windows-rs 里怎么拿 ITfRange（可能需要 `GetSelection` 的另一个签名，或手动建 range）。
2. **ITfEditSession**：实现 `ITfEditSession_Impl::DoEditSession(ec)`，在里面做插入/更新。
3. **ITfCompositionSink + StartComposition**：首次字母时 `StartComposition` + 写拼音；后续字母更新文本。
4. **ITfDisplayAttributeProvider**：注册显示属性提供者，给组合串加下划线（这是独立的 TIP 注册）。

**签名已确认**（windows 0.61）：
- `ITfContext::RequestEditSession(tid, pes, flags) -> Result<HRESULT>`
- `ITfContext::StartComposition(ec, range, sink) -> Result<ITfComposition>`
- `ITfRange::SetText(flags, acpstart, acpend, &[u16]) -> Result<TS_TEXTCHANGE>`
- `ITfEditSession_Impl::DoEditSession(&self, ec) -> Result<()>`
- `ITfCompositionSink_Impl::OnCompositionTerminated(&self, ec, Ref<ITfComposition>) -> Result<()>`

---

## 四、关键教训（务必先读，避免重蹈覆辙）

1. **按键状态机必须放在 `OnKeyDown`，不是 `OnTestKeyDown`**——用 `fForeground=TRUE` 注册的接收器，TSF 跳过 `OnTestKeyDown` 直接调 `OnKeyDown`。曾把修饰键检查放错位置，Ctrl+A 修了很多轮才明白。
2. **只认领真正处理的键**：空闲时只认领"无 Shift/CapsLock 的纯字母"，其余（Tab/回车/方向键/符号）全放行；Ctrl/Alt/Win 组合永远放行。
3. **注册必须走 TSF 接口**（`Register` + `RegisterCategory(GUID_TFCAT_TIP_KEYBOARD)` + `AddLanguageProfile` + `EnableLanguageProfile`），只写注册表系统不认。重复注册时这些接口返回 `S_FALSE`，要当成成功（`ignore_s_false`）。
4. **NULL DACL 描述符要用 Box 持有**，否则 `SECURITY_ATTRIBUTES.lpSecurityDescriptor` 指向被 move 的栈变量，ACL 修复形同虚设（cands=0 查了很久）。
5. **DLL 一旦被加载就驻留**（`DllCanUnloadNow=S_FALSE`），改代码后必须：换 DLL 文件名注册 + 重启应用进程，否则跑的还是旧 DLL。
6. **引擎进程是独立生命周期**：崩了不会自启，DLL 连不上管道就静默 `cands=0`。验证前先确认 `Get-Process inklink` 存在。
7. **给 Windows 写含中文的 .ps1 必须带 UTF-8 BOM**，否则 PS 5.1 按 ANSI 解析会崩。
8. **VM 验证**：Hyper-V「Windows 11 开发环境」+ 快照 `tsf-base`；PowerShell Direct 用本地测试账号（口令不入库，见你自己的密钥管理器）；`Copy-VMFile` 只能 Host→Guest，同名文件会报错，用新文件名。

### 部署命令（在 VM 内）

```powershell
# 推送 DLL 后，注册（改用唯一文件名 + 直接改注册表路径）：
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$dll = "C:\Program Files\inklink\inklink_tsf_$stamp.dll"
Copy-Item 'C:\Users\Public\inklink_tsfXX.dll' $dll -Force
Set-ItemProperty 'HKLM:\SOFTWARE\Classes\CLSID\{8F2A6C1E-4B3D-4F7A-9A21-5C6D7E8F9A0B}\InprocServer32' -Name '(default)' -Value $dll
# 引擎：
Start-Process 'C:\inklink-engine\inklink.exe' -ArgumentList '--serve' -WorkingDirectory 'C:\inklink-engine' -WindowStyle Hidden
```

### 构建命令

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"   # 必须先修 PATH（GNU rustc 会盖掉 MSVC）
cd C:\dsh\work\inklink\tsf
cargo build --release --target-dir target-static      # 静态 CRT，DLL 不依赖 vcruntime140
cargo test --release --target-dir target-static       # 122 个单测

# 引擎（x86 C++，链 Weasel 的 rime.dll）
.\tools\build-engine.ps1 -Dest C:\inklink-engine

# 从零铺引擎数据（下载 Weasel 0.17.4 + 校验 SHA256 + 裁 data + 铺 rime-ice 词库）
.\tools\fetch-librime.ps1 -Dest C:\inklink-engine -DownloadLexicon

# 出发布包（zip + 单文件安装器 + SHA256SUMS.txt + RELEASE-NOTES.md）
.\tools\release.ps1
```

> `release.ps1` 里编安装器那段必须先把 `~\.cargo\bin` 放 PATH 最前面。本机同时装着 GNU 和
> MSVC 两套 Rust，不修 PATH 会挑到 GNU 那套，编 `windows-sys` 时要 `dlltool.exe`（MSVC 里没有）
> 直接失败；报错长这样：`error calling dlltool 'dlltool.exe': program not found`。

---

## 五、决策记录（TSF 阶段）

| 决策 | 内容 |
|:---|:---|
| ADR-0005 | 面板改为「不抢焦点 + 键盘钩子」（已被 ADR-0006 取代） |
| ADR-0006 | 改用 TSF 输入法：薄壳 DLL + 引擎独立进程，取代面板方案 |
| — | 面板版保留为免安装降级模式 |
| — | T3 上屏先用 SendInput（临时），T4 换 ITfRange::SetText |

## 六、变更日志（TSF 阶段）

| 日期 | 做了什么 |
|:---|:---|
| 2026-10-22 | T1：注册成输入法，出现在列表（关键：键盘分类注册） |
| 2026-10-22 | T2：按键流打通（关键：OnTestKeyDown 返回 TRUE 才触发 OnKeyDown） |
| 2026-10-22 | T3：能打中文（引擎管道 + 候选 + SendInput 上屏 + 错误恢复） |
| 2026-10-22 | 大量踩坑记录见 `docs/tsf-plan.md` T1/T2/T3a 实测记录 |

---

## 七、T4 完成后的现状（2026-10-23 更新）

### 已实现

| 能力 | 说明 |
|:---|:---|
| 组合串显示 | 拼音通过 `ITfComposition` 显示在文档光标处 |
| 组合串内编辑 | 内部光标 + ←→ 移动 + 插入/退格/Delete 在光标处 |
| 候选窗 | 拼音行 + 5 列网格；收起 1×5，展开 5×5（25 个） |
| 候选导航 | 展开后 ↑↓ 换行、←→ 换列、到边界翻页；空格上屏高亮项；1-9 直选 |
| 引擎自愈 | 命名互斥单例 + DLL 激活时自动拉起（`CreateProcessW`） |
| 引擎日志 | `C:\inklink-engine\engine.log`，含 panic 钩子 |

### 已知未做：拼音下划线

拼音现在显示为**普通文字**（没有虚线），所以看起来"不像输入法"。要做成主流样式需要新增：

1. `ITfDisplayAttributeInfo`（5 个方法）—— 描述"下划线 + 前景色"样式
2. `ITfDisplayAttributeProvider`（2 个方法）—— 按 GUID 返回上面的 info
3. `IEnumTfDisplayAttributeInfo`（4 个方法，含 Clone）—— 枚举支持
4. **新的 CLSID** 给 provider，并在 `DllGetClassObject` 里分发；注册时加
   `RegisterCategory(provider_clsid, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER, provider_clsid)`
   和 `RegisterGUID(我们的属性 GUID)` 拿到 atom
5. 在 Compose 编辑会话里对 range 设属性：
   `context.GetProperty(&GUID_PROP_ATTRIBUTE)` → `ITfProperty::SetValue(ec, range, VARIANT(atom))`

**坑**：`ITfProperty::SetValue` 在 windows-rs 里要有 `Win32_System_Ole` + `Win32_System_Variant`
特性才会出现（vtable 字段被 cfg 掉了）；`ITfRange::Clone` 和 `ITfRange::GetRect` 则完全缺失。

估计 300–350 行，且要改进注册流程（新增 provider CLSID 属于**加性**改动，不动现有 TIP 注册）。

### 其他待办

- 候选窗美化（圆角/间距/配色）
- 引擎崩溃原因排查（日志已就位）
- 各应用兼容（WPS / 浏览器 / VSCode）
- M1 使用反馈排序、M2 个人词库、M3 AI

---

## 八、引擎换成 librime（2026-10-25）

### 为什么换

自研 Ranker 只能做「整词 + 前缀 + 简拼 + 一元词频」，实测打不出：

| 输入 | 自研引擎 | librime |
|:---|:---|:---|
| `jianzoupianfeng` | 见走片风（词库还没这个词） | **剑走偏锋** |
| `jiagjiang`（打错） | 家/加/价/假 | **价格将/价格/架构** |
| `jintiantianqihenhao` | 今天天气很好（碰巧对） | **今天天气很好** |

librime 是 **BSD-3-Clause**，自带音节切分、词图 + Viterbi、八股文语言模型、用户词库。

### 架构

```
inklink_tsf.dll (x64, TSF)  ──命名管道──▶  rime-server.exe (x86, 链 librime)
        │                                        │
   C:\Program Files\inklink\            C:\inklink-engine\
```

**为什么单独进程**：Weasel 分发的 `rime.dll` 是 **32 位**，而 TSF DLL 必须是 64 位。
进程间 32/64 位互不影响——这也正是 Weasel 自己的架构（x86 WeaselServer 服务 x64 前端）。

### 关键实现（`rime-server/`）

- **协议与旧 Rust 引擎完全一致**，DLL 只加了一个消息类型字节：
  `[u8 type][body]`，`1=查询`，`2=选词`
- **`FlushFileBuffers` 必须加**：否则 `DisconnectNamedPipe` 会丢掉客户端还没读的数据
  （表现为客户端只收到 count，收不到候选）
- **每连接一线程 + librime 互斥**：单实例循环会被一个卡住的客户端堵死
- **候选靠 `RimeGetContext` + `{Page_Down}` 收集**：`RimeCandidateList*` 这版返回空文本
- `rime\data\default.yaml` 的 `schema_list` 裁到只剩 `luna_pinyin_simp`，避免每次编译 8 个方案

### 部署

```
C:\inklink-engine\
  rime-server.exe     引擎（开机自启，HKCU Run）
  rime.dll            3.0 MB
  rime\data\          13 MB  词库与配置（54 万词）
  rime\user\          ~44 MB librime 构建产物（首次运行自动生成，约 1-2 分钟）
```

注册表 `HKLM\SOFTWARE\inklink` 的 `EnginePath` → `rime-server.exe`，DLL 会按它自动拉起。

### 已知未做

- **用户词库学习**：librime 这版 `RimeSelectCandidate` 不产生 commit，学不到。
  自建记忆层试过但导致查询崩溃，已回退。详见 `PLAN.md` T5a。
- 拼音音节分隔显示（librime 的 preedit 自带 `jian zou pian feng`，尚未用上）
---

## 九、现状与下一步（2026-10-26 更新）

### 已经能用的（用户本机日常在打）

| 能力 | 说明 |
|:---|:---|
| 中文输入 | librime 引擎（`C:\inklink-engine\rime-server.exe`，x86 链 `rime.dll`），整句/词组/简拼 |
| 组合串 | 拼音显示在光标处，**音节之间带 `'` 分隔**（`xiangmu` → `xiang'mu`、`jintiantianqi` → `jin'tian'tian'qi`、`zheg` → `zhe'g`，和搜狗一致；见 `pinyin::compose_view`），←→ 在串内移动，Backspace/Delete 在光标处删；**拼音下面有一条橙色点状下划线**（`display.rs`：`ITfDisplayAttributeProvider` + `GUID_PROP_ATTRIBUTE`，上屏前清掉） |
| 候选窗 | 拼音行 + 5 列网格；收起 1×5，展开 5×5（25 个）；**只给选中行标 1-5**，↑↓ 换行、←→ 换列、数字键选当前行；**鼠标左键点哪格选哪个**（窗口自己处理 `WM_LBUTTONDOWN`，`hit_index()` 算格子，回调把下标交给 `lib.rs` 的 `handle_cand_click`）；**靠近屏幕底部自动翻到光标上方**，右侧放不下自动左移（`candwin::place`，按显示器可用区算，已扣任务栏） |
| 翻页 | `-`/`=`（收起态 `-` 是分词符，展开态才是翻页）、PgUp/PgDn |
| 分词符 | `-`/`_` 留在组合串里、查询前剥离；**显示时按音节插 `'`**（`xi-an` → `xi'an`，用户给的边界优先保留） |
| 容错 | 拼音打一半也出候选：`zheg`、`zhge`、`xiangm`、`jig`、`shiq` 都能出「这个/项目/几个/事情」（引擎侧 `is_pinyin_code` 允许**一个**音节只打一半）；真英文词（`hello`/`github`/`world`）仍然英文候选排第一 |
| 纠错 | 多打/换位一个字母也能纠：`niihao`→你好、`xiangmuu`→项目、`zhemge`→这个、`shanghhai`→上海、`nihoa`→你好、`jintain`→今天。引擎侧 `edit_variants()` 生成变体（删重复/换位/删一个），`variant_score()` 排掉"单字母音节"那种垃圾切分；末尾半音节（`zheg`/`xiangm`）交给 librime 前缀匹配、不插手 |
| 分段上屏 | 选了一个字后**剩下的拼音保留**继续选（`pikeqiu` 选「皮」→ 串变 `keqiu`）；尾巴上多打的字母按汉字数吃掉 |
| 标点 | `,` `。` `;` `/` `\` `[` `]` 全转中文，Shift 变体 `？：《》「」`；**光标前一个字符是数字时 `.` `,` `:` 出半角**（`3.14` `1,000` `10:30`，判断在编辑会话里用 `preceding_char_is_digit()` 做，因为按键线程看不到文档内容）；**Shift+1~0 出全角 `！＠＃￥％……＆＊（）`**；**引号按一下开、再按一下合，自动成对 `“”` `‘’`**（`DQUOTE_OPEN`/`SQUOTE_OPEN` 两个全局开关）；**`-` `=` `_` `+` 永远半角不转换**（`halfwidth_symbol()`，Excel 公式 `=A1-B1` 要原样字符），空闲时干脆不认领这两个键 |
| 英文模式 | **全局的，不是每个应用各一份**（存 `HKCU\Software\inklink\State` 的 `Chinese`，DLL 每次按键现读、不缓存不起线程，见 `state.rs` 与 ADR-0007）；Shift 单击切（按下不动、松开才生效，期间按过别的键就不算单击）；CapsLock 开 = 大写英文；英文模式下不认领任何键（WPS/Excel 兼容）。**"按过别的键"要在 `OnTestKeyDown` 里记**，因为 `Shift+=`、`Shift+-` 这类我们根本不认领的键没有 `OnKeyDown` |
| 32 位 | `inklink_tsf32.dll` 注册在 `WOW6432Node`，WPS 等可用 |
| 模糊音 | 七组可选开关在 `rime-config\fuzzy.yaml`，跑 `tools\apply-fuzzy.ps1` 生成引擎配置并重启验证。**默认全关**（实测开 `zh_z` 会把 `zi` 的首选从「子」顶成「之」） |
| **个人词库（M1）** | 你选过的词会被记住并顶到候选前面：`xiangmu` 选一次「橡木」→ 以后 `橡木` 排第一。存在 `%LOCALAPPDATA%\inklink\user-words.tsv`（`码\t词\t次数`，UTF-8），重启不丢，最多 4000 组码自动剪枝。分段上屏按**选中字数**反推学到哪个码（`pikeqiu` 选「皮」记在 `pi` 下，不是 `pikeqiu`）。**选错了就把字删掉**：上屏后 2 秒内把刚上屏的几个字全删光，这次学习自动撤回；单字不学；`--review-dict` / `--prune-single` / `--forget` 可以巡检和清理。**整句也学**：分段选完一句话（≥2 次选择、≥4 字）会按整段全拼再记一条，下次打同样的全拼整句候选往前排；**删掉整句也会撤回**（逐词和整句是两条独立的账）。**按应用分开记账**：同一个拼音在微信里和 VSCode 里可以各记各的（`boost_score = 全局 + 本应用×2`），词库文件第四列是应用名。**分词边界也是信息**：打 `xi'an` 选「西安」只记在 `xi'an` 下（`-` 会自动换成 `'`），下次打 `xi'an`/`xi-an` 西安排第一，打 `xian` 仍然是「先」 |
| 安装器 | 脚本模板在 `installer\`，打包成 `dist\inklink-<版本>.zip`；`install.cmd` 一键装，带完整日志 `C:\Users\Public\inklink-install.log`，结尾 8 项自检 |
| 单测 | `cd tsf && cargo test --release` → 111 passed（按键认领、标点与引号交替、半角符号、数字后半角、Shift 组合键、拼音切分、音节分隔显示、分词边界、分段上屏、误选撤回、整句上报、候选窗摆放与点击、注入退格、显示属性、全局状态、浮条与菜单布局 / 绘制 / 圆角抗锯齿、品牌标取帧、浮条可见性仲裁（模拟宿主 + 穷举序列）、标点横向错开） |

### 还没做的（按建议优先级）

| # | 任务 | 为什么现在做 |
|:---|:---|:---|
| 1 | 设置台（P2，ADR-0007） | 浮条已就位（1.1.10 改进程内），点 ☰ 还是灰的；设置台是挂在浮条上的窗口，六页：输入/候选窗/模糊音/词库/AI/关于 |
| 2 | T5c 候选窗美化 | 圆角/间距/配色（并入 P3：做成可配置项） |
| 3 | 用户词库管理界面 | 现在只有命令行 `--review-dict`，桌面上没法看/删（放进上面那个设置台） |
| 4 | M2 Obsidian 语料 | 读用户笔记补专有名词（`extractor/` 有 v1 管线可复用） |
| 5 | M3 AI（离线）/ T5e 个人云 | 词库体检、润色/续写/翻译，原始愿景，最后做；AI 配置也放设置台 |

> **全局状态已就位（1.0.17）**：`HKCU\Software\inklink\State` 的 `Chinese` / `Punctuation`。
> **浮条已就位（1.1.0，1.1.1 起"用时才出现"；1.1.10 起由 DLL 在宿主进程内画，不再有 `inklink-ui.exe`）**：右下角可拖动，点「中/英」和「，。」两个方块切换状态。

- **浮条第一格放品牌标记**（1.1.3）：`installer\inklink-badge.ico`（透明底、字形撑满的字母 i），点它等同点 ☰；窗口 168→204px。
- **点浮条不会立刻消失**（1.1.3）：`Deactivate` 的收起请求会被"最近 1.5s 点过 / 鼠标还在浮条上"挡掉一次，否则点一下就没。
- **☰ 菜单是自绘的**（1.1.9，修"点一下变一条白带"）：窗口类 `inklink-menu`。系统的 `TrackPopupMenu` 在我们这种拿不到前台的 `WS_EX_NOACTIVATE` 窗口上会**永不返回**（模态循环卡死消息循环，随后 `user32.dll` 里 `0xc0000005`/`0xc000041d`）。菜单内选中走 `WM_LBUTTONUP`，`Esc`/点外面走 10ms 轮询；`row_at()`/`menu_size()` 有单测。
- **浮条改进程内**（1.1.10，ADR-0008）：`tsf\src\bar.rs`（`inklink-bar`）+ `tsf\src\menu.rs`，删掉 `tsf\src\ui_notify.rs` 与整个 `ui\` exe。`Activate`/`ActivateEx` → `bar::show()`、`Deactivate` → `bar::hide()`。菜单去「开机自启」「退出浮条」；`panic="abort"` 下必须 panic-free，菜单 `popup()` 的 `PeekMessageW` 只按菜单 hwnd 过滤、无 `std::process::exit`。
- **进程内浮条不能"一个进程一条"**（1.1.14，修"桌面上并排三条浮条"）：TSF 是**按线程**激活的，
  一个进程里几条线程各 `Activate` 一次就各建一个窗口；而 `Deactivate` 只在"这条线程不再用这个输入法"时来，
  用户 Alt+Tab 切程序**不会**触发它。两个修法：① 窗口句柄放 `thread_local!`（每条线程只看得见自己那条）；
  ② 600ms 看门狗（`TIMER_WATCH`）：不在前台就自己收起，回到前台再复活。
  （"同进程只留一条"在 1.1.14 是靠"先查有没有别的可见浮条"做的，还会偶尔冒出两条，2026-11-01 改成原子仲裁，见下一条。）
- **同一进程最多一条浮条**（2026-11-01，**已部署 1.1.20 / 提交 `014fc3b`**）：1.1.14 之后仍偶尔同时出现两条。根因是"想不想显示"（`WANTED`）
  和"是不是被看门狗收起的"（`AUTO_HIDDEN`）是进程级的，一条线程置了"被收起"，别的线程回到前台都绕过去重各放一条。
  现在实例状态按线程（`INSTANCE_VISIBILITY`），显示由进程级 `VISIBLE_OWNER` 的一次比较交换授权，收起时先隐藏、
  确认不可见再释放；枚举上下文放栈上、按 PID 过滤。编排入口 `drive_visibility`，有内存模拟宿主 + 穷举序列单测。
  同一轮里第三格的句号左移、逗号右移各 1 个设计像素（× DPI），不再上下对齐。
  细节、测试清单和**待做的手测清单**见 `PLAN.md`「修"偶尔同时冒出两条浮条"」一节。
- **配置外置 + 候选窗暗色**（2026-11-01，**已部署 1.1.21**；`Dark` 覆盖三处外观见 1.1.22）：用户调外观不用再改代码。配置放
  `HKCU\Software\inklink\Config`（不是 `ui.yaml` —— 这些值在按键路径上读，注册表读取原子且微秒级，
  不必引解析依赖、也没有"文件写一半"），DLL 每次现读、不缓存不起线程。五个值：`Dark`（候选窗暗色，
  缺省浅色）、`Cols` 3–9（列数，也是收起时每页条数）、`Rows` 1–9（展开行数）、`UndoMs` 0–10000
  （误选撤回窗口，0 = 完全不记账）、`Learn`（0 = 只查不学，**缺省开**）。默认值与之前写死的常量一致，
  升级不改变手感。用 `tools\config.ps1` 改，改完下一次按键生效，不用重启。**1.1.22 起 `Dark` 同时管
  候选窗、浮条、☰ 菜单三处**（暗色的激活色取近白，深蓝在深底上看不见；浮条靠 600ms 看门狗自己变色）。
  实现见 `tsf/src/config.rs`；说明见 `PLAN.md`「P3：配置外置 + 候选窗暗色」。
- **浮条标点格上下叠放、符号自己画**（1.1.14）：像搜狗那样上面句号、下面逗号；全角标点的墨迹只占字框底部，
  15px 字体画出来是一粒灰点，所以 `draw_ring`/`draw_comma` 用 GDI 圆/多边形直接画（和 ☰ 同一个思路，不依赖字体）。
> 所有应用同时切换（状态在注册表里，DLL 每键现读）。
> 显隐由 TSF 的 `Activate`/`Deactivate` 驱动——切到这个输入法才出现，切走自动收起，不再一直挂在角落。

### M1 个人词库学习（已实现，2026-10-27）

学的是**用户最终选了哪个词**，不是"出现过什么"。三步都做了，并且是按顺序验证过的
（上次一次性全加导致查询崩溃，这次每步都单测 + 端到端验证）：

1. 记录到内存 + 日志 —— 连续查询不崩
2. 落盘 `%LOCALAPPDATA%\inklink\user-words.tsv`（`码\t词\t次数\t应用名`，写 `.tmp` 再 `MoveFileExA` 原子替换）
3. 接排序提升：`query()` 返回前 `apply_user_boost()` 按次数 `std::stable_sort`

关键设计：

- **协议 v3**：选词上报要带 `code` 和 `word`（`[u8 2][u32 index][u32 code_len][code][u16 word_len][word]`）。
  原来只发下标 —— 引擎跨连接记"上次查询"在多应用并发时会串，下标脱离"当时查的是什么"没有意义。
  旧 DLL 只发 5 字节时引擎打 `select %u (no code: old protocol)` 照常回响应，不断连接。
- **学到哪个码**由选中字数决定（`learn_key()` 用贪心音节切分）：`pikeqiu`+「皮」→ `pi`，
  `pikeqiu`+「皮克」→ `pike`，`xiangmu`+「项目」→ `xiangmu`；英文那种切不动的记整串。
- **打英文不算选中文候选**：`word == strip_separators(code)` 时跳过。
- **存储位置不能在 `C:\inklink-engine\`**（普通用户没有写权限），也不该混进 rime 的 `user_dir`
  —— 那是引擎的配置区，用户词库是我们的产品数据。
- 剪枝：`USER_MAX_CODES = 4000`，超了先丢"最高次数≤1"的（用过一次就再没选过的）。
- `std::mutex g_user_mutex`：每连接一个线程，学习和查询会并发。
- `rime-server.exe --selftest` 有 32 项纯 ASCII 断言（`utf8_char_count` / `strip_separators` /
  `normalize_boundaries` / `split_lengths` / `learn_key` / `should_learn` / `boost_score`），
  不初始化 librime、不碰管道，CI 或排障时直接跑。

入口：`C:\dsh\work\inklink\rime-server\rime-server.cc` 的 `select_candidate()` → `learn()`。


#### 跨应用权重区分（2026-10-28 补）

以前所有应用共用一套词库：微信里养出来的习惯会影响写代码时候选。现在按**宿主 exe 名**分开记账。

- DLL 侧 `ipc::app_tag()`：`GetModuleFileNameW(null)` 取宿主进程路径 → 去 `.exe`、转小写
  （`weixin` / `code` / `notepad`），`OnceLock` 缓存一次。取不到就是空串（未知应用）。
- **协议 v5**：type 1/2/3 三种报文末尾**追加可选** `[u16 app_len][app]`。引擎先 `wait_readable(p, 100)`
  探一下，没有就当空串 —— 老 DLL 一个字节都不用改，也不会挂（1.0.1 那次死锁的教训）。
- 存储：`UserWord { total, apps }`，文件每条 `码\t词\t次数\t应用名`，**每个 (码,词,应用) 一行**；
  `total` 不单独存，读盘时求和。老的三列文件读进来就是"未知应用"，照样能用。
- 排序分：`boost_score(w, app) = w.total + w.apps[app] * 2`（本应用次数双倍）。
  只算本应用等于新应用里词库全关；只看全局又退回混在一起。
- 撤回也分应用：先扣当前应用，当前应用没记过就扣次数最多的那个。
- `--review-dict` 会打印分应用明细：`xiangmu -> 橡木  x2  {weixin:1,code:1}`。

实测（管道带 app）：`code` 里选「项目」、`weixin` 里选「橡木」之后，
`code` 查到 `项目|橡木|…`，`weixin` 查到 `橡木|项目|…` —— 同一份词库两个应用各排各的。


#### 分词边界学习（2026-10-28 补）

`xian` 是一个音节（先），`xi'an` 是两个（西安）。用户主动打边界就是在说"按 xi + an 切"，
所以我们**不再把它抹掉**：

- DLL：`normalize_boundaries()` 把 `-` / `_` 统一成 `'` 再发给引擎（`xi-an`、`xi_an`、`xi'an` 等价）；
  引擎内部才 `strip_separators()` 还原成 `xian` 喂 librime。
- 记账键带边界：`learn_key("xi'an", "西安") == "xi'an"`、`learn_key("xiang-mu", "项目") == "xiang'mu"`，
  分段上屏的 `pikeqiu + 皮` 仍然是 `pi`。
- 排序时两个键都看：带边界 ×4、抹掉边界 ×1。所以 `xi'an` 下学过的「西安」只在打 `xi'an` 时赢，
  打 `xian` 仍然是「先」。学过的词若 librime 没给，直接补到最前（最多 3 个）。
- 打了边界就不再追加"原始字母"候选 —— 用户已经在说这是拼音了。

实测：`xi'an` + 西安 学一次 → `xi'an` / `xi-an` 首候选都是「西安」，`xian` 仍是「先」。

⚠️ **librime 不认 `'` 当分隔**：`xi'an` 和 `xian` 喂进去候选集完全一样（schema 里的
`delimiter: " '"` 只在真实按键流里生效），所以边界只能靠我们自己记账。


#### 误选撤回（2026-10-27 补）

词库以前只加不减，选错的词会一直污染排序（实测 70 条里混了 `wojude -> 我局的` 这种）。
现在的判据是**行为信号**：上屏后 2 秒内把刚上屏的字全删光 = 选错了。

- DLL 侧 `CommitMark`（`tsf/src/lib.rs`）：提交时记下 `(码, 词, 剩余退格数, 2 秒期限)`，
  非拼写态按退格就递减，删光时发 `ipc::unlearn()`，然后**把退格放行**（`Ok(BOOL(0))`），
  所以用户看到的行为和平时打通格一样。
- 引擎侧 `unlearn()`（协议 v4 `type=3`）：计数 >1 就减 1，否则删条目。
- 不用 `ITfTextEditSink` 的理由：要新增编辑观察者 + 跟踪 range，出错就是挂死（见 1.0.1 选词死锁）。
- 单字不学（`USER_MIN_CHARS = 2`）：单字由语言模型排序，学一遍只会跟模型打架。
- **删字的三级级联**（`EditAction::DeleteBack`）：认领了退格就得自己把字删掉，但"怎么删"没有一条路对所有宿主都管用，所以三级依次试、**每级都要确认真的删掉了**：
  1. `ITfRangeACP::GetExtent/SetExtent` —— 最干净，给锚点和长度，没有歧义。
  2. `Collapse + ShiftStart` —— 有些宿主返回 S_OK 却一步没动，必须检查 `shifted != 0`。
  3. 注入原生 `VK_BACK`（`ipc::press_backspace`）—— WPS 正文控件在 ① 里 `GetExtent` 给 `(0,0)`、在 ② 里原地不动，只剩这条路。注入前用 `mark_injected_backspace(n)` 记次数，`OnTestKeyDown`/`OnKeyDown` 见到就把键放行给应用，否则会把自己的注入键再认领一次。
  注入标记有 1 秒超时：宿主如果把注入键吞掉，不能让标记一直挂着把用户真正的退格当注入键放行。

#### 整句学习（2026-10-28 补）



逐词学习只能记住"这个词选过"，记不住"这句话我习惯这么打"。



- DLL 侧 `SentenceAcc`（`tsf/src/lib.rs`）：第一次选词时记下当时**完整的拼音串**，

  之后每次选择把词拼到 `text`、`picks += 1`；这串拼音打完就 `ipc::select(0, 全拼, 整句)`。

- 上报门槛 `should_report_sentence(picks, chars)`：`picks >= 2 && chars >= 4`。

  只选一次的不报——那一次本身已按整串记过，再报会让计数翻倍。

- 复用 `type=2`，不新增协议；引擎 `learn_key()` 按字数切音节，四个字正好吃掉整串全拼。

- 两边都记（词码 + 全拼码）不冲突：`apply_user_boost()` 只加权命中当前码的条目。

- 未完成的记录在新起一句 / Esc / 退格删空 / 英文上屏 / 组合被外部终止 / 失焦时清掉。

- **整句的撤回**：逐词和整句记两条独立的账（commit_mark / sentence_mark），每按一下退格两边各减一个字；删掉最后一个词只撤那个词，一直删到整句没了就再撤整句那条。逻辑抽在 n step_mark(slot: &mut Option<CommitMark>) 里，能直接单测。

清理旧噪音：

```powershell
rime-server.exe --review-dict          # 按次数升序列出全部条目，单字带 <- single char
rime-server.exe --prune-single         # 删掉所有单字条目
rime-server.exe --forget wojude 我局的  # 删某一条（先停引擎，否则内存里的旧表会写回来）
```
### 版本号与构建 / 部署 / 打包

**版本格式 `X.V.Z`**（`VERSION` 是唯一真相源）：X = 里程碑（0=M0，1=M1，2=M2，3=M3），
V = 里程碑内阶段序号，Z = 修订号（每次发版 +1；**进入新阶段或新里程碑时归零**，沿用 SemVer 规则）。
例：`0.1.22` = 旧命名的 v22；M1 的第一个版本是 `1.0.0`。换阶段用 `Step-InklinkStage`，换里程碑用 `Set-InklinkVersion 1.0.0`。

```powershell
# 改完代码 → 自增 Z → 构建 64+32 位 → 部署到 C:\Program Files\inklink\inklink_tsf_<ver>.dll
powershell -ExecutionPolicy Bypass -File tools\deploy-local.ps1
# 只重新构建部署，不动版本号 / 只拷已有产物
powershell -ExecutionPolicy Bypass -File tools\deploy-local.ps1 -NoBump
powershell -ExecutionPolicy Bypass -File tools\deploy-local.ps1 -NoBump -NoBuild
# 打发布包 → dist\inklink-<ver>.zip（脚本从 installer\ 注入版本号，排除个人词库）
powershell -ExecutionPolicy Bypass -File tools\release.ps1
```

DLL 被加载后无法卸载：脚本每次用**新文件名 + 改注册表**，目标程序要重启才会用上新 DLL。
手动构建的话：`cd tsf` → `cargo build --release --lib --target-dir target-static`（64 位）/
`cargo build --release --lib --target i686-pc-windows-msvc --target-dir target-static`（32 位）。

### 踩过的坑（本阶段新增）

- **窗口按线程，"要不要显示"也必须按线程；"先查有没有、再显示"本身就是竞态**（2026-11-01 修"偶尔两条浮条"）：
  1.1.14 把窗口句柄放进了 `thread_local`，但 `WANTED` / `AUTO_HIDDEN` 还是进程级的，复活条件是
  `AUTO_HIDDEN || !any_other_bar_visible()` —— 任一线程在后台置了 `AUTO_HIDDEN`，几条线程的看门狗回到前台
  都直接放行。就算去掉这个短路，"两条线程同时查到没有、各自显示"仍然会发生，枚举结果放进程级 `ANY_BAR`
  还会被另一次枚举覆盖。正确做法是由**一次原子比较交换**授权（`VISIBLE_OWNER`，`-1` 哨兵覆盖
  "收起别的 → 绘制 → 显示 → 发布"全程），枚举只做清理和核验。这类问题光看真机复现很难，
  先把编排抽成纯函数 + 内存模拟宿主（能在"握着哨兵重绘时"插入另一条线程的请求），再穷举短序列，比手测可靠得多。
  附带：`cargo test` 进程一般不在前台，按新设计后台激活不显示，冒烟测试要用 `show_with_foreground(|| true)`。
- **想要圆角平滑就不能用 `SetWindowRgn`**（1.1.18 修，用户原话"四个圆角锯齿很粗糙"）：窗口区域只有
  "在/不在"两种，`CreateRoundRectRgn` 裁出来的角是一圈台阶，`RoundRect` 画的 1px 描边在角上也只剩
  几个孤立像素。浮条现在是 `WS_EX_LAYERED`：整条画进 32 位 DIB，最后按圆角矩形距离场统一算 alpha
  和描边（`apply_frame`），`UpdateLayeredWindow(ULW_ALPHA)` 交给系统合成。两点要记住：
  ① GDI 往 32 位 DIB 画字/图标**不管 alpha 字节**，所以 alpha 只能在最后一步统一写；
  ② 分层窗口不走 `WM_PAINT`，改了状态要调 `redraw()` 同步重画；显示前必须先 `redraw` 一次，
  否则窗口是空的。高度同时从 44 收到 36（`PAD` 6→4、`ITEM_H` 32→28），句号外径 8.7→6.4px。
- **小字号彩色文字不要用 `CLEARTYPE_QUALITY`**（1.1.16 修）：`CreateFontW` 传 `5`（ClearType，
  子像素抗锯齿）时，17px 的「中」「英」在笔画边缘会拉出橙/蓝色边，用户的原话是"字发花、很脏"。
  改成 `ANTIALIASED_QUALITY = 4`（灰度抗锯齿）后立刻干净。ClearType 适合白底黑字的大段文本，
  **不适合十来像素、还带颜色的界面文字**。标点格同理 —— 想过用字体画「。」「，」，
  14px 下就是两粒看不见的灰点，最后是 GDI 直接画形状（`draw_ring`/`draw_comma`），和 ☰ 一样不依赖字体。
- **空字符串的 `Vec::as_ptr()` 是悬垂指针（值 = 2），`DrawTextW` 会真去读它 → 宿主进程 AV**
  （1.1.11 修）。`text.encode_utf16().collect::<Vec<u16>>()` 在空串时是零长 `Vec`，
  `as_ptr()` 返回 `align_of::<u16>() = 2`；`DrawTextW(hdc, ptr, 0, …)` **并不会**因为
  `cchText == 0` 就不碰指针，它读 `0x2` 就 AV：`c0000005`、`ExceptionInformation[1] = 0x2`、
  报在 `user32.dll+0x24702`，从窗口回调逃出去升级成 `c000041d`（= `STATUS_FATAL_USER_CALLBACK_EXCEPTION`）。
  浮条第 0 格（品牌格）画的是图标，hover 时用**空串**调 `draw_item` 画高亮底 → 一悬停就崩，
  用户看到的是"白条 + 一个灰方块"（背景和第一格画完了，后面的没画）。
  修法：`encode_utf16().chain(once(0)).collect()` 再传 `len-1`（`menu.rs` 的 `wide()` 一直是对的）。
  **取证方法**：`%LOCALAPPDATA%\CrashDumps\*.dmp` 用 `tools\parse-dump.py` 解析，
  异常流的 `ExceptionInformation[1]` 直接给出访问的坏地址 —— 比猜"哪个 API 崩了"快得多。
  **另一个更隐蔽的坑**：`UpdateWindow` 只在窗口有无效区域时才同步发 `WM_PAINT`，
  上一次 `BeginPaint` 已经把区域验证掉了，所以"改状态 → `UpdateWindow`"的循环是空转的，
  测试全绿但宿主一悬停就死；回归测试必须先 `InvalidateRect` 再 `UpdateWindow`。
- **`MoveWindow` 的 `nWidth/nHeight` 是新尺寸，传 0 会把窗口缩成 0x0**（浮条"拖一下就不见了"）。
  拖动时要原样传回 `window_size()`。
- **绝对不要用 PowerShell 的 `Get-Content`/`Set-Content` 改中文源码**（本阶段真把 `tsf/src/bar.rs`
  整份毁掉过一次）。PS 5.1 的 `Get-Content` 按 ANSI(GB18030) 解码 UTF-8，中文全变 `娴潯锛?`，
  有些字节序列还会把紧跟的换行一起吃掉，于是文件里两行并成一行、cargo 报
  `error: unexpected closing delimiter: '}'`。只改代码就用 `edit`/`write` 工具；
  万一手滑了，`git checkout -- <file>` 回到上次提交再逐条重做，比修乱码快。
  附带坑：`[IO.File]::ReadAllBytes('相对路径')` 用的是 .NET 的 CWD（`C:\dsh\work`），
  不是 PowerShell 的 `cd` 目录 —— 一律传绝对路径。
- **`tools\deploy-local.ps1` 不能对 stderr 做任何重定向**（`2>&1`、`2>$null` 都不行）。
  脚本第 16 行是 `$ErrorActionPreference = 'Stop'`，而对脚本调用做 stderr 重定向后，
  `cargo` 写到 stderr 的 `Compiling …` 会被包成 `ErrorRecord` → 升级成终止错误 →
  脚本在 `cargo test` 那一行 exit 1（看起来像测试失败，其实测试根本没跑完）。
  只接 stdout：`& .\tools\deploy-local.ps1 -NoBump | Select-Object -Last 22`。
- **`release.ps1` 别把 `installer\` 里的二进制当文本改写**：它原本遍历整个 `installer\` 做版本号替换，
  图标 `inklink.ico`/`inklink.png` 也被 `ReadAllText` + `WriteAllText` 过了一遍，结果包内出现 73 KB 的
  坏 ico、168 KB 的坏 png。现在只遍历 `.cmd/.ps1/.txt/.md`，二进制由 `Copy-Item` 单独拷。
- `git commit -m` 带中文多行会被 PowerShell 拆坏（`error: unknown switch /`）→ 用 `git commit -F msg.txt`，文件 UTF-8 无 BOM。
- **`argv` 是 ANSI 编码**（中文系统上是 GBK），命令行传中文（`--forget <码> <词>`）会匹配不上
  UTF-8 存的词 → 用 `argv_to_utf8()` 转换（`MultiByteToWideChar(CP_ACP)` + `WideCharToMultiByte(CP_UTF8)`）。
- **误选撤回靠数退格，不靠 `ITfTextEditSink`**：后者要新增编辑观察者 + 跟踪 range，出错就是挂死。
- **原始字母当不当第一个候选，要看"像不像在打拼音"**：`is_pinyin_code` 说不像，不代表用户想打英文。
  现在再加一条判据 —— 前缀能连着切出 ≥2 个完整音节就是拼音（`shashahs` → `sha|sha|…`），
  这时中文候选排前、原始字母排最后；`github`/`hello`/`test` 前缀连一个音节都凑不出两个，仍排第一。
- **`OnTestKeyDown` 认领过的键，应用很可能收不到**，所以"认领但不处理（`OnKeyDown` 返 FALSE）"这种
  写法等于把键吃掉：撤回窗口里连按退格会出现"前两下没反应、第三下才删掉一个字"。要么别认领，
  要么认领了就自己把副作用做完（`EditAction::DeleteBack` 自己删字并返回 `BOOL(1)`）。
  异步编辑会话只有一个 `pending` 槽，连按两下会互相覆盖 → 次数要攒在计数器里
  （`pending_backspace`），会话一次删完。
- **"Shift 单击切英文"的判断依据不能在 `OnKeyDown` 里记**：`Shift+=`（打 `+`）、`Shift+-`（打 `_`）、
  `Shift+Tab` 这些我们**不认领**的键根本不会进 `OnKeyDown`，`shift_used` 一直是 false，
  松开 Shift 就被当成"单击切换" → 打个 `+` 输入法就变英文了。要在 `OnTestKeyDown` 里就记
  （`is_shift_chord(vk, shift, ctrl_alt_win)`），`OnKeyDown` 里也记一次做双保险。
- **"API 返回 S_OK"不等于"事情做成了"**：`ITfRangeACP::GetExtent` 在 WPS 正文控件里返回
  `S_OK` 但给 `(0,0)`，`ITfRange::ShiftStart` 返回 `S_OK` 但 `shifted == 0`。两处都信返回值，
  结果就是"日志写 ok、界面一个字没少"。删字现在三级级联、每级都验证；最后一级是注入原生
  `VK_BACK` 让宿主自己删，注入前记抑制次数，否则自己的注入键会再被认领一次。
- **给组合串加下划线没有 `ITfRange::SetDisplayAttribute` 这种接口**（msctf.idl 里都没有，网上抄的
  代码片段容易把人带沟里）。要走：`RegisterGUID` 拿 atom → `ITfDisplayAttributeProvider` 提供
  `TF_DISPLAYATTRIBUTE` → `ITfProperty(GUID_PROP_ATTRIBUTE).SetValue(VT_I4(atom))`。provider 可以挂在
  **同一个 CLSID** 上（TSF 会自己 QI），注册只是多加一个 `GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER` 分类。
  属性没有 `Clear`，清样式要写 `VT_EMPTY`，而且**上屏前必须清**，否则打出去的字一直带虚线。
  Electron 系（VS Code）不支持 `GUID_PROP_ATTRIBUTE`，那边拼音没有下划线属正常。
- **`AddLanguageProfile` 的字符串参数要自己补 NUL**：Rust 的 `encode_utf16().collect::<Vec<u16>>()`
  没有结尾 0，TSF 按 C 字符串读会越界 —— 表现是语言列表里我们的**图标路径变成一串乱码**
  （`…inklink_tsf_1.0.15.dll῅′ℹ…`）、名字也显示不出来。要 `desc.push(0)` / `icon.push(0)`，
  并且给一个真实存在的 `.ico`（`C:\Program Files\inklink\inklink.ico`，没有就退回 DLL 自身）。
- `.ps1` 必须 UTF-8 **带 BOM**；`.cmd` 必须**纯 ASCII + CRLF**（cmd.exe 按 OEM 代码页读，`goto` 在 LF-only 文件里会失效）。
- `net session` 判管理员不可靠（Server 服务被禁就恒失败）→ 用 `fltmc`。
- 拼写中按 `-` 的语义取决于是否展开：展开=翻页，收起=分词符。判定前必须先把 `expanded` 的 MutexGuard 放到块里释放，否则再 lock 会死锁。
- **引号开合状态要用 `fetch_xor(true)` 翻转，不能用 `swap(false)`**：后者每次都写成 false，
  于是第一下左、之后永远右，引号再也开不回来（0.1.27 的 bug）。单测当时只断言了"两下一开一合"，
  正好覆盖不到第三下 —— 状态机测试至少跑三个周期。
- **焦点不在可编辑区域时 TSF 照样把按键送进来**（我们是 `fForeground=TRUE` 的接收器），
  以前会在没光标的地方飘出候选窗。现在 `TextService_Impl::can_compose(pic)` 双向判定
  （`pic` 为空时再问 `ITfThreadMgr::GetFocus()` → `ITfDocumentMgr::GetTop()`），
  不成立就一个键都不认领；候选窗也去掉了 `(200, 200)` 坐标兜底——拿不到可信坐标直接不显示。
- **候选窗位置要在 DLL 里算，不能只传一个坐标**：只给"光标底边"的话，光标贴着任务栏时候选窗
  只能往下画，一半跑到屏幕外（用户拿搜狗对比出来的）。现在 `text_ext_pos`/`caret_screen_rect`
  都返回 `(x, 顶边, 底边)`，`candwin::place_in` 按显示器**可用区**（`GetMonitorInfoW` 的 `rcWork`，
  已扣任务栏）决定放下方还是上方、左右怎么贴边；翻上去的基准是顶边，用底边会盖住光标那一行。
- **rime 的 custom.yaml 文件名必须逐字等于真正 deploy 的 schema id**：我们跑的是 `luna_pinyin_simp`，
  早先写的 `luna_pinyin.custom.yaml` 从来没被读过（这是模糊音"改了没效果"的真凶之一）。
- **改 `speller/algebra` 要整段替换**：`speller/algebra/__append` 是无效写法，正确是
  `patch: speller/algebra: __patch: [...]`，且模糊音片段必须排在 `pinyin:/abbreviation` 之前。
- **改了 rime 配置必须重启 `rime-server`**：librime 只在 `RimeInitialize` 时发现配置变新并 deploy，
  文件写进去不会立刻生效（`tools\apply-fuzzy.ps1` 会重启 + 等 deploy + 用管道验证）。
- **`windows.h` 的 `max`/`min` 宏会把 `std::max(` 展开成语法错误**（`error C2589: '(': illegal token`）。
  `std::min<size_t>(...)` 带模板参数所以没事，`std::max(a, b)` 会被吃掉 → 用三元表达式，或加括号 `(std::max)(a, b)`。
- **诊断工具的输出用纯 ASCII**：控制台代码页和管道编码不可靠，`--selftest` 打中文在默认 GBK 控制台里
  会变成乱码（虽然断言本身是通过的），排障时反而让人怀疑是 bug。
- **改管道协议必须向后兼容，而且兼容分支要"立刻"生效**（2026-10-27 微信被系统杀掉的根因）：
  v3 选词报文多了 code/word，引擎在 `read_exact(&clen, 4)` 上死等，而还在跑旧 DLL 的进程只发
  `[type][index]` 五字节就等响应 —— **两边互等，应用的 UI 线程永久挂起**，Windows 判定"未响应"
  直接关掉它（`Application Hang`，Event 1002）。引擎的旧报文兼容分支原来放在 `read_exact` 失败之后，
  而 `ReadFile` 在没有数据时不会失败、只会阻塞，所以那个分支在正常使用中永远触发不到，
  只有客户端主动断开才轮到它。修法：**先用 `PeekNamedPipe` 探测有没有后续字节**（引擎侧 `wait_readable()`，
  等 100ms 没有就走老协议），DLL 侧所有管道读也改成 `read_exact_timeout()`（`QUERY_TIMEOUT_MS = 150`、
  `SELECT_TIMEOUT_MS = 100`），任何情况下都不许无限阻塞 UI 线程。
  回归探针：`tools\probe-legacy-select.ps1`（写 5 字节老报文，期望 100ms 内收到响应）。

## 十、P4b（AI 的界面）—— 已完成（1.1.37）

> 上一版这里写的是"接手要点"。P4b 已按那份要点做完并真机验证，这一节改成**现状 + 坑**。
> 引擎侧（P4a）**一行没动**：协议 6/7、WinHTTP、后台线程、`WM_APP + 30` 通知都是 1.1.34 的。

### 链路

```
☰ 菜单「翻译/改写/续写」
  → ai::from_menu(action)                     tsf/src/ai.rs
  → TextService 排 EditAction::ReadSelection  （单槽位，忙就跳过）
  → DoEditSession: GetSelection → GetText → ai::start
  → ipc 协议 6 → 引擎后台线程打 HTTP → PostMessage(bar hwnd, WM_APP+30, seq)
  → bar 的 wndproc 调 ai::on_done(seq)
  → ipc 协议 7 取回文本（内存读）
  → TextService 排 EditAction::AiApply → SetText 写回
```

### 代码落点

| 文件 | 作用 |
|:---|:---|
| `tsf/src/ai.rs`（新） | 动作编号、命令映射、任务记账（seq → 原文）、线程局部服务指针、`WM_AI_DONE`、`on_done` |
| `tsf/src/ipc.rs` | `ai_request()`（协议 6）/ `ai_result()`（协议 7）+ 报文与解析的纯函数和单测 |
| `tsf/src/lib.rs` | `EditAction::ReadSelection` / `AiApply`、`request_edit_if_idle()`、`current_context()`、`selection_text()`、`apply_ai_result()`、两个 thunk |
| `tsf/src/menu.rs` | 三个 AI 菜单项（命令 10/11/12）；AI 没启用时灰掉 + 一行说明 |
| `tsf/src/bar.rs` | `handle_menu` 派发 AI、`WM_AI_DONE` 分支、`bar::hwnd()` |
| `settings/src/main.rs` | 「启用 AI」+ 接口地址 + 模型名，读写 `AI_Enable`/`AI_Endpoint`/`AI_Model` |

### 设计上要记住的四条

1. **读和写各排一次编辑会话**，都用 `request_edit_if_idle()`：槽位占着就放弃，绝不挤掉
   用户正在打的那次组合串更新。AI 结果晚几秒才到，这期间用户很可能在打字。
2. **写回前核对选区**：重新读一遍选区，和发起时的原文比对，不一样就丢掉（只写日志）。
   同时 `is_composing()` 为真也丢掉 —— 不能把译文插进拼音中间。
3. **只有续写不替换**：`ai::replaces_selection()`；续写把选区塌到末尾再插入。
4. **服务指针按线程存**（`thread_local!`）：TSF 按线程激活，浮条也是按线程一条；
   存进程级会在浏览器那种多线程宿主里把结果交给另一条线程的服务实例。

### 怎么验（不用真模型）

```powershell
# 1. 起一个假 Ollama（返回「你好」，并把提示词记到 %TEMP%\inklink-mock-ollama.log）
python tools\mock-ollama.py 11435

# 2. 指向它（也可以直接在设置窗里填）
Set-ItemProperty 'HKCU:\Software\inklink\Config' AI_Enable 1 -Type DWord
Set-ItemProperty 'HKCU:\Software\inklink\Config' AI_Endpoint 'http://127.0.0.1:11435'
Set-ItemProperty 'HKCU:\Software\inklink\Config' AI_Model 'mock'

# 3. 走管道验证引擎（不涉及 UI）
powershell -ExecutionPolicy Bypass -File tools\probe-ai.ps1 -Action 0 -Text hello

# 4. 真 UI：记事本打 hello → 回车 → Ctrl+A → 浮条 ☰ → 翻译选中文字
#    成功时 DLL 日志（C:\Users\Public\inklink-tsf-<pid>.log）是：
#      ai: start seq=1 action=翻译 chars=5
#      ai: done  seq=1 action=翻译 chars=2
#      ai: apply action=翻译 -> ok
```

1.1.37 的实测结果：记事本里 `hello` 被替换成「你好」，假 Ollama 收到的提示词正好是
`把下面这段内容翻译成中文，只输出译文：` + 换行 + `hello`。截图在
`C:\dsh\work\shots\`（`1-selected.png` / `2-menu.png` / `3-result-translate.png`）。

### 这一轮踩到的坑（测试环境，不是产品 bug）

- **Win11 记事本会恢复上次没保存的标签**：第一次自动化跑出来的选区是 `deactivate\rhello`
  （上一轮留下的 `inklink-tsf-*.log` 的内容），看着"翻译成功"其实替换错了对象。
  自动化必须先 `Ctrl+A` + `Delete` 清空文档。
- **DSH 里的 PowerShell 是 DPI unaware 的**：`GetWindowRect` 给 96 DPI 虚拟坐标，
  `Screen.Bounds` 是 1536×864，截屏只抓到左上角一块。脚本里先 `SetProcessDPIAware()`。
- **前台锁**：用户在 WPS 里干活时 `SetForegroundWindow` 会静默失败，`Win+Space` 全打在
  别人的窗口里。自动化要先核对 `GetForegroundWindow()`，不对就别往下按键。
- 顺带记一笔：**别在用户正在用电脑的时候跑 UI 自动化**。这次就因为前台是 WPS 表格，
  半途停了下来，改用管道 + 一次干净的前台窗口把验收跑完。

### 1.1.38：状态字 + 退格撤回

- `bar::set_status(text, ttl)`：把一行字盖在浮条上（`WM_STATUS` 投递重画，`WM_TIMER` 到点擦掉）。
  AI 请求发出时显示「翻译中…」，回来显示「完成 · 退格可撤回」/「AI 失败（详见日志）」。
- `AiUndo`：写回成功后记下（原文、插入长度、写入后的 ACP 锚点、`UndoMs` 期限）。窗口内按一次
  退格，`EditAction::AiRevert` 核对光标还在原位后，删掉插入段并把原文写回；续写只删插入段。
- 不靠应用 Ctrl+Z：TSF 的 `SetText` 进不进宿主撤销栈各家不同。
- 单测 139 项（新增撤回区间的边界）。

### 1.1.39：单字兜底 + 两字整句学习

- 引擎：`prune_single_chars` 把单字挪到候选末尾（最多 5 个），不再直接删。验收：
  `wangjia` 末尾是 `王/望/往/忘/网`，选「王」后剩 `jia` 继续选「佳」。
- DLL：`SENTENCE_MIN_CHARS` 4 → 2；新增 `merge_sentence_code`（`keqiu` 是 `pikeqiu` 的后缀
  就不拼，`jia` 不是 `wang` 的后缀就拼成 `wangjia`）。
- 单测 141、引擎 `--selftest` 43 项。

### 打包踩到的两个真 bug（1.1.37 的包受影响）

1. `release.ps1` 把 `$ENG
ime\data` 拷到 `$files
ime` 时，目标目录不存在会把 **data 的内容
   拍平**到 `rime\` 下；安装脚本按 `rime\data` 找，静默跳过 → 装完**没有词库，一个候选都没有**。
2. `install.ps1` 从来没拷 `inklink-settings.exe`（浮条菜单的「设置…」点了没反应）。
   两处都已修，并补了自检项（rime 数据 / 设置窗）。

### 1.1.40：浮条 AI 三格 + 结果确认框

- 浮条 7 格：品牌 / 中英 / 标点 / 翻译 / 改写 / 续写 / ☰；亮暗切换进菜单（「暗色主题」）。
- 新增 `tsf/src/preview.rs`：AI 结果先弹确认框（NOACTIVATE，不抢焦点），点「确定」才
  写到文档；Esc / 点外面取消。`ai.rs` 用 `PENDING` 存待确认结果。
- 引擎提示词：改写 = 错别字/用词/逻辑；续写 = 前文不动、只输出新增。
- 单测 145、引擎 selftest 45。

### 1.1.41：英文原样候选（修 bug）

librime 对纯字母会返回满 50 个中文，而"追加原始英文"那段被 `out.size() < MAX_CANDS`
挡住，导致 `github`/`hello` 连原样候选都没有。改成满了先 `pop_back()` 腾位。
实测 `github`/`gith`/`hello` 第一候选就是原文。**英文联想仍没有**（见下）。

### 1.1.42：AI 面板

- 浮条 5 格：品牌 / 中英 / 标点 / **AI** / ☰。AI 点开是 `tsf/src/ai_panel.rs` 浮动面板。
- 面板：读选区 → 显示原文 → 翻译/改写/续写 → 结果 → 确定/取消/重新生成。
  未启用、没选中、生成中、失败原因都在面板里显示（用户反馈"没提示"）。
- 不抢焦点（NOACTIVATE），确认后走原来的 `EditAction::AiApply`。
- ☰ 菜单去掉三项 AI；单测 141。

### 1.1.43：AI 修好、面板常驻、浮条彩光、退格一次删、单字补全（2026-11-06）

用户一次报了五个问题，都修了。单测 152、引擎 selftest 52。

- **AI 用不了**（引擎）：配置的 `qwen3.5:9b` 是思考型模型，不关思考会先输出几百个 token 的推理，
  30 秒超时经常不够。请求体加 `"think":false`（实测翻一句 3.5s → 0.3s）；端点对它报 400 就去掉重试；
  `strip_think()` 兜底去掉漏进结果的 `<think>…</think>`；接收超时 30s → 120s。失败原因翻成人话显示在面板
  （`ai_error_text()`：Ollama 没开 / 超时 / 模型没装并给出 `ollama pull` 命令）。
- **选中的字进不了面板**（DLL）：两个原因叠在一起。① 只在点「AI」那一下读一次选区，点文档面板就关了；
  ② 读选区用的是"最后一次按键的上下文"——Kiro / VS Code 一个窗口里好几个编辑区，读到的是聊天框。
  现在面板开着时每 400ms 读一次**焦点文档**的选区（`focus_context()`），编辑会话请求时记下上下文
  （`pending_ctx`），`DoEditSession` 用同一个。选区没变不重画、只在长度变化时写日志（不记内容）。
- **面板常驻屏幕中下方**：放在当前显示器工作区底部正中（`bottom_center()`），只有 × 能关；
  宿主切到后台/输入法被切走时先收起，回来再出现。「取消」只丢掉结果；「确定」后面板不关，写没写进去
  显示在面板里（`ai::on_applied()`），写不进去时可以「复制结果」。
- **浮条彩光**：面板开着时浮条外圈一圈以紫为主的五彩光在转（`bar::set_glow`，40ms 一帧，只在可见时画）。
  为此浮条窗口四周常留 `GLOW_PAD = 7` 的透明边，命中测试/拖动/菜单位置都换算回本体坐标
  （`to_bar_coords()`）；记住的位置仍是本体左上角，老版本存的位置照常可用。预览图
  `tsf/target/bar-preview-glow.bmp`。
- **上屏后要按两次退格**：以前撤回窗口（上屏后 2 秒）里的退格是**认领下来自己用 `SetText` 删**；
  Chromium 系宿主（VS Code / Kiro / Edge / Electron）会把上屏后紧跟的那次外部删除丢掉，日志里两次退格的
  ACP 锚点一模一样。现在退格**不认领**，交给宿主自己删，我们只记账（`note_idle_backspace()`，按
  `(lparam, GetMessageTime())` 去重）。删掉了 `EditAction::DeleteBack`、注入原生退格那一整套
  （`INJECTED_BACK` / `ipc::press_backspace`）。AI 结果的退格撤回仍然认领。
- **单字太少**（引擎）：`prune_single_chars` 只留 5 个单字，非固定搭配一个字一个字找时经常找不到。
  改成 `arrange_single_chars()`：单字全部保留、挪到词后面，再用第一个音节单独查一次补齐（最多 60 个）。
  实测 `xiangmu` 单字 5 → 60、`wangjia` 16，查询 1～6ms。

**部署时的坑**：`deploy-local.ps1` 这次跑完设置窗构建后挂住超时（DLL 注册、图标、模糊音都已完成），
原因没查。引擎是手动换的：停掉 → 备份成 `rime-server.1.1.42.exe.bak` → 拷新的 → 重启。
**测试时的坑**：AI 协议 7 取走结果就删，两个测试脚本用同一个序号会互相抢，看着像"取不到结果"。

**还欠真机手测**：Kiro/记事本里上屏后退格一次删一个字；面板在文档里选字能实时出现；彩光转动；
`wangjia` 翻到「佳」以外的单字。
### 1.1.46：英文联想补全（2026-11-06）

打完 `gith` 想要 `github`，之前只有"原样上屏"。librime 只认拼音，英文词塞进 rime 词典
也只会被当拼音码（ADR-0009 同一个结论），所以自带一份词表在引擎里做前缀补全。

- 词表 `rime-server/en-words.txt`：4 万词，一行一个、越靠前越常用。来自 Norvig 的
  `count_1w`（Google Web 语料，取前 4 万），再补 ~96 个技术词（github / vscode /
  javascript / kubernetes / ollama / obsidian…）插在第 5000 名附近——排名只在同前缀的
  候选之间比较，插中间是让 `jav` 能先给 java/javascript 而不是被生僻词挤掉。
- 引擎启动时读进内存（40k 词约 300 KB，加载 <10ms），按词排序后二分找前缀区间，
  再按词频名次取前 6 个；`--selftest` 用假词表验（61 项断言）。
- 只在"看着就是英文"时补：纯字母、无分词边界、原样候选排在第一屏（`pos <= 1`）。
  像拼音的 `shi`/`code` 一个英文词都不塞，`xiangmu` 这类多音节输入完全不受影响。
- 补全占的是第一屏的位置，候选已经满 50 个时挤掉最后一个（最不常用的中文）腾位。
- 大小写跟随输入：`Git` → `Github`，`GIT` → `GITHUB`。
- 选中补全就是普通候选：`learn()` 照常记账，下次同一个前缀它排更前。

实测（WPS + 记事本，走管道查的同一份引擎）：`gith` → github / gitee / githubcom，
`git` → git / gitattributes / gitee / github / gitignore / gitlab，`ol` → old / older /
oldest / ollama / olympic，`jav` → java / javascript / javadoc / javac；
`shi` / `xiangmu` / `nimabi` 的候选一个字没变。

打包链路：`build-engine.ps1 -Dest` 顺带拷词表，`release.ps1` 把它归到 `eng/`，
`install.ps1` 装到 `C:\inklink-engine\en-words.txt` 并加进自检。漏了不会崩，只是没有补全
（引擎日志 `en words: ... not found`）。

### 1.1.49 / 1.1.50：窗口位置不再乱跳（2026-11-06）

用户："悬浮窗位置会动来动去，一会在屏幕左边一会在右边"。两个独立原因：

- **浮条**：窗口是**每个进程一条**（TSF 按线程激活），而位置只在 `ensure_window()`
  建窗口那一刻从注册表读一次。在 A 程序里拖走之后，B 程序那条还留在出生位置 ——
  切程序就像浮条跑到另一边。改成 `keep_on_screen()` 每次显示都跟一次
  `state::read_pos()`（以最后一次拖动为准），出界再挪回来。
- **AI 面板**：每次打开都是新窗口（`hide()` 会 DestroyWindow），没记过位置就按
  `foreground_work_area()` 的底部正中算 —— 多屏之间来回开，左一下右一下。
  改成 `ensure_window()` 里首次摆好就 `write_panel_pos()`，之后都用记下的位置。

> 环境提示：排查时发现机器上副屏不见了（只剩 0,0-1920x1080）。拔插副屏会让
> `fit_on_screen` 把窗口判成"出界"挪回主屏，插回去不会自动回去 —— 看起来也像乱跳。

### 1.1.47 / 1.1.48：候选窗瘦身、提到最上层、AI 面板粘贴（2026-11-06）

用户三个反馈一次修完。

- **候选窗太占屏幕**：单元格以前整页一律按最长候选取宽，一页里有个四字词，短候选之间
  就空出半格。改成逐列算宽（`col_widths`），内边距 14→10、行高 34→30、拼音行 24→22、
  最小格宽 96→76。同一份内容 528×120 → 440×102。命中测试改成按逐列宽度量。
- **候选窗被宿主的浮层盖住**（WPS 的 AI 面板）：显示时 `SetWindowPos(HWND_TOPMOST)`
  而不是 `SWP_NOZORDER` —— 窗口虽是 TOPMOST 建的，宿主浮层也是 TOPMOST 且后建。
  仍带 `SWP_NOACTIVATE`，不抢焦点。
- **AI 面板卡在"正在读取选中文字…"**：有的宿主读不回选区，状态机就一直停在 Loading。
  两处兜底：① 定时器 25 拍（≈1.25 秒）还没结果就退成"没选中"；② 输入卡右下角加了
  **「粘贴」**按钮，把剪贴板文字直接当原文（`clipboard_text()` + `set_source_pasted`，
  绕开"只在等选区时更新"的限制，出了结果也能换一段重来）。

顺带一条环境教训：用户机器上装了搜狗，`HKCU\\Control Panel\\International\\User Profile\\zh-Hans-CN`
里 inklink 不是 1（默认）。自动化测试前**先读这个键确认 inklink 是默认再打字**，
否则测到的是别人的候选窗（这次就这么乌龙了一场）。

### 1.1.51：联想（词接词）（2026-11-06）

用户提的：之前打过「加快社会渠道提能增效」「健全考核激励体系」，希望打「健全」能联想出
「考核」，选了之后再联想「激励体系」。

- **记**（引擎）：每次上屏一个词，把 `(前一个词, 这个词, 次数)` 记进
  `%LOCALAPPDATA%\inklink\phrase-pairs.tsv`。只记 2~8 个汉字的词对——单字太发散、
  超过 8 个字更像语料（那是 M2），都不记；标点/英文会把"上一个词"清掉，句子之间不会串。
- **联**（协议 9）：`[u8 9][u16 prev_len][prev][u16 cur_len][cur]`，一次往返同时
  "学一对 + 问下一串"，返回格式和查询一样。`prev` 为空 = 只问不学。
- **显示**（DLL 新窗口 `tsf/src/hint.rs`，窗口类 `inklink-hint`）：光标下方一条细条，
  最多 3 个词；点一下插进文档，再问它的下一段，于是能一路接下去。
  按键、Esc、切走、4 秒不动都会收起；不抢焦点。
- 引擎 selftest 63 -> 71（`pair_ok` 边界 + `top_next` 排序）。

**还欠真机手测**：这台机器的自动化抢不到前台（`SetForegroundWindow` 被拒），
需要人工打「健全」上屏、「考核」上屏，看联想条是否出现「激励体系」。

### M2 切片 1：笔记词汇进候选（2026-11-07）

「笔记里的词，打一遍就出来」——M2 的第一块闭环打通了。

- 管线：`tools/import-corpus.ps1 -Notes <目录>`
  → `extractor/scan_vault.py`（已有的抽取器，标题/双链/标签/粗体/重复算权重）
  → `extractor/build_corpus_tsv.py`（新：8105 字表做字→音，多音字取权重最高）
  → `%LOCALAPPDATA%\inklink\corpus.tsv`
- 引擎：启动读入 `g_corpus`，`query()` 末尾 `apply_corpus()` 把命中的词顶到最前
  （**不改 Rime 方案**，理由见 ADR-0009）；`rime-server.exe --review-corpus` 看条数。
- 排序：语料 > 用户学习词 > librime。
- selftest 71 → 77。

实测：写「项目代号赤兔」→ 导入 → 打 `chitu` 第一条「赤兔」，`xiangmudaihaochitu` 第一条「项目代号赤兔」。

**还没做**：目录监听/增量导入（现在要手动跑一次）；语料参与"被选中次数回调"的权重调整；
M2 之后是 M3（AI 实体）。

### 还没做的（留给 P6 / M3）

- 结果写进文档后**不能撤回**（它不属于组合串，`UndoMs` 那套管不到）。
- 没有"翻译整段/逐句对照"这类更强的交互；现在只处理 ≤2000 字的选区。
- 流式输出没接（引擎是一次性 `stream:false`）。

## 十一、下一步：M2 切片 1（笔记术语进候选）

1.1.37 已发布（tag `v1.1.37`，CI 出包）。产品化 P0–P5 到此齐了，剩下的核心空缺只有 M2：
**笔记里的词，打一遍就得出来**。

- 设计定案见 `docs/adr/0009-个人语料走引擎侧boost层.md`：语料单独存
  `%LOCALAPPDATA%\inklink\corpus.tsv`，引擎启动时读入，在 `query()` 里 boost/补词；
  **不改 Rime 方案**（合并词库的排序压不过语言模型，`custom_phrase` 加载语义试不通，
  两条路的实测结果都记在 ADR 里）。
- 落点、排序规则、测试接缝和验收在 `PLAN.md`「M2 切片 1」。
- 第一步只需：笔记目录 → `corpus.tsv` → 引擎读入 → `chitu` 第一条是「赤兔」。

**还欠一次手测**：P4b 的改写/续写只在单测里覆盖，真机只点过翻译（当时前台被 WPS 占着，
自动化没法安全抢焦点）。下次打开记事本顺手点一下两个新菜单项即可。


## 十二、2.2.18：Ctrl+C 被吃成拼音（2026-11-22）

**症状**：从 Excel/WPS 复制、粘到微信时，聊天框里会多出一个 `c`（有时变成汉字「尝」）。

**证据**（`C:\Users\Public\inklink-tsf-26388.log`，微信进程）：`test vk=17`（Ctrl 按下）之后
紧跟的 `test vk=67`（c）仍是 `claim=true`，于是 `compose buffer=c`，一提交就落进聊天框。
同一份日志里 Ctrl+A / Ctrl+X / Ctrl+V 都是 `claim=false`，只有 Ctrl+C 翻车 20 次 ——
说明 TSF 把"Ctrl 按下了"送到我们手上了，可字母按下那一瞬间键状态 API 已经查不到修饰键。

**改法**（`tsf/src/lib.rs`）：`OnTestKeyDown` / `OnKeyDown` 见到 Ctrl/Alt/Win 的 key-down 就记一笔
（`MOD_KEY_DOWN_AT`），`ctrl_alt_win_held()` 变成三路取并集：线程快照 `GetKeyState` +
全局实时 `GetAsyncKeyState` + 300ms 内的"刚按下"兜底；键码补上左右分身
（`VK_LCONTROL` / `VK_RCONTROL` / `VK_LMENU` / `VK_RMENU`）。方向选在安全的一边：最多漏认领一个字母，
绝不把 Ctrl+C 吃成拼音。`test` 日志行多一个 `hotkey=` 字段，下次再遇到一眼能分清是
"没识别到修饰键"还是"识别到了但别处认领了"。

**验证**：单测 165 项通过（新增 3 项：并集、兜底窗口、键码覆盖）；真机验证要等微信重启后
加载 2.2.18 再复现一次（GUI 抢焦点在 DSH 会话里做不到，没自动化）。

## 十三、2.2.33：语音模型下载器 + 设置窗「语音」页 + 取消排期（2026-12-13）

**起因**：发布包按 ADR-0011 不带模型（229 MB + 30 MB 进包等于逼所有人下），可包里也没装
`inklink-voice.exe`（`install.ps1` 漏了整条语音线）。结果是：同事装完点浮条麦克风毫无反应，
而本机因为 `deploy-local.ps1` 塞过模型，一直是好的 —— 典型"开发机特供功能"。

**做了什么**

| 零件 | 位置 |
|:---|:---|
| `inklink-voice.exe fetch-model <dictation\|meeting\|all>` | `voice/src/{net,models}.rs`：WinHTTP + Range 续传 + 写死字节数校验 |
| `inklink-voice.exe check-model` | 每档一行 `ready\|…` / `missing\|…`，同时认 `%LOCALAPPDATA%` 与安装目录 |
| 设置窗第 7 页「语音」 | `settings/src/main.rs`：两档状态 + 下载按钮 + 进度行（读 `model.status`） |
| 会议页「取消排期」 | `tools/meeting-schedule.ps1 -Cancel` + 按钮 |
| 安装包补全 | `installer/install.ps1` 装 voice.exe / meeting.exe / 五个脚本；`release.ps1` 只把 632 KB 的 VAD 打进包 |
| 缺 VAD 的退路 | `engine.rs`：`split_fixed` 定长 18 秒切段，跳过低于 −55 dBFS 的块 |

**几个不好绕的坑**

1. **服务器忽略 Range 回 200**：把新内容追加到旧 `.part` 后面会得到一个大小翻倍的坏模型
   （`python -m http.server` 就是这样）。代码里 200 + 已有分片 → 先删再下；416 → 丢弃重下。
2. **进度用的总长不能信服务器**：真机续传时 Content-Range 里抠出过比实际小一位的数，进度条
   会显示 900%+。现在显示一律用表里的字节数，只有不知道大小（VAD 除外）才用服务器给的。
3. **VAD 地址靠猜必错**：先猜的两个（SenseVoice 仓库根目录、`sherpa-onnx-vad-silero`）全 404，
   真地址是 `csukuangfj/vad/silero_vad.onnx`（1,807,522 字节）。`tools/verify-model-urls.py`
   就是为这类"看着应该存在"的 URL 写的。
4. **设置窗 STATIC 是灰底**：系统默认拿按钮灰当背景，白页面上一块块脏（输入页一直有，
   截图才发现）。`WM_CTLCOLORSTATIC` 返回白刷子解决。

**验证**（真网：断网六天后 2026-12-13 晚恢复）

- 七个模型 URL 逐个 Range 探针：全部存在、总长与表里一致
- 听写档真下 30,975,688 字节；VAD 1,807,522 字节 4.7s；下载中断后 `.part` 续传 md5 一致
- 设置窗内点「下载」：进度 31%→83%→「下载完成。」，按钮置灰/恢复，关窗下载继续
- 无 VAD 转写同一段 28.3 s 语音：定长 2 段 vs VAD 5 段，都是 107 字、内容一致
- 排期→取消：`Get-ScheduledTask` 从 Ready 到消失、`meeting.scheduled` 删除

**还没做**：全局热键（现在要点浮条麦克风才能说话上屏）；M5.3 语音整理；两档之外的档位。

## 十四、2.2.33 发出去一个坏包（2026-12-14 凌晨补记）

**现象**：v2.2.33 的 Release 是 CI 打的，`inklink-2.2.33.zip` 只有 15.78 MB，比本机打的
24.59 MB 小了一圈 —— 少的正好是 `sherpa-onnx-c-api.dll`（4.6 MB）+ `onnxruntime.dll`（17 MB）。

**根因（两层，第二层才是致命的）**：

1. 这两个 DLL 走 `.gitignore`、不在仓库里，只在开发机的 `voice\target\release\` 躺着；
   `release.ps1` 写的是「有就拷、没有就算了」，少了也不吭声。
2. **更致命的是引导 bug**：`release.ps1` 里连 `cargo build voice` 都被包在
   `if (Test-Path $voiceExe) { ... }` 里 —— 干净机器上 exe 本来就不存在，构建永远不执行，
   于是 `inklink-voice.exe` 压根没被生产过。`inklink-meeting.exe` 同理（「解析并入会」
   在发布包里一直是缺的）。

复现证据：清空本机 `voice\target\release` 后重跑 `release.ps1`，包就是 15.88 MB ——
和 CI 那个 15.78 MB 一个量级，缺的正是 voice.exe + 两个 DLL + VAD。

**修法**（2.2.34）：

1. 两个 DLL 放进 `voice\vendor\win-x64\` 并**纳入 git**（21 MB，附 README 说明为什么破例、
   许可、以及"换版本必须重新核对 ffi 结构体"）。这是唯一一处二进制入库。
2. `release.ps1` / `deploy-local.ps1` 优先从这里取；**一个都找不到就 throw**，不许出包。
3. 出包前加「载荷完整性检查」：DLL/引擎/设置窗/语音 exe/两个运行库缺一个就停。
4. `silero_vad.onnx` 本地没有时从 hf-mirror 取（632 KB），CI 上也能带上 VAD。
5. `tools/fetch-sherpa.ps1` 作为将来换版本的备用脚本，`-Version` 强制显式传（不敢给默认值：
   手上这份二进制里有 `1.12.15` 与 `1.12.30` 两种版本痕迹，没能最终确认 tag）。
6. **构建改成无条件执行**：voice 与 meeting 的 `cargo build` 从 `if (Test-Path exe)` 里搬出来，
   失败时把 cargo 日志尾巴打出来并中止；`silero_vad.onnx`（632 KB）也纳入仓库
   （`voice\vendor\silero_vad.onnx`），CI 不再需要联网取它。
7. 完整性清单加上 `inklink-meeting.exe` 与四个会议脚本。

**结果（2026-12-14 00:29）**：v2.2.34 的 CI 全绿并自动发版，
`inklink-2.2.34-setup.exe` 24.81 MB / `inklink-2.2.34.zip` 24.56 MB ——
和本机打的一致，语音 exe、两个运行库、VAD、会议 exe 都在包里。

**还没处理**：v2.2.33 那个坏包仍然挂在 Releases 上（本机没有 GitHub 写权限的 token，
删不掉也改不了资产）。它会让下载 2.2.33 的人语音功能加载失败 —— 下一步要么拿到 token
把它删/改，要么在 Release 说明里标一句「请用 2.2.34」。

## 十五、2.2.35：设置窗视觉重做（2026-12-14）

**起因**：用户发了张截图，一句话「这个设置页面有点简陋，不美观」。原来的窗口是顶部一排
BS_PUSHLIKE 页签 + 绝对坐标，系统宋体 9pt，STATIC 还带着按钮灰的底。

**做了什么**

| 零件 | 位置 |
|:---|:---|
| 设计令牌：色板 / 字阶 / GDI 绘制原语 / 对比度单测 | `settings/src/theme.rs`（新文件） |
| 左侧栏 + 卡片 + 排版游标 `Form` | `settings/src/main.rs` 的「界面」段 |
| 自绘按钮（含悬停子类化）、父窗口画输入框描边、焦点态 2px | 同上 `draw_owner_button` / `paint` |
| 视觉样式清单 | `installer/inklink-settings.exe.manifest`（新文件） |
| AI 供应商：下拉框 → 两个单选 | `ID_AI_PROVIDER_OLLAMA/OPENAI`，`read_form`/`fill_form`/`apply_ai_enabled` 同步改 |

**三个坑（都会表现成"控件凭空消失"）**

1. **没有 `WS_CLIPCHILDREN`**：父窗口铺白底会盖掉子控件。开视觉样式后子控件延迟绘制，
   症状是整窗文字与按钮同时不见。
2. **只 `InvalidateRect` 不 `RedrawWindow`**：各页在同一位置叠着各自控件（标题/说明/生效时机
   矩形完全重合），系统判定"没变"就跳过重画 → 文字随机消失、切回去又出现。
3. **输入框描边太淡**：第一版 `#D9D9E0`，白底 1.4:1，等于没画边。WCAG 1.4.11 要 3:1，
   改成 `#8A8A93`（3.24:1），并用单测钉住。

**顺手发现、但这次没动的**

- `on_rec_transcribe` 里"缺模型"的提示会被 Python 兜底结果覆盖，用户看不到那句。
- `WM_DESTROY` 没有任何清理：录音/听记/转写的子进程句柄关窗即丢，`Child` 的 drop 不杀进程。
  只有 `VOICE_CHILD` 留活是故意的。
- `checked()` 里的 `BM_GETCHECK as u32`、`child()` 的 8 个参数等历史 clippy 告警仍在。

**验收**：八页逐页截图；`cargo test` 15 项过；真机回归 AI 供应商单选存取
（openai → 点 Ollama → 保存 → 注册表 ollama → 点回 → 保存 → openai）。

**第二遍（同日，按独立评审改的）**：自绘按钮补键盘焦点环（原来 Tab 走一圈界面无变化，P0）；
输入框描边改成四条实心边并把色值加深到 `#74747E`（本机 125% DPI 会把 1px 线拉伸稀释，
`#8A8A93` 实测只剩 2.57:1）；字段标签统一 14px、用颜色分两级；「恢复默认」改成
「全部恢复默认」+ 确认框；接上 Enter 保存 / Esc 关窗。

**已知未做**：exe 仍未声明 DPI 感知，125%/150% 屏上整窗是被系统拉伸的（字略糊、1px 线被稀释）。
根治要给清单加 `dpiAware` 并把所有布局数字过一遍 `theme::dpi()` —— 那是独立一轮的活，
现在先靠"把颜色留足余量"兜住可读性。

**截图验证的坑（值得记）**：用 `PrintWindow` 抓这个窗口时，切页之后必须带
`RedrawWindow(RDW_INVALIDATE|RDW_ERASE|RDW_ALLCHILDREN|RDW_UPDATENOW)` 再抓，否则拿到的是
**切换前的父窗口表面** —— 表现成"卡片边框消失"这种假 bug，为此白查了一轮。
端到端排查的办法：先只在 `WM_PAINT` 里打日志，确认 `paint page=6` 真的跑过、`cards` 里也有
那一页的矩形；日志证明绘制正常，就说明问题在抓图链路。

## 十六、设置窗视觉交给下一手（2026-12-16）

用户看过 2.2.35 之后说「设置页面有点素，没有个性，没有 inklink 的元素，我让别人做」。
所以这一块**整块交出去**，交接文档：`docs/交接-设置窗视觉再设计.md`（品牌资产、硬规则、
代码地图、验证命令、坑都在里面）。

留给下一任的顺手工具：`tools/shot-settings.ps1`（一次截完八页、自动处理 RDW_UPDATENOW），
当前基线截图在 `docs/design/current/`。

**本轮没有动代码**，只加了交接材料与截图工具。
## 十七、设置窗冷蓝视觉修复（2026-12-16，未发版；部分代码在 14e4d36 误提交，见第十八节）
> ⚠️ **已被取代**：2026-12-21 第七轮把配色与布局整个重做（浅灰侧栏 + 纯白内容 + 一处橙），
> 本节的冷蓝色阶、层模型、`inklink-settings.ico` 变体都只留作过程记录，不要再照它做。见文首七节与第十九节。
需求 / 设计 / 任务在 `.kiro/specs/settings-cold-blue-visual-fix/`（bugfix.md / design.md / tasks.md）。
用户三项决定：深海蓝基底比品牌蓝更深、图标配色和放法随之改；内容区铺浅冰蓝面；保留朱雀仿宋页标题、
标题栏退回系统默认。评审时补充：图标字形用冰蓝，窗口图标（标题栏 / 任务栏 / Alt+Tab）同步换色。
**做了什么**：
- 色阶（`settings/src/theme.rs`）：深海 `#03163A`（侧栏、图标底板）→ 品牌 `#062657`（浅面上的主色）→
  冷蓝灰辅色 → 冰蓝 `#8FD3FF`（唯一强调色，只画在深色面上）→ 浅冰 `#EAF2FB`（内容区）→
  霜白 `#F6F9FD`（卡片）→ 纸白（只给输入框、次按钮）。`main.rs` 不再写颜色字面量。
- 层模型：`theme::Layer`（侧栏 / 内容区 / 卡片 / 输入框）。建控件时登记层，`WM_CTLCOLOR*` 按层返回刷子
  （OPAQUE + 字底同色），自绘按钮的抗锯齿圆角、墨滴都往所在层的底色上混 —— 浅色面上不再有白块白边。
- 设置窗图标变体 `installer/inklink-settings.ico`：`python tools\draw-logo.py --settings` 生成，深海蓝底 +
  冰蓝字形，九档原生渲染、直通 alpha（原版 `render()` 的边缘是预乘色，贴同色深底会出暗边）。
  原版四件与主 logo 字节不变。授权记录在 `docs/brand/logo-usage.md` 1.1e。部署清单四处已加
  （deploy-local / release 含 `$must` / install / diagnose）。缺文件时退回 `inklink.ico`，再退回系统默认。
- 删掉 DWM 标题栏改色（exe 不再导入 dwmapi）。
- 新原语：`aa_bordered_fill`（次按钮描边 + 面一次画完）、`round_box`（卡片）、`blit`（抗锯齿像素整块
  `SetDIBitsToDevice`，不再逐点 `SetPixelV`）。
- 测试 23 项（theme 15 / 主逻辑 5 / 语料 3）：组合表驱动的对比度闸门、冷蓝色阶、浅面无冰蓝、`layer_for`、
  `ring_mix`、图标候选顺序、读 ico 核对配色与边缘、标题栏不改色、业务代码无颜色字面量。
- 新工具 `tools/check-settings-shots.py`：截图像素检查（侧栏色、图标区、白块、层色岛、签缝、标题在）。
**验证**：八页截图 `docs/design/proposed/`，检查器 8/8；修复前截图 8/8 报 R1；保存后注册表与原值一致，
AI 供应商 ollama / openai 各写对一次后恢复；Tab 顺序（35 个停靠点）与修复前一致；clippy 8 条 = 基线；
三种图标回退（无 ico / 只有原版 / 空的变体）都能正常开窗。
**新坑（值得记）**：`PrintWindow(PW_RENDERFULLCONTENT)` 自己会触发一次重画，偶尔抓到画到一半的按钮
（有面没字，约 5%）。同一时刻用 `GetWindowDC` + `BitBlt` 抓屏上实际像素 64/64 都完整 —— 是抓图链路的问题，
不是界面问题。看到"某个按钮没字"先重截一次。
**没验证到的**：朱雀仿宋缺失时退回雅黑——本机这个会话里该字族在 exe 找不到字体文件时仍然可用
（截图与正常时逐像素相同），没法在本机造出"缺字体"；退回逻辑这一轮没改。悬停态只能靠真机鼠标看
（合成的 WM_MOUSEMOVE 会被 TrackMouseEvent 立刻判成离开），按下态已截图确认。
**待用户拍板**：是否提交（`theme.rs` / `main.rs` 里还有前两轮未提交的改动会一起进）；是否跑
`deploy-local.ps1 -NoBump`（会重建并重新注册输入法 DLL，本机注册的还是 2.2.33）与 `release.ps1`。

## 十八、工作区清理与交接状态（2026-12-16 清理，2026-12-20 补记）
> ⚠️ **2026-12-16 快照，数字已过期**：里面的 `+1252/−364`、23 项测试、部署 sha、检查器 8/8 都是冷蓝那一版的。
> 当前状态见第十九节；清理动作本身（删 `docs copy/`、logo-usage 归一 CRLF）仍然有效。

**工作区清理（2026-12-16）**：
- 删除垃圾副本 `docs copy/`（4.9 MB，65 文件）。
- `docs/brand/logo-usage.md` 从整文件 CRLF 归一为 LF：diff 从 564 行降到 20 行（真实改动 19+/1−，§1.1e 授权 + P3 例外）。
- 清理后工作区：10 个已改文件 +1252/−364；未跟踪交付物：`docs/design/proposed/`（八张截图）、
  `installer/inklink-settings.ico`、`tools/check-settings-shots.py`。`.kiro/specs/` 被 `.gitignore` 忽略，要入库需 `git add -f`。

**仓库状态（2026-12-20）**：
- `main` 领先 `origin/main`（`8e9822f`）1 个提交：`14e4d36`（信息写 `docs:`，但实际混入了代码：
  `settings/src/main.rs` +134、`settings/src/theme.rs` +123、`tools/shot-settings-win.cs` +3、
  `tools/shot-settings.ps1` +13；**未推送**）。推送前应拆成 `fix(settings)` + `docs` 或改提交信息。
- 暂存区为空（此前交接说的 `MM` 部分暂存已不在）。
- `VERSION` 仍为 `2.2.35`。
- 本机已部署是 10:24 的中间构建（`C:\Program Files\inklink\inklink-settings.exe`，sha256 `02b2a398…`）；
  最新构建 10:37（`settings/target/release/inklink-settings.exe`，sha256 `9b22dbf5…`）**未部署**。
  `inklink-settings.ico` 已在 09:20 部署。

**验证（2026-12-16 会话重跑）**：
- `settings`：`cargo test --release` → 23 项全过。
- 八页截图用最新构建重截到 `docs/design/proposed/`，`python tools\check-settings-shots.py docs\design\proposed`
  → 8/8 通过；并逐张目视确认无半绘制。

**截图新坑（重要）**：
- 直接从 `settings/target/release/` 跑 exe 截不到图：同目录的 `.manifest` 未生效 → 退化成 comctl32 v5
  经典复选框（白底黑勾），检查器 R3 报 4/8 失败（位置 `(270,118)` / `(270,238)`）。
- 设置窗还按 `exe_dir()` 找 `inklink-voice.exe`、`inklink-settings.ico` / `inklink.ico`；临时目录缺这些会显示
  "找不到 inklink-voice.exe" 或 R2 图标冰蓝像素为 0。
- 正确做法：把最新 exe + `installer/inklink-settings.exe.manifest` + `installer/inklink-settings.ico` +
  `installer/inklink.ico` + 已部署的 `inklink-voice.exe` 拷到干净临时目录，
  `shot-settings.ps1 -Exe <临时目录>\inklink-settings.exe`。
- `PrintWindow` 仍会偶发半绘制（整块卡片边框 / 书写背景漏掉）；检查器颜色规则抓不到这种漏画，
  必须目视或用已知好图做像素对比，重截到画面完整为止。

**等用户拍板**：处理 `14e4d36`（拆提交 / 改名）→ 按清单 `git add` 提交（是否带上 `docs/design/proposed/`
八张图待定）→ `deploy-local.ps1 -NoBump` → `Set-InklinkVersion '2.2.36'` → 提交 → tag `v2.2.36` → 推送等 CI。

## 十九、第七轮定稿与 2.2.36（2026-12-21）

第七轮（文首第一节）定稿后的实际状态，取代第十七、十八节里所有过期数字。

**设计定稿**：侧栏 / 标题栏 / 设置行块 `#F3F5F8`，内容区纯白；文字 `#1F2329` / `#5B6169` / `#6A717B`；
唯一彩色是橙（图形 `#F26B1D`、文字 `#C2410C`）；控件边中性灰 `#6A6A6A`；`theme::toggle` 36×20 胶囊开关；
单选选中 = 橙实心圆 + 白勾；`SIDEBAR_W` 180；卡片圆角 10；选中导航 = 白块 + 品牌蓝 `#062657` 粗体（墨滴已删）；
logo 保持品牌蓝底板 + 白字（`工具 draw-logo.py` 的 `SETTINGS_PLATE` / `SETTINGS_INK` 已恢复）。

**代码**：`settings/src/theme.rs`、`settings/src/main.rs` 两个文件承担全部视觉改动；本次没有动 `tsf/`、`rime-server/`、
`voice/` 一行 —— 所以发版不需要重建 DLL，`deploy-local.ps1` 也不是必须的，部署设置窗只需要替换
`inklink-settings.exe` + `inklink-settings.ico`。

**测试**：`settings` `cargo test --release` → **25 passed**（13 项新增/改写：toggle 几何、圆角抗锯齿、
`底色不带色相_只有橙一处彩色`、`亮橙只当图形用`、`色板全是暖调`、选中导航去墨滴等）。

**截图与检查器**：八页截图 `docs/design/proposed/`（12-21 00:51 那版）逐张目视无半绘制；
`tools/check-settings-shots.py` 已按第七轮重写（R1 侧栏 `#F3F5F8` / R2 品牌蓝图标底板 / R3 内容区白占比 /
R4 内容区灰块 / R5 橙 / R6 无冷蓝残留），`docs/design/proposed` → **8/8 通过**，
拿冷蓝旧图 `docs/design/baseline2` 跑 → **0/8 失败**（反向有效）。

**部署**：`C:\Program Files\inklink\inklink-settings.exe` 已换成 12-21 00:51 构建（413,184 B，sha256 `73aeb1fb…`），
旧版备份为 `inklink-settings.exe.prev-2.2.35`；`inklink-settings.ico` 同步更新。用户已当场目视过新样式。

**设计上还没做的**（要动八页结构，留到下一版）：每行独立成条 + 4px 白缝（现在只有 1px 白线）、分组小标题、侧栏图标。

**发版**：`VERSION` 2.2.35 → 2.2.36，tag `v2.2.36`，推送后由 CI 出 setup/zip。
## 二十、新系统恢复（2026-12-23）

电脑故障重装后，从旧系统盘找回运行环境：

- `.ssh` / `.gitconfig` / `.cargo` / `.rustup` 复制回 `C:\Users\Administrator\`；
  `D:\inklink-engine` → `C:\inklink-engine`；`D:\Users\Administrator\AppData\Local\inklink`
  （模型 + `corpus.tsv` / `user-words.tsv` / `phrase-pairs.tsv`）→ C 盘同名位置；
  `D:\Program Files\inklink`（2.2.38 全套）覆盖到 `C:\Program Files\inklink`。
- 本机先跑了本地 `dist\inklink-2.2.37-setup.exe`，随后用 2.2.38 文件与注册表覆盖；
  `HKLM\SOFTWARE\inklink\EnginePath` 指向 `C:\inklink-engine\rime-server.exe`，COM 64/32 位与
  `DisplayVersion` 均已指向 2.2.38。
- **安装脚本坑**：干净系统上只写 LanguageProfile 的 `(default)` 时，`Set-WinUserLanguageList`
  会静默丢掉 inklink TIP（Win+Space 看不到）。旧系统注册表里还有具名 `Description` 值。
  `installer/install.ps1` 已补写 `Description`（同时保留 `(default)`），并提醒：脚本必须保存为
  UTF-8 with BOM，否则 PowerShell 5.1 按 GBK 读会乱码。
- 恢复验证：`Get-WinUserLanguageList` 已含 inklink TIP；设置窗可启动；
  `inklink-engine` 探针 `nihao` → 67 个候选；HKCU Run 的 `inklink-engine` 指向 `inklink-warm.exe`。
