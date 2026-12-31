# 实施计划：M0（能打字）

## 当前功能：原文编辑与滚动（2026-11-11）

- ✅ 点击原文预览或粘贴后打开原生多行编辑窗口，支持换行、滚动和修改。
- ✅ 应用后同步 AI 原文，取消不应用；空文本/超限文本提示并保留编辑内容。
- ✅ Rust lib 回归通过；待新 DLL 真机验证编辑、滚动与应用后的 AI 请求。

## 当前修复：AI 面板长文本边界（2026-11-11）

- ✅ 原文/结果混排统一按传入 RECT 裁剪，恢复 GDI DC 状态。
- ✅ CRLF/LF 换行处理，超出文本框高度停止绘制。
- ✅ 现有 GDI 绘制测试增加长文框外像素不变断言，全套 Rust lib 测试通过。
- 待本机换载新 DLL 后实测：粘贴多段长文，原文框外按钮/状态栏不被文字覆盖。


> 依据 `PRODUCT.md` 与 `docs/architecture.md`。一次只做一步，每步都有可观察的验收信号。
> 状态：⬜ 未开始 ｜ 🟡 进行中 ｜ ✅ 已完成 ｜ ⛔ 阻塞

## 步骤总览

| # | 步骤 | 依赖 | 验收信号 | 状态 |
|:   |:   |:   |:   |:   |
| 0 | 仓库骨架与构建链 | — | `cargo tauri dev` 开出空窗口，clippy 零告警 | ✅ |
| 1 | 词库格式与加载器 | 0 | 6 万条加载 < 200ms，前缀查询 < 1ms（单测） | ✅ |
| 2 | 词库转换工具（rime ice → TSV） | 1 | 转换条数一致、抽样拼音一致、输出可重复 | ✅ |
| 3 | 拼音切分与模糊音 | 1 | 30 组标注样例全绿 | ✅ |
| 4 | 召回与排序 | 2,3 | 15 个真实查询 Top1 合理，查询 < 50ms | ✅ |
| 5 | 面板 UI + 热键 | 0 | 热键 → 面板可见 < 150ms，能输入出候选 | ✅ |
| 6 | 上屏 | 4,5 | 记事本通过，浏览器/VSCode 待人工 | ✅ |
| 7 | M0 验收 | 全部 | 对照 `PRODUCT.md` 成功标准逐条核对 | ⬜ |

   

## 步骤 0：仓库骨架与构建链

**目标**：有一块能跑、能测、能 lint 的地基，后面每一步都在上面长。

**做什么**：
  初始化 git 仓库，`.gitignore` 覆盖 `data/`、`app/target/`、`app/node_modules/`、`.venv/`、`tmp/`
  用 `npm create tauri app`（Svelte + TypeScript 模板）生成 `app/`
  删掉模板自带的示例页面，换成一个空白面板窗口（无边框、透明、置顶、不占任务栏）
  在 `app/src tauri/src` 里建 `engine/`、`platform/` 模块目录

> 说明：窗口默认隐藏要配合全局热键才有意义，那属于步骤 5。步骤 0 先让窗口可见，用 Esc 隐藏，作为构建链的可见证据。

**验收**：
  [x] 应用能启动并显示 `inklink` 窗口（`target\debug\inklink.exe`，title=inklink）
  [x] `cargo test`、`cargo clippy   all targets     D warnings`、`cargo fmt   check` 全绿
  [x] `svelte check` 0 error 0 warning；`npm run build` 产出 `../build`
  [x] `git status` 干净，`data/`、`target/`、`node_modules/` 未被跟踪
  [x] 附带：`tauri build   debug` 能出 MSI 与 NSIS 安装包

**测试接缝**：无（本步不写业务测试）

**可能踩的坑**：国内拉 crates 慢（配镜像）；WebView2 缺失导致白屏；Tauri 2 与 Node 24 的模板版本要匹配。

**实际操作中踩到的坑（已写进 AGENTS.md）**：
1. 本机 Program Files 下有 GNU 版 rustc 1.98，盖住 rustup 的 MSVC 版 → `dlltool.exe not found`。修法：把 `%USERPROFILE%\.cargo\bin` 放到 PATH 最前。
2. MSVC 工具链缺 `clippy` / `rustfmt` 组件 → `rustup component add clippy rustfmt`。
3. 本 DSH 会话是提权进程，WebView2 沙箱起不来 → `os error 5`。修法：验证时设 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=  no sandbox`（用户正常双击不受影响）。
4. `main.rs` 里写的是模板的 `app_lib::run()`，改 crate 名后要同步改成 `inklink_lib::run()`。

   

## 步骤 1：词库格式与加载器

**目标**：引擎能在一份 TSV 词库上做毫秒级前缀查询。

**做什么**：
  定义词库格式：`词 \t 拼音(空格分音节) \t 词频`，UTF 8 无 BOM；同目录 `manifest.json` 记名称、版本、条数、许可、来源
  加载器：一次性读入，构建「无空格拼音 → 词条 id 列表」前缀表 + 词条数组
  错误处理：文件缺失 / 格式错行 → 返回可读错误，提示重建词库，**不 panic**

**验收**：
  [x] 单测：加载 6 万条合成词库 < 200ms（release 实测 **153ms**，debug 164ms）
  [x] 单测：前缀查询 10 万次 < 100ms（release 实测 **76ms**，约 0.76µs/次）
  [x] 单测：缺文件返回 `Err`，坏行被跳过并计数（6 个单测全绿）

**测试接缝**：`Lexicon::load(path)  > Result<Lexicon, LexError>`、`Lexicon::lookup(code_prefix)  > impl Iterator<Item=&Entry>`

**可能踩的坑**：拼音含 `ü` 与 `v` 的归一化；空格分隔导致的索引键不一致；大文件读取时的内存峰值。

**实现备注**：
  `manifest.json` 挪到步骤 2 与资源包一起做，本步只做 TSV 与索引。
  加载 153ms 里大头是 6 万次 `BTreeMap<String, Vec<u32>>` 插入；启动时一次性完成，不进按键路径，暂不优化。若将来词库涨到 30 万条，再换「排序数组 + 二分」。
  ⚠️ 教训：**不要用 PowerShell 的 `Set Content` 改源码**（PS 5.1 默认 GBK 读写会毁掉 UTF 8 中文），一律用编辑工具。

   

## 步骤 2：luna_pinyin → TSV 转换工具

**目标**：能把外部词库转成我们的格式，且转换可复现。

> **数据源已变更**：原计划用 Rime `luna_pinyin`，实测后不可用（词表是字表 + 繁体语料，见 `docs/adr/0004`）。
> 现改用 **rime ice**（GPL 3.0），项目协议随之定为 GPL 3.0。

**做什么**：
  `tools/build_base_lexicon.py`：解析 `8105.dict.yaml`（通用规范汉字表）与 `base.dict.yaml`（大词库），
  按权重阈值裁剪、按 `(词, 拼音)` 去重、全序排序后输出 `data/base.tsv` + `data/manifest.json`
  阈值可调（默认 10000）；不做语义清洗（那是 M2 的事）

**验收**：
  [x] 输出条数 == 通过阈值的条目数（3,605 + 76,829 = **80,434**）
  [x] 抽样词与拼音与源文件一致（抽查「的 / 项目 / 中国 / 人民」均正确）
  [x] 同输入连跑两次，`base.tsv` 与 `manifest.json` 逐字节一致（SHA 256 相同）
  [x] Rust 加载器能直接吃这份文件：`cargo run   example lexicon_check` → 80,434 条，0 坏行

**测试接缝**：`parse_dict(path)  > Vec<(词, 拼音, 权重)>`（纯函数，用小样例字符串测）

**可能踩的坑**：yaml 表体起始标记 `...`；权重列非数字；`data/` 被 gitignore 后忘记生成。

**实现备注**：
  实测加载 80,434 条：debug 283ms / release 约 150ms（一次性启动成本，不在按键路径）。
  查询耗时 4–75µs（`de` 命中 263 条最慢），远低于 50ms 预算。
  数据里存在"置顶梗词"（如 `江泽民` 权重 19,260,817），属上游有意为之；排序层用 `log(1+w)` 即可抑制，
  另由 M1 的使用反馈覆盖个人偏好。

   

## 步骤 3：拼音切分与模糊音

**目标**：把用户敲的字母串正确切成音节，并支持容错。

**做什么**：
  最大匹配切分，声母表 + 韵母表内置
  模糊音规则（可配置）：zh/z、ch/c、sh/s、n/l、in/ing、an/ang、en/eng
  简拼识别：连续首字母组合
  `ü` 归一化：`v` / `lv` / `nv` → `lü` / `nü`

**验收**：
  [x] 标注样例全绿（6 组单测 / 12 个断言，覆盖 `xi'an`、`zhongguo`、`lvxing`、`LVXING`、`xmch`）
  [x] 无法切分时返回 `None`，不 panic

**测试接缝**：`decode(input: &str)  > Option<Vec<String>>`、`fuzzy_variants(&str)  > Vec<String>`、`is_abbreviation(&str)  > bool`

**可能踩的坑**：零声母（a/o/e 开头）；`er` 与儿化；歧义切分（`xian` = xi'an 还是 xian）。

**实现备注（红线测试抓到的两个真 bug）**：
1. `fuzzy_variants` 无限增长：`sh` → `shh` → `shhh`…… 原因是「sh→s」的反向规则对 `s` 前缀无条件生效；
   改成 `if 以双字母开头 { 换成单字母 } else if 以单字母开头 { 换成双字母 }`。
2. `xi'an` 被切成 `xian`：撇号原来被当垃圾字符删掉，改成**保留为音节边界**。
3. 音节表不是手写的：从 rime ice 词表的拼音列反推出 402 个合法音节（避免漏/错）。
4. 单测跑挂过一次，原因是上面的无限循环——`cargo test` 因此挂死 60 秒以上；
   以后跑 `cargo test` 一律加超时保护。

   

## 步骤 4：召回与排序

**目标**：给定拼音串，返回一个"像输入法"的候选列表。

**做什么**：
  召回：全拼前缀 + 简拼 + 模糊音变体，合并去重
  打分（线性、可解释）：`log(1+词频)` + 个人权重 + 完整度惩罚（简拼/模糊音命中降权）+ 词长惩罚
  排序稳定：同分按词频、再按词典序，保证确定性

**验收**：
  [x] 单测 6 个全绿；15 个真实查询人工核对，Top 1 全部合理（15/15）
  [x] 同一输入多次调用结果完全一致（单测覆盖）
  [x] 单次查询 < 50ms（实测 **平均 62µs，最慢 233µs**，8 万词库；建索引 90ms 只在启动做一次）

**测试接缝**：`Ranker::candidates(input: &str, limit: usize)  > Vec<Candidate>`

**可能踩的坑**：过度调参导致"看起来聪明但不稳定"；同音词过多时的分页。

**决策（用户 2026 10 21 拍板）**：M0 **不做跨词组合**，只做整词（全拼/前缀/简拼/模糊音）。
跨词组合排到 **4b**，且必须与语言模型（n gram）一起做——原型证明没有 LM 的组合搜索会输出
「有很好在」这类高频单字串（`yhhz` 得分 27.7 > 银行行长 23.9）。
个人短语别名（C 方案）不做，用户计划在 AI 层用权重解决。

**实测结果**（release，`examples/preview_rank.rs`）：

| 输入 | Top 1 | 说明 |
|:   |:   |:   |
| nihao / xiangmu / zhongguo / women / yinhang / beijing / chifan | 你好 / 项目 / 中国 / 我们 / 银行 / 北京 / 吃饭 | 整词命中 |
| shijian / shanghai | 时间 / 上海 | 同分区间，靠词频决出；🟡 脆弱 |
| zhonggu | 中国 → 中国人 → 中国共产党 | 前缀补全 |
| zgrm / bjdx / xwlb | 中国人民 / 北京大学 / 新闻联播 | 简拼命中 |
| yhhz | 友好合作 | 简拼整词命中（词库原有），**不是**银行行长——设计边界 |
| yinhanghangzhang | 无候选 | 跨词组合未做（4b） |

**边界与已知噪声**：
  模糊音会把 `nihao` 带出「利好/理好」，`chifan` 带出「此番/此方法」——已降权，排在后位；
  若觉得吵，可在 M1 按用户反馈开关。
  `shijian` 的三个候选分差 <0.02，稍有扰动就换位；M1 的上下文特征要解决这个。
  前缀候选（项目管理/项目经理）排在前列属于期望行为，真人输入法也这样。

**步骤 4 开工前的实测基线**（`examples/preview_rank.rs`，2026 10 21）：

| 输入 | 当前 Top 1 | 前二差距 | 判断 |
|:   |:   |:   |:   |
| nihao / xiangmu / zhongguo / women / gongzuo / zhege / yinhang / chifan / renmin | 你好 / 项目 / 中国 / 我们 / 工作 / 这个 / 银行 / 吃饭 / 人民 | 巨大 | ✅ |
| shijian | 时间(504677) vs 事件(500566) | **0.8%** | 🟡 险胜 |
| shanghai | 上海(502185) vs 伤害(500317) | **0.4%** | 🟡 险胜 |
| shi / yi / ji | 是 / 一 / 级（46–58 个同音候选） | 大 | ✅ |
| zhonggu（前缀） | 中国 → 中国人 → 中国共产党 | — | ✅ 前缀可用 |
| **xiangmudaohaochitu** | **无候选** | — | ❌ 个人词，M2 才补 |
| **yinhanghangzhang** | **无候选** | — | ❌ **缺多词组合**，见下 |
| **zgrm（简拼）** | 未实现 | — | ❌ 本步要做 |

两条结论：
1. **纯权重排序已经"像那么回事"**，但很多同频词差距 <1%，说明上游权重被归一化过（大量 500000 附近的值）。
   排序不能只靠权重，必须引入完整度/词长等特征把差距拉开。
2. **缺"多词组合"**：真人打 `yinhanghangzhang` 期望「银行行长」，但我们只做整词匹配。
   这是真输入法与"词表查询器"的分水岭，实现要 beam search 或分级切分，工作量不小。

> ⚠️ **待用户决定**：多词组合是否进 M0。进，则步骤 4 拆成 4a（整词/前缀/简拼/模糊音）与 4b（多词组合）。

   

## 步骤 5：面板 UI + 热键

**目标**：按下热键，面板出现在光标附近，能输入、能选词。

**做什么**：
  全局热键注册（`tauri plugin global shortcut`），默认 `Ctrl+\``
  窗口：无边框、置顶、`skip_taskbar`、显示时不抢焦点（抢了就记录并在关闭时归还）
  候选列表：键盘导航（↑↓ / 数字键 / Tab）、Esc 关闭、点击选择

**验收**：
  [x] 热键 `Ctrl+\`` / `Alt+\`` / `Ctrl+Shift+\`` 三个组合都注册成功，按下后**面板出现在屏幕中央**
  [x] 启动即在屏幕外，不打扰；不占任务栏、无边框、置顶
  [x] 输入 `xiangmu` 出候选，按词频排序（想 / 向 / 先 / 相 / 像 / 现 / 显 / 象 / 线 等，实测截图）
  [x] **用户实机确认可用**：唤出 → 打字 → 退格 → Esc → 再唤出，全程不崩
  [x] 系统输入法不再抢按键（改用不可编辑元素接收按键）
  [x] 全量门禁：18 个单测、clippy ` D warnings`、`cargo fmt   check`、`svelte check` 0 error 0 warning

**测试接缝**：UI 不做自动化测试，按上面清单手测

**可能踩的坑**：Tauri 窗口 show 时抢焦点；多显示器 DPI；热键与其他软件冲突。

**这一步踩到的六个真坑（都已解决，写下来免得重踩）**：

1. **工作区目录会让窗口创建失败**：exe 放在 `C:\dsh\work\...` 下运行时，
   `CreateWindowEx` 返回 `拒绝访问 (os error 5)`；**把同一个 exe 拷到桌面就能跑**。
   判断是工作区的 ACL 影响。开发期一律把 exe 拷到别处验证，发布时装到 `Program Files`。
2. **`hide()` 之后 `show()` 不回来**：Tauri 报 `Ok`、`is_visible()` 也是 `true`，
   但窗口再也不出现。改成**把窗口挪到 `( 30000, 30000)`**，唤出时挪回屏幕中央。
3. **系统输入法会抢走按键**：面板里敲 `xiangmu`，搜狗先弹它自己的候选框。
4. **用 `ImmAssociateContext` 摘 IME 会导致闪退**：摘除后打字正常，但**一按退格就 `0xc0000409`**
   （fast fail，无日志）。最终方案是**不用 `<input>`**：换成 `<div tabindex=0>` + 自己处理 `keydown`，
   没有可编辑元素，输入法天然不介入。`platform::disable_ime` 保留但不再调用。
5. **前端直接 `win.hide()` 会让 Rust 的可见标记失同步**：下次热键被当成"该隐藏"，
   表现为热键失灵。改成统一走 `hide_panel` 命令。
6. **前端抢先查询**：词库在后台线程加载（300–600ms），前端一挂载就查，拿到空结果。
   加 `lexicon ready` 事件，就绪后重查。

> 另注：前端实测一次查询往返约 **9ms**（IPC + JS），引擎本身 62µs。9ms 仍在 50ms 预算内，
> 但如果以后觉得"按键到候选"不够跟手，优先查这条链路，而不是引擎。

**更正**：日志里的旧结论（下述）已被上面第 1 条解释——不是 WebView2 坏了：

启动即在 `tauri::app.rs:1444` panic，错误在两次运行间摇摆：

```
Failed to setup app: WebView2 error: HRESULT(0x8000FFFF) 灾难性故障
Failed to setup app: 拒绝访问。(os error 5)
```

已排除的假设（逐一实测）：
1. `visible: false` 创建窗口 → 失败（改回可见仍失败）
2. `transparent: true` → 关闭透明仍失败
3. 全局热键插件 → 整块摘掉仍失败
4. WebView2 用户数据目录损坏 → 清空重建仍失败
5. 锁屏/桌面不可访问 → `OpenInputDesktop` 正常，无 LogonUI
6. 词库加载阻塞主线程 → 挪到后台线程仍失败

结论：**步骤 0 时同一个 exe 曾成功起窗口**（title=inklink），之后环境状态变化导致 WebView2 无法初始化。

> **更正（2026 10 21 晚）**：上面的判断是错的。真正的分界线是 **exe 所在目录**：
> 同一份二进制放在 `C:\dsh\work\...` 下必然失败，拷到桌面就正常。与提权、WebView2 版本无关。
> 已在 HANDOFF「已知问题」里改成这条。

   

## 步骤 6：上屏

**目标**：选中的词真正进入目标应用。

**做什么**：
  通道一：`SendInput` + `KEYEVENTF_UNICODE` 直接发字符
  通道二（回退）：写入剪贴板 → 发送 `Ctrl+V`
  唤起面板前记住前台窗口句柄；上屏前先藏面板、再把焦点还回去

**验收**：
  [x] **记事本实测通过**：唤出面板 → 输入 `xiangmu` → 回车 → 「项目」写进记事本（截图验证）
  [x] 上屏后焦点回到原应用（`GetForegroundWindow` 校验为记事本）
  [x] 通道一失败会自动走通道二（`SendInput` 返回不足时）
  [ ] 待人工：WPS / 浏览器 / VSCode 三处
  [ ] 剪贴板兜底**不恢复原内容**（M0 简化，见下）

**测试接缝**：`commit_text(text)  > Result<(), String>`（用真实窗口手测，不写单测）

**可能踩的坑**：UWP / 管理员权限窗口拒绝输入；某些应用需要 `WM_CHAR`；剪贴板被占用。

**实现备注**：
  顺序必须是「藏面板 → `focus_window` → 睡 40ms → `SendInput`」，否则字符会打进自己的窗口。
  `SetForegroundWindow` 在跨进程时会被系统拒绝，用 `AttachThreadInput` 临时共享输入队列绕开。
  剪贴板改用 `tauri plugin clipboard manager`：手写 `GlobalAlloc` + `SetClipboardData` 的 FFI 反复类型不匹配，
  不值得继续纠缠；顺带记下——**能抄不写**在这里是省时间的。
  已知简化：走剪贴板兜底时会覆盖用户原有剪贴板内容，M1 再补「保存/恢复」。

   

## 步骤 7：M0 验收

**目标**：证明"能打字"这件事成立。

**做什么**：
  对照 `PRODUCT.md` 成功标准逐条核对（性能、可用、不崩）
  记录实测数据到 `HANDOFF.md`
  由**用户**拍板是否进入 M1

**验收**：
  [ ] 面板唤起延迟实测值记录在案
  [ ] 候选刷新延迟实测值记录在案
  [ ] 连续使用 30 分钟无崩溃、无卡顿
  [ ] 用户确认「这个能当日常输入用」

   

## 待确认的接缝

按纪律，未经确认的接缝不写测试。以上四处在开工前需用户点头：
1. `Lexicon::load` / `lookup`
2. `parse_luna`
3. `decode`
4. `rank`

其余（UI、上屏）以手测清单为准。

   

## 步骤 6b：不抢焦点 + 键盘钩子（ADR 0005）

**为什么加这一步**：步骤 6 上屏能用，但实机暴露三个连带问题——面板抢焦点导致目标应用光标消失、
数字键打不出来、打一个词要重按一次热键。三者同源：外挂程序靠抢焦点才能拿按键。

**做了什么**：
  面板窗口加 `WS_EX_NOACTIVATE`，唤出时不夺焦点
  `WH_KEYBOARD_LL` 低级键盘钩子采集按键，命中白名单键才吞掉
  钩子回调只做「原子读 → 判断 → 入队」，不做任何其它工作（ADR 0005 硬约束）
  忽略注入事件（否则自己上屏的字符会被吞），并用 `COMMITTING` 标志二次保险
  带 Ctrl/Alt/Win 的组合键一律放行，避免吃掉热键

**验收**：
  [x] 唤出面板后前台仍是目标应用（`GetForegroundWindow` 校验）
  [x] 面板收到按键（候选正常出现），目标应用**不再收到**这些字母
  [x] 连续输入两个词并分别上屏，记事本内容正确（UI Automation 校验）
  [x] 钩子安装失败会打印错误并可降级（未实现自动降级，M1 补）
  [ ] 待人工：真实键盘体验（模拟按键会被判定为注入事件，测不了这条）

**测试专用开关**：`INKLINK_TEST_INJECTED=1` 让钩子接受注入事件，仅用于自动化验证 UI 链路。
正常使用必须不设这个变量。

   

## 阶段 T5 待办（librime 接入之后）

> 当前状态：TSF 输入法 + librime 引擎已在用户本机日常使用。
> 自研 Ranker 已退役（代码保留在 `app/src tauri/src/engine/`，未删）。

### T5a 用户词库学习 —— ✅ 2026 10 27 已实现（M1）

**背景**：librime 自带用户词库（`rime\user\luna_pinyin.userdb`），但实测这个版本学不到东西：

| 尝试 | 结果 |
|:   |:   |
| `RimeSelectCandidate(session, index)` | 返回成功，`RimeGetCommit` 拿不到 commit |
| `RimeSelectCandidateOnCurrentPage(session, slot)` | 同上 |
| 模拟数字键 `RimeSimulateKeySequence("5")` | 同上 |
| 恢复 `RimeGetContext` 刷新菜单后再选 | 同上 |

**结论**：不依赖 librime 的学习，自建记忆层（`code  > 词  > 次数`）。**已按下面三步做完。**

**教训（仍然适用）**：曾一次性把「记录 + 落盘 + 排序提升」全加上，结果**查询路径崩溃**
（原因未定位，崩溃在 `query()` 内部，连 `q=...` 日志都没写出来）。这次严格分三步、每步都验证。

#### 实现（2026 10 27，`rime server/rime server.cc`）

| # | 步骤 | 验证方式 |
|:   |:   |:   |
| 1 | 记录到内存 `g_user` + 日志 `learn key=... word=... count=...` | 连续查询不崩 |
| 2 | 落盘 `%LOCALAPPDATA%\inklink\user words.tsv`（写 `.tmp` → `MoveFileExA` 原子替换） | 杀进程重启后仍生效 |
| 3 | `query()` 返回前 `apply_user_boost()` 按次数 `std::stable_sort` | 选一次「橡木」→ 下次 `xiangmu` 首选变「橡木」 |

**协议 v3**（比原计划的 v2 多两个字段，理由写在下面）：

```
type=2 选词： [u8 2][u32 index][u32 code_len][code utf8][u16 word_len][word utf8]
```

原计划只发 `index`，靠引擎记住"上次查询的码"——多应用并发（微信 + VSCode 同时打字）时会串，
而且下标脱离"当时查的是什么"没有意义。现在 DLL 把 `code` 和选中的 `word` 一起发过去。

**兼容性的教训（2026 10 27，微信被系统杀掉那次）**：原来的兼容分支写成"`read_exact` 失败就打
`select %u (no code: old protocol)`，照常回响应"。但 `ReadFile` 在对方没数据时**不失败、只阻塞**，
所以还在跑旧 DLL 的进程（只发 5 字节就去等响应）会让两边互等 —— 应用 UI 线程永久挂起，
Windows 判定"未响应"直接关闭（`Application Hang`，Event 1002）。71 秒后才轮到兼容分支，
因为那时客户端被杀了、管道断开。
现在引擎读可选字段前先 `wait_readable()`（`PeekNamedPipe` 轮询 100ms），没有后续字节立刻走兼容路径；
DLL 侧所有管道读也改成带超时的 `read_exact_timeout()`（`QUERY_TIMEOUT_MS = 150`、`SELECT_TIMEOUT_MS = 100`）。
回归探针：`tools\probe legacy select.ps1`。

**学到哪个码**：由**选中字数**决定，不是整串。`learn_key(raw_code, word)` 用贪心音节切分
（与 `tsf/src/pinyin.rs` 同规则）取前 N 个音节：

| 输入 | 选中 | 记到哪个码 |
|:   |:   |:   |
| `pikeqiu` | 皮 | `pi` |
| `pikeqiu` | 皮克 | `pike` |
| `xiangmu` | 项目 | `xiangmu` |
| `github`（切不动） | — | 整串 |

这条让「分段上屏」和「学习」对得上：用户选完「皮」继续选「克」，第二次打 `pike` 就能先看到「皮克」。

**其它规则**：
  打英文不算：`word == strip_separators(code)` 时跳过（否则选英文候选会污染词库）。
  计数上限 999；串数上限 `USER_MAX_CODES = 4000`，超了先丢"最高次数≤1"的（用过一次就再没选过的）。
  `std::mutex g_user_mutex`：每连接一线程，学习与查询并发。
  存储位置**不能**在 `C:\inklink engine\`（普通用户无写权限），也不混进 rime 的 `user_dir`。
  `rime server.exe   selftest`：32 项纯 ASCII 断言（`utf8_char_count` / `strip_separators` /
  `normalize_boundaries` / `split_lengths` / `learn_key` / `should_learn` / `boost_score`），
  不初始化 librime、不碰管道。

**还没做的**：跨设备权重没有区分。"选错了想撤销"、"整句上屏也学习"、"跨应用权重区分"都已补上，见下面三节。

#### 跨应用权重区分（2026 10 28 补，M1 续）

**要解决的问题**：所有应用共用一套词库，微信里养出来的习惯会污染写代码的候选。
同一个拼音在不同地方想打的词不一样 —— 聊天里 `xiangmu` 常选「想你」，工位上常选「项目」。

| 层 | 做法 |
|:   |:   |
| 应用标识 | DLL 用 `GetModuleFileNameW(null)` 取宿主 exe 名，去 `.exe`、转小写（`weixin`/`code`/`notepad`），`OnceLock` 缓存；取不到就是空串（未知应用） |
| 协议 v5 | type 1/2/3 三种报文末尾**追加可选** `[u16 app_len][app]`。引擎先 `wait_readable(p, 100)` 探测，没有就当空串 —— 老 DLL 一个字节都不用改，也不会挂（复用 1.0.1 那次死锁的教训） |
| 存储 | `UserWord { total, apps }`，`apps` 是 `应用名  > 次数`。文件每条 `码\t词\t次数\t应用名`，**每个 (码,词,应用) 一行**；`total` 不单独存，读盘时求和（少一个字段少一处不一致）。老的三列文件当成"未知应用"读进来 |
| 排序分 | `boost_score(w, app) = w.total + w.apps[app] * 2`：当前应用里的次数算**双倍** |
| 撤回 | `unlearn` 先扣当前应用；当前应用没记过就扣次数最多的那个（在 A 学、在 B 删也能减回去） |

**为什么是"双倍"而不是"只看本应用"**：只看本应用等于新应用里词库全关（一次都没选过）；
只看全局又退回所有应用混在一起。双倍是个能解释、能单测的经验值 —— 同等次数下本应用的词一定赢，
但别的应用里反复用过的词仍能靠全局次数压过刚用一次的。

`  review dict` 现在会打印分应用明细（`xiangmu  > 橡木  x2  {weixin:1,code:1}`）。

**实测**（管道带 app 参数）：`code` 里选「项目」、`weixin` 里选「橡木」之后 →
`code` 查 `项目|橡木|…`，`weixin` 查 `橡木|项目|…`，同一份词库两个应用各排各的。

#### 整句学习（2026 10 28 补，M1 续）

**要解决的问题**：逐词学习只能记住"这个词选过"，记不住"这句话我习惯这么打"。
打 `jintiantianqi` 分段选「今天」+「天气」，学到的只有 `jintian→今天`、`tianqi→天气`；
整句 `jintiantianqi→今天天气` 反而没记录，下次打同样的全拼，整句候选顶不上来。

| 层 | 做法 |
|:   |:   |
| DLL 侧 | `SentenceAcc { code, text, picks }`：第一次选词时记下**当时完整的拼音串**，之后每次选择把词拼到 `text`、`picks += 1`；这一串拼音打完（`EditAction::Commit`）就上报整句 |
| 上报门槛 | `should_report_sentence(picks, chars)` = `picks >= 2 && chars >= 4`。只选一次的不报（那一次本身已按整串记过，重复报会让计数翻倍）；四个字以下不算"整句" |
| 协议 | 复用 `type=2`，`code` 传整段全拼、`word` 传整句 —— 引擎的 `learn_key()` 按字数切音节，四个字正好把整串吃掉，落在全拼这个码下 |
| 清理 | 新起一句（空格时缓冲为空）、Esc、退格删空、回车/CapsLock/Shift 上屏英文、组合被外部终止、失焦 —— 全部丢掉未完成的记录 |

为什么两边都记（词码 + 全拼码）：它们是不同的码，互不覆盖。逐词的记录让你单独打
`xiangmu` 时管用；整句的记录让你打 `jintiantianqi` 时管用。`apply_user_boost()` 只对命中
当前这个码的条目加权，所以不会串。

**整句的撤回（2026 10 28 补）**：逐词和整句记两条独立的账 —— `commit_mark`（最后一个词）和 `sentence_mark`（整句），每按一下退格两边各减一个字：

| 操作 | 撤回什么 |
|:   |:   |
| 删掉最后那个词 | 只撤 `tianqi→天气`，整句 `jintiantianqi→今天天气` 留着 |
| 接着删到整句没了 | 再撤整句那条 |

逻辑抽成 `fn step_mark(slot: &mut Option<CommitMark>)  > Option<(String, String)>`（过期自动清槽、删光返回 `(码, 词)`），不依赖 COM，可直接单测（`删掉最后一个词只撤回那个词`、`一直删到整句没了整句也撤回`、`过期的标记不再算误选`）。

**退格由输入法自己执行**（2026 10 28 修）：`OnTestKeyDown` 认领过退格之后，有的应用就再也收不到这个键了 —— 实际体验是"按两下没反应，第三下才删掉一个字"。所以撤回窗口内不再依赖"认领 + `OnKeyDown` 返 FALSE 让应用自己删"，改成在编辑会话里 `EditAction::DeleteBack` 自己删：`GetSelection` → 有选中就删选中、没有就 `Collapse(TF_ANCHOR_START)` + `ShiftStart( n)` → `SetText(empty)` → 光标落回删除点，`OnKeyDown` 返 `BOOL(1)` 把键吃掉。连按次数攒在 `pending_backspace`（异步会话只有一个 `pending` 槽，否则第二下会覆盖第一下）。

**删字的三级级联**（2026 10 28 修）：WPS 的正文控件里 `ITfRangeACP::GetExtent` 返回 `S_OK` 但给 `(0,0)`，`ShiftStart` 又原地不动，于是 `SetText(empty)` 作用在空区间上 —— 日志写 `ok`、界面一个字没少，用户看到的是"按两下才删掉"。所以改成三级依次试、**每级都要确认真删掉了**：① ACP `SetExtent(from, len)` + `SetText`（`anchor == 0 && cch == 0` 视为宿主不认 ACP，跳到下一级）；② `Collapse(TF_ANCHOR_START)` + `ShiftStart( n)`，**必须 `shifted != 0`**；③ `ipc::press_backspace(n)` 注入原生 `VK_BACK`，让宿主按自己的逻辑删。注入前 `mark_injected_backspace(n)` 记次数，`OnTestKeyDown`/`OnKeyDown` 见到就返 `BOOL(0)` 放行，否则会把自己的注入键再认领一次（越删越多）；标记 1 秒过期，防止宿主吞键后把用户真正的退格一直当注入键放行。

**打错的拼音不再让原始字母抢第一屏**（2026 10 28 修）：`is_pinyin_code` 判"不像拼音"只说明它不能整串切成音节，不代表用户想打英文。再加一条判据：前缀能连着切出 ≥2 个完整音节就是拼音（`shashahs` → `sha|sha|…`），此时原始字母排到候选最后；`github`/`hello`/`test`/`world`/`thanks` 前缀凑不出两个音节，仍然排第一（保留"打英文一眼可见"的老行为）。实测 `shashahs` → 傻傻还是 傻傻 莎莎 沙沙…，英文词全部不回归。

**还没做的**：长句分词边界学习。

#### 分词边界学习（2026 10 28 补，M1 续）

**要解决的问题**：`xian` 是一个音节（先），`xi'an` 是两个（西安）。用户主动打上边界
就是在表达"我要按 xi + an 切"，但我们以前**把边界抹掉了** —— `strip_separators()` 在查
引擎之前就把 ` ` / `_` 删干净，于是 `xi'an` 和 `xian` 走的是同一个码，学到的也是同一份记录。

| 层 | 做法 |
|:   |:   |
| 协议 | 送进引擎的码改成**带边界**（` ` / `_` 先统一成 `'`，见 DLL 的 `normalize_boundaries()`）；引擎自己再还原成整串喂 librime |
| 记账键 | `learn_key()` 把"吃掉几个字母"映射回带边界的原串：`xi'an` + 西安 → 学 `xi'an`；`xiang mu` + 项目 → 学 `xiang'mu`；`pikeqiu` + 皮 → 仍是 `pi` |
| 排序 | `apply_user_boost()` 同时看两个键：**带边界**的权重 ×4、抹掉边界的 ×1。所以打 `xi'an` 时边界学过的「西安」稳赢，打 `xian` 时那份记录根本不参与 |
| 兜底 | 带边界学过的词如果 librime 这次没给（生僻词），直接补进候选最前面（最多 3 个）——用户明明为这个边界选过它 |
| 英文候选 | 打了边界就不再追加"原始字母"候选：用户已经在说"这是拼音"了 |

为什么 ×4 而不是各记一份：两份记录会让"边界"这个信号消失（`xi'an` 学完顺手把 `xian` 也带跑了）。
边际写法本身就带信息量，只有用户真的照着打才该生效。

实测：`xi'an` + 西安 学一次后 → `xi'an` 与 `xi an` 首候选都是「西安」（n=30），
`xian` 仍是「先」（n=31）。

**坑**：librime **不认** `'` 当分隔（`xi'an` 与 `xian` 喂进去候选集一样，实测 `delimiter: " '"`
只在真实按键流里生效），所以边界只能靠我们自己记账，别指望引擎帮忙切。

**还没做的**：组合串按音节显示分隔符（`sha'sh'h'` 那样，属于显示层）。

#### 全局状态：中英模式 + 中文标点开关（2026-10-28，产品化第 1 步）

**要解决的问题**：`english_mode` 原来是 `TextServiceInner` 的字段 —— 每个宿主进程各一份，
在微信切到英文、切到记事本还是中文，而用户看不到任何全局指示。另外没有"关掉中文标点"的开关，
打代码时全角 `，。` 很烦。

**做法**（ADR-0007）：状态搬进注册表，DLL 每次按键现读，**不缓存、不起线程**。

| 位置 | 值 | 含义 | 默认 |
|:---|:---|:---|:---|
| `HKCU\Software\inklink\State` | `Chinese` (DWORD) | 1 中文 / 0 英文 | 1 |
| 同上 | `Punctuation` (DWORD) | 1 中文标点 / 0 半角 | 1 |

- `tsf\src\state.rs`：`snapshot()` / `chinese()` / `punctuation()` / `set_chinese()` / `set_punctuation()`；
  `flag_from_value()` 是纯函数（`None` 和脏数据都按"开"，只有明确写 0 才算关），可单测。
- 为什么读者不缓存：`RegQueryValueExW` 微秒级，一次按键两次完全够；缓存会出现
  "点了浮条按钮，另一个窗口 200ms 后才生效"。
- 为什么不起线程：`RegNotifyChangeKeyValue` 要常驻线程，违反 `AGENTS.md` 铁律 1（薄壳）。
- 标点开关**只影响空闲态**：关掉后标点键不认领 → 应用自己出半角标点（比"认领下来再转半角"干净，
  后者得猜键盘布局还要自己 SetText）。拼写中仍按中文标点走，因为那一刻在选中文词。
- Shift 单击切全局模式；拼写中按 Shift 上屏原文时顺手切英文（和搜狗一致）。CapsLock 仍是临时的。

**验收**：`cargo test --release` 54 passed；窗口 A 里 Shift 切英文，窗口 B 立刻也是英文；
`Punctuation=0` 时空闲打 `,` 出半角。

#### 误选撤回 + 词库巡检（2026 10 27 补，M1 续）

**要解决的问题**：词库只加不减。实测 70 条里混进了 `wojude  > 我局的`、`jnude  > 峻德`、
`zuiximian  > 最西面` 这种明显选错的，它们会一直污染排序；另有 15 条单字条目
（`de  > 的`、`zai  > 在`…）纯噪音 —— 单字本来就该由语言模型排，学一遍只会跟模型打架。

**判据：上屏后马上删掉 = 选错了。** 这是最可靠的行为信号，不需要 AI、不需要语言模型。

| 层 | 做法 | 为什么这样做 |
|:   |:   |:   |
| DLL 侧 | 提交后记一个 `CommitMark`（码、词、剩余退格数、2 秒期限）。非拼写态按退格时递减，删光就发撤回，然后把退格**放行**给应用 | 不用 `ITfTextEditSink`：那要新增编辑观察者 + 跟踪 range，出错就是挂死（参见 1.0.1 的选词死锁）。数退格不需要新接口，退格本来就由我们处理 |
| 引擎侧 | `unlearn()`：计数 >1 就减 1，否则删条目；`should_learn()` 三道筛子（空词 / 打英文 / 单字）挡在 `learn()` 前面 | 减而不是直接删：同一个词选过 3 次不会因为一次手滑清零 |
| 命令行 | `  review dict` 按次数升序列出全部条目（单字打标）/ `  prune single` 删单字 / `  forget <码> [词]` 删单条 | 旧版本已经学进去的噪音，得有个不用手改 tsv 的清理入口 |

**协议 v4**（在 v3 后面追加，不影响 v3 报文）：

```
type=3 撤回学习： [u8 3][u32 code_len][code utf8][u16 word_len][word utf8]
```

**为什么「减 1」而不是「加一次负分」**：条目本身就是 `码  > 词  > 次数`，次数是唯一排序依据；
用负数会让 `apply_user_boost` 的比较变复杂，而且负数没有语义。

**为什么撤回不出现在候选里**：撤回只改学习记录，不改当前文档 —— 用户已经按了退格，
文字本来就被删掉了。输入法再「帮」他插回去是灾难。

**坑**：`argv` 是 ANSI 编码（中文系统上是 GBK），`  forget wojude 我局的` 里的中文
永远匹配不上 UTF 8 存的词 → 加了 `argv_to_utf8()`（`MultiByteToWideChar(CP_ACP)` +
`WideCharToMultiByte(CP_UTF8)`）。
### T5b 拼音音节分隔显示

✅ **2026 10 28 已实现（M1 续）**，但走的不是这条路线：librime 的 preedit 确实自带
`jian zou pian feng`（要改查询响应协议把 preedit 带回来），而我们在 DLL 里用 402 音节表
自己切分（`pinyin::compose_view`），一行协议都不用动，还能单测。

  缓冲里存用户原样敲的串，文档里和候选窗拼音行显示的都是带 `'` 的形式
  （`xiangmu` → `xiang'mu`、`jintiantianqi` → `jin'tian'tian'qi`、`zheg` → `zhe'g`）
  用户自己按的 ` `/`_` 归一成 `'` 并优先保留（`xi an` 显示 `xi'an`，不会又被并成 `xian`）
  光标换算：落在音节边界时停在分隔符**前面**（`xiang|'mu`），因为退格删的是前一个字母
  显示串只含 ASCII，所以下标 = 字节 = UTF 16 长度，`SetText` / `ShiftEnd` 可以直接用
  单测：`组合串显示带音节分隔`、`显示光标停在音节边界前`

### T5c 候选窗美化

选中项圆角、间距微调、配色统一。

### T5d 拼音下划线

✅ **2026 10 28 已实现（1.0.15）。** 机制和原计划不一样，记在这里免得下次再猜：

| 环节 | 做法 |
|:   |:   |
| 样式从哪来 | `ITfDisplayAttributeProvider`（实现在**同一个 CLSID** 上，不是新 CLSID）+ `IEnumTfDisplayAttributeInfo` + `ITfDisplayAttributeInfo`，返回 `TF_DISPLAYATTRIBUTE { lsStyle: TF_LS_DOT, crLine: 橙 }` |
| 怎么生效 | **`ITfRange::SetDisplayAttribute` 根本不存在**。要 `ITfContext::GetProperty(GUID_PROP_ATTRIBUTE)` 拿到 `ITfProperty`，再 `SetValue(ec, range, VARIANT{ VT_I4, atom })` |
| atom 从哪来 | `ITfCategoryMgr::RegisterGUID(我们的属性 GUID)`，`Activate` 时拿一次缓存进 `static AtomicU32` |
| 注册 | `RegisterCategory(CLSID, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER, CLSID)`，和键盘 TIP 那条并列（纯加性） |
| 清样式 | 没有 `Clear`，写 `VT_EMPTY`。上屏前必须清，否则打出去的字一直带虚线 |
| 不生效的应用 | Electron 系（VS Code）不理 `GUID_PROP_ATTRIBUTE`，拼音就是普通文字——不是我们的 bug |

代码：`tsf/src/display.rs`（样式 + provider + atom）、`lib.rs` 的 `EditAction::Compose` 打标记、
`Commit`/`PickCompose` 清标记。单测 3 个（样式是点线、只认自己的 GUID、枚举器一个元素）。
注意 `ITfProperty::SetValue` 要开 `Win32_System_Ole` + `Win32_System_Variant` 特性。

### T5e 云词库（自建「个人云」）

不抄搜狗的公共云（几百万用户数据，闭源）。做**个人云**：
Obsidian 语料 + AI 兜底，默认关闭联网（符合项目铁律）。

### T5f librime 工程化

  `rime.dll` / `rime\data` / `rime\user` 目前靠手工从 Weasel 安装包解出（见 `rime server/README.md`）
  后续可做一键安装脚本，并考虑裁剪 `rime\data`（现在 13MB，包含用不到的方案）
### T5g 模糊音（an/ang、zh/z 等）

**现象**：打 `chuanjianba`（少打一个 g）出「船舰吧」，期望「创建吧」。

**已确认不是词库问题**：`创建` 在词库里，`chuangjianba` 能出「创建吧」。

**根因**：rime 默认不开模糊音，`chuan` 和 `chuang` 是两个不同音节。

**试过的方案**：
1. 用户目录 `luna_pinyin.custom.yaml` + `speller/algebra/__append` —— 无效，
   而且把原来的 `__patch`（简拼/纠错）覆盖掉了
2. 直接改 `luna_pinyin.schema.yaml` 的 algebra 加 derive 规则 —— 生成了正确的
   build schema，但 rime 不重新编译 prism，**改动不生效**
3. 删除 `user\build` + `*.prism.bin` 强制重建 —— rime 报 maintenance done
   但没生成任何 schema/prism，**中文直接没了**（已从安装包副本恢复）

**结论**：rime 的 prism 重建路径还没摸清，动数据风险高。

**下次可选路线**（按风险从低到高）：
  A. 在 `rime server` 里做模糊音：拿到 preedit 的音节切分后，逐音节生成
  an↔ang / en↔eng / in↔ing / zh↔z / ch↔c / sh↔s 变体，再 simulate 变体合并候选。
  不动 rime 数据，完全可控。
  B. 搞清 rime 的 deploy 流程（看 rime 自己的日志），让 prism 正常重建。
  C. 用 `RimeDeploySchema` / `RimePrebuildAllSchemas` 主动触发单方案重建。

#### ✅ 2026 10 27 已解决（走的还是 B 路线，但之前三步都错在细节）

之前三次失败的真实原因：

1. **文件名认错 scheme**：写的是 `luna_pinyin.custom.yaml`，而我们实际 deploy 的是
   `luna_pinyin_simp`（`rime server.cc` 里 `RimeSelectSchema(g_session, "luna_pinyin_simp")`）。
   custom 文件名必须逐字匹配 schema id，否则 rime 根本不会读它。
2. **键路径错**：`speller/algebra/__append` 是无效写法。正确做法是**整段替换** `speller/algebra`，
   用 `__patch:` 把 `pinyin.yaml` 里的模糊音片段拉进来：

   ```yaml
   patch:
     speller/algebra:
       __patch:
           pinyin:/zh_z_bufen      # 模糊音片段，必须排在简拼之前
           pinyin:/abbreviation
           pinyin:/spelling_correction
           pinyin:/key_correction
   ```
3. **没重启引擎**：librime 在 `RimeInitialize` 时才发现配置变新并 deploy。旧脚本改完文件就以为生效了。

现在这套做成了 `tools\apply fuzzy.ps1`（读 `rime config\fuzzy.yaml` → 生成 custom.yaml →
重启引擎 → 等 deploy → 用管道查 `zi` 验证）。**默认全关**：实测开 `zh_z` 后打 `zi`
第一个候选从「子」变成「之」、`cang` 从「仓」变成「长」，对打字准的人是净损失。

要开就把配置里对应项改成 `true` 再跑一次脚本。配置分两层：

| 文件 | 归谁 | 进 git |
|:   |:   |:   |
| `rime config\fuzzy.yaml` | 出厂默认（全关），装给所有人 | ✅ |
| `rime config\fuzzy.local.yaml` | 本机个人偏好，脚本优先读它 | ❌ 已 ignore |

`tools\release.ps1` 打包时显式传 ` ConfigPath` 指出厂默认，保证发布包里永远是全关，
不会把开发机的个人偏好打进安装包。

### T5 状态盘点（2026 10 26 更新）

**已完成**：

  中文标点：`,` `。` `;` `/` `\` `[` `]` `'` ` ` `=` 全部转中文；`/` 和 `\` 都出顿号
  Shift 变体：`Shift+/` → `？`、`Shift+;` → `：`、`Shift+,` → `《` 等
  持久英文模式：Shift 单击切换（松开才生效；期间按过别的键就不算单击），CapsLock 开 = 大写英文
  CapsLock 检测改用 `GetKeyState`（`GetAsyncKeyState` 低位不可靠，之前大写一直失效）
  英文候选：`github` / `vscode` 这类不像拼音的输入，原始串排候选第一
  32 位 DLL：WPS 等 32 位应用可用（注册到 Wow6432Node）
  候选窗：收起 1×5 / 展开 5×5，**只给选中行标 1 5**，↑↓ 换行、←→ 换列、数字键选当前行
  **分词符**：` `/`_` 留在组合串、查询前剥离；**显示层按音节插 `'`**（`xiangmu` → `xiang'mu`、`xi an` → `xi'an`、`zheg` → `zhe'g`）
  **分段上屏**：选字后剩余拼音保留继续选（`pikeqiu` 选「皮」→ 串变 `keqiu`）；尾巴多打的字母按汉字数吃掉（`pikeqiux` 3 字 → 吃掉 8 个）
  **模糊音**（2026 10 27）：`rime config\fuzzy.yaml` 七组开关 + `tools\apply fuzzy.ps1` 生成配置并重启引擎验证；默认全关（开了会污染候选）
  **纠错探针**（2026 10 27，引擎侧）：`niihao`→你好、`xiangmuu`→项目、`zhemge`→这个、`shanghhai`→上海、`nihoa`→你好、`jintain`→今天。详见下面「纠错探针怎么工作」
  **M1 个人词库**（1.0.0–1.0.13）：选词记忆、误选撤回、整句学习与整句撤回、跨应用记账、分词边界、`  review dict` 巡检
  50 个单测（`cargo test   release`）+ 引擎 32 项 `  selftest`
  安装包 + 一键安装/卸载脚本（带完整日志 + 8 项自检）
  仓库清理：14.4 GB → 563 MB

**未完成**（按优先级）：

| | 内容 | 备注 |
|:   |:   |:   |
| **M5** | 语音：输入 / 记录 / 整理 | 2026-11-25 立项，见文末「M5：语音」；先开 ADR-0011 定 ASR 选型 |
| P2 | 设置台（Tauri） | 需先确认引入 Tauri 依赖 |
| P5 | 发布工程化（含 T5f） | 一键取 librime、CI 出包、Top-3 统计 |
| T5e | 个人云词库 | Obsidian 语料 + AI 兜底 |

（T5a 用户词库学习已 ✅ 2026 10 27 实现；T5b 音节分隔显示已 ✅ 2026 10 28 实现；T5d 拼音下划线已 ✅ 2026 10 28 实现；T5g 模糊音见「✅ 2026 10 27 已解决」；T5f 并入 P5；T5c 候选窗美化并入 P3，已随 1.1.21 的暗色主题一起做）

### 产品化路线（P0–P6，2026-10-28 定）

**为什么单列**：M0–M4 是"数据与智能"，P 是"可用性与入口"。`PRODUCT.md` 的成功标准里
「陌生人 5 分钟装上 / 崩溃率 0 / 可复现构建 / Top-3 统计」一条都不落在 M0–M4 任何一格；
而 M3 的 AI 必须先有配置入口才谈得上验收。所以 P 与 M 并列推进，互不阻塞。

| 阶段 | 内容 | 验收 | 状态 |
|:---|:---|:---|:---|
| **P0** | 全局状态：`HKCU\Software\inklink\State` 的 `Chinese`/`Punctuation`，DLL 每键现读 | 微信切英文 → 记事本也是英文 | ✅ 1.0.17 |
| **P1** | 浮条：中/英、标点、☰、拖动记忆（1.1.10 起由 DLL 在宿主进程内自绘，见 ADR-0008，去掉了托盘/开机自启） | 点中文方块两个应用同时变；杀浮条不影响打字（1.1.10 起浮条不再是独立进程） | ✅ 1.1.0（1.1.10 改进程内） |
| **P2a** | 设置窗：一页原生小窗（列数/行数/暗色/学习/撤回窗口），浮条 ☰ →「设置…」拉起 `inklink-settings.exe` | 改完点保存 → 下一次按键生效 | ✅ 1.1.30 |
| **P2b** | 设置台：六页（输入/候选窗/模糊音/词库/AI/关于），每项标"何时生效" | 改模糊音 → 自动重启引擎并验证 | ✅ 2.2.17：按交接手册做成 输入/外观/学习/词库/AI/关于 六页，每页标生效时机；导入笔记后自动重启引擎。模糊音页未做（仍用 `tools\apply-fuzzy.ps1`） |
| **P3** | 配置生效：候选窗外观（含暗色）、每页候选数、撤回窗口、学习开关 | 改外观立即生效（DLL 热读） | ✅ 1.1.21 |
| **P4a** | AI 引擎通路：协议 6/7、WinHTTP 打 Ollama、后台线程 + PostMessage 通知、`AI_Enable/AI_Endpoint/AI_Model` 配置 | 假 Ollama 端到端拿到正确文本 | ✅ 1.1.34 |
| **P4b** | AI 的界面：☰ 菜单三项、读选中文字（`ITfContext` + 编辑会话 `GetText`）、结果写回选区、设置窗三个字段；1.1.38 补状态字与退格撤回 | 记事本选中 hello → 菜单翻译 → 变成你好 | ✅ 1.1.38（见下文 P4b 记录） |
| **P5** | 发布工程化：一键取 librime、裁 `rime\data`、CI 出包、单文件安装器 | 干净机器 Actions 一键出包装上即可打字 | ✅ 1.1.27（签名待 SignPath 审核） |
| **P6** | M2 语料 → M3 AI 实体 → T5e 个人云 | 见 `PRODUCT.md` 成功标准 | ⬜ |

**三条顺序理由**：
1. P1 先于 P2 —— 浮条是常驻骨架，设置台是挂在它上面的窗口；先有骨架，重启 exe 只需一次。
2. P2 先于 P3 —— 先有界面再搬硬编码，否则搬了没地方调。
3. P4 只做壳、实体留给 M3 —— 避免"模型选型"卡住整条线。

**P1 的边界（写死，防止做成搜狗）**：
- 只做：中/英方块、标点方块、☰ 菜单、拖动记忆位置。
- 不做：皮肤、语音、表情包、键盘图标、云同步、账号。
- 形态：**固定右下角、可拖动**（跟随光标在 TSF 里各应用坐标系不同，容易飘；后续可作 P3 的可选项）。
- 状态全部走注册表，浮条**只是消费者**：杀进程不影响打字（对上"崩溃率 0"那条）。
  （2026-10-29 起浮条改由 DLL 在宿主进程内画，见 ADR-0008；"杀进程不影响打字"这条也随之
  退场——浮条不再独立存在，宿主进程崩了它自然也没了，和搜狗一致。）

#### P1 实现记录（2026-10-28，1.1.0）

| 文件 | 作用 |
|:---|:---|
| `ui\src\main.rs` | 浮条窗口（`inklink-ui-bar`，`WS_POPUP` + `TOOLWINDOW|TOPMOST|NOACTIVATE`）、自绘、拖动、命中分派、`WM_TIMER` 400ms 从注册表同步 |
| `ui\src\state.rs` | 注册表读写（`State` / `UI` / `Run`）、`RegCreateKeyExW + RegSetValueExW` 三步写、`read_flag` 缺失按开 |
| `ui\src\tray.rs` | `Shell_NotifyIconW` 托盘 + 右键菜单（菜单勾选每次现读注册表）；图标找不到时退回系统默认图标 |

- 尺寸：`132×30` @96dpi，按 `GetDpiForWindow` 缩放（本机 125% → `168×38`）。启动即 `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`，否则字发虚、坐标与截屏对不上。
- 默认位置：工作区右下角再上移 44px（本机搜狗浮条 `SoPY_Status` 正好占着右下角，压在它下面点都点不到）；拖动后写 `HKCU\Software\inklink\UI` 的 `X`/`Y`。
- **写注册表失败时的降级**：第一次失败就置 `WRITE_OK=false`，之后不再用注册表回灌 UI（否则用户点一下、400ms 又被改回去）。真实用户（安装器/自启/双击）是正常令牌，能写；本机 DSH 会话的子进程是**受限令牌**，`RegCreateKeyExW` 恒 `rc=5`，属环境限制。
- 托盘：`NIM_ADD` 在 exe 找不到 `inklink.ico` 时会失败 → 退回 `IDI_APPLICATION`；仍失败则 `WM_TIMER` 里重试 5 次后放弃（不影响浮条与打字）。
- **只在用这个输入法时出现**（2026-10-29，1.1.1，用户要求"像搜狗那样"）：`tsf\src\ui_notify.rs` 在 `Activate`/`ActivateEx` 里 `PostMessageW(浮条窗口, WM_APP+12)`、`Deactivate` 里 `WM_APP+13`；浮条启动时**不显示**，收到 SHOW 才 `ShowWindow`，收到 HIDE 后延迟 250ms 收起（连续切两个应用时 `Deactivate`/`Activate` 成对到达，立刻收会闪）。用窗口消息而不是管道：单向、偶发、无返回值，`PostMessageW` 异步，不会卡住应用 UI 线程。两处常量必须一致（`tsf\src\ui_notify.rs` ↔ `ui\src\main.rs`）。
- 已知限制：☰ 菜单里的「设置…」是灰的（P2 才做）；浮条不跟随光标（P3 可选项）；宿主进程崩溃时 `Deactivate` 不会来，浮条会留在屏幕上（再切一次输入法就好）。
- **产品图标**（1.1.2）：换成品牌 i 标记 —— 从 docs/brand/variants/ink-script.png 裁 x 110–300 的字母 i（只裁切，未重绘），贴白色圆角方块（半径 22%、字形占宽 66%），输出 16/20/24/32/40/48/64/256 八档 installer\inklink.ico；\ools\make-icon.py 改为从品牌图形生成。

- **浮条第一格是品牌标记**（2026-10-29，1.1.3，用户要求"像搜狗那样第一个放标"）：`tools\make-icon.py` 额外产出 `installer\inklink-badge.ico` —— 同一个字母 i，**透明底、字形撑满高度**（那一格只有 20~24px，白色方块 + 66% 占比会把笔画缩到看不清；椭圆徽标试过更糊，24px 下就是一坨深蓝）。浮条用 `DrawIconEx` 画在第一格，点它等同点 ☰。窗口宽度 168→204px（多一格 26px）。
- **点完不会自己消失**（1.1.3）：点浮条会让宿主失活、我们随即收到 `WM_UI_HIDE`，250ms 后就收起来 —— 用户看到的是"点一下就没了"。改成收到 HIDE 时先看**最近 1.5s 内是否点过**（`LAST_TOUCH`）或**鼠标是否还停在浮条上**，是就跳过这一次收起。实测：点完立刻发 HIDE → 日志 `ui hide skipped (sticky)`、窗口仍可见；冷却后再发 HIDE 才 `ui hide`。
- **☰ 菜单自己画，不用 `TrackPopupMenu`**（2026-10-29，1.1.9，修用户报的"点一下就变一条白带"）：浮条是 `WS_EX_NOACTIVATE` 又拿不到前台，而 `TrackPopupMenu` 要求宿主在前台 —— 实测 `SetForegroundWindow` 返回 0 之后 `TrackPopupMenu` **再也不返回**，模态循环把消息循环一起卡死，界面只剩一条白底 + 被 hover 的那一格；后台日志留的是 `user32.dll` `0xc0000005` / `0xc000041d`。改成 `ui\src\menu.rs` 自绘：独立窗口类 `inklink-menu`（`WS_POPUP` + `TOPMOST|TOOLWINDOW|NOACTIVATE`），配色/字体与浮条同一套（`C_BG`/`C_TEXT`/`C_ACCENT`，`Microsoft YaHei UI` 13px），行高 `26`、分隔线 `9`、勾选列 `20`，长在浮条上方（上面放不下就放下方）。
  - **交互分工**：菜单内的选中走 `WM_LBUTTONUP`（按下拖动、松开才选中，和系统菜单一致）；`Esc` 与"点菜单外面"交给 10ms 轮询（`GetAsyncKeyState(VK_LBUTTON/VK_ESCAPE)` + `cursor_in()`）—— `SetCapture` 在我们这种窗口上收不到点击，试过两次都不行。
  - 命中测试 `row_at()`/`menu_size()`/`row_height()` 是纯函数，7 条单测（行高 + 上下内边距必须等于窗口高度、每行上下边界都命中自己、分隔线不算行、灰掉的项仍是行、菜单标题随状态变、宽度下限、最后一项是退出）。
  - `ui\src\tray.rs` 里原来的 `popup()`（`AppendMenuW`/`TrackPopupMenu`）整段删掉，托盘只留图标。

#### P1 改版：浮条进宿主进程（2026-10-29，1.1.10，ADR-0008）

用户不认可常驻进程（m09104「为什么不能和搜狗一样……而不是还有一个程序在里面挂着」）。
改成搜狗式：`tsf\src\bar.rs`（浮条，窗口类 `inklink-bar`）+ `tsf\src\menu.rs`（自绘菜单）
在宿主进程内画，`Activate`/`ActivateEx` → `bar::show()`、`Deactivate` → `bar::hide()`；
删掉 `tsf\src\ui_notify.rs` 与整个 `ui\` exe 的构建/部署/自启。要点：

- 菜单去掉「开机自启」「退出浮条」两项（进程内没有"退出"这回事）。
- `tsf\Cargo.toml` 是 `panic="abort"`，`catch_unwind` 失效 → `bar.rs`/`menu.rs` 必须 panic-free。
- 菜单 `popup()` 里 `PeekMessageW` 只按菜单 hwnd 过滤、没有 `std::process::exit`（否则杀宿主）。
- 纯函数 `scale`/`item_rects`/`hit_test`/`row_at`/`menu_size` 补了单测，`cargo test --release` 64 项全绿。
- 部署 1.1.10，`C:\Program Files\inklink\inklink-ui.exe` 与 `HKCU\...\Run\inklink-ui` 自启项删除。

#### 修"偶尔同时冒出两条浮条" + 标点格句号左移逗号右移（2026-11-01，✅ 1.1.20 已部署 / 提交 `014fc3b`）

规格：`.kiro\specs\fix-duplicate-floating-bars-punctuation-layout\`（requirements / design / tasks）。
改动只在 `tsf\src\bar.rs`。

**根因**：窗口句柄和看门狗定时器是按线程的，但"这条线程想不想显示"（`WANTED`）和"是不是被看门狗
收起的"（`AUTO_HIDDEN`）是进程级的。看门狗的复活条件是 `AUTO_HIDDEN || !any_other_bar_visible()`：
任一线程在后台把 `AUTO_HIDDEN` 置真，其余线程回到前台时都会跳过"已有一条在显示"的检查，各放一条。
另外 `any_other_bar_visible()` 本身是"先查再显示"（两条线程可能同时查到"没有"），枚举结果还存在
进程级 `ANY_BAR` 里，两次枚举重叠会互相覆盖。

**修法**：

- `wanted` / `auto_hidden` 改成线程局部（`INSTANCE_VISIBILITY`），只描述本线程。
- 新增进程级 `VISIBLE_OWNER: AtomicIsize`（`0` = 无、`-1` = 正在仲裁、其他 = 可见那条的句柄）。
  所有把隐藏浮条变可见的路径只做**一次** `compare_exchange` 拿哨兵，拿到的才能"收起别的 → 绘制 →
  显示 → 复核 → 发布"；没拿到的不等待、不自旋、保持隐藏。激活可以接管（先收起旧的再显示新的），
  看门狗只补空缺、不抢占。
- 收起（停用 / 后台）先隐藏、确认不可见了才把所有权换回 `0`。
- 删掉 `ANY_BAR`：枚举上下文放在调用栈上（`EnumContext`，经 `LPARAM` 传），按 PID 只看本进程。
  枚举只负责看清、收干净，不负责选谁显示。
- 失败一律保守：查不清、收不干净、绘制失败、显示后仍不可见、显示后宿主离开前台，都不显示请求者，
  下一次激活或看门狗可重试。
- 编排只有一个入口 `drive_visibility`，生产（`show` / `hide` / `WM_TIMER`）和测试共用。

**标点**：`punct_glyphs(cell, chinese_punct, k)`，句号（中文空心环、半角实心点）中心 `center - k`、
逗号中心 `center + k`（`k` = DPI 缩放，96 DPI 时 1px），纵向位置、尺寸、颜色、点击区都不变。

**测试**（`cargo test --release` 111 项全绿，新增 41 项）：

- 可见性：内存模拟宿主 `SimHost` / `SimIo`（窗口表 + 一次性故障开关 + 在重绘时插入另一条线程的请求）。
  状态归约规则表逐行；两实例 8⁴ = 4096 条、三实例 11³ = 1331 条穷举序列，每步检查可见数 ≤ 1、
  无实例想显示时为 0、原子所有权等于唯一可见那条，序列后追加"前台恰一条、后台零条"的收敛阶段；
  仲裁期间另一实例激活 / 复活返回忙、停用只隐藏自己；所有权转移先收起旧的再显示新的；
  七种失败各一条"保守 + 可重试"；枚举上下文隔离。
- 标点：k = 1.0 / 1.5 / 2.0 手算期望表、120 个比例 × 4 个格子扫描、点击区不变、
  实际渲染出的第三格里墨迹质心句号在中心左、逗号头在中心右。
- 窗口冒烟测试改用 `show_with_foreground(|| true)`（`cargo test` 进程不在前台，后台激活按设计不显示），
  并断言隐藏后所有权释放。
- 预览：`tsf\target\bar-preview*.bmp`，新增 `bar-preview-punct-cn.bmp` / `bar-preview-punct-half.bmp`。

**其他验证**：`rustfmt --edition 2024 --check src\bar.rs` 通过；64 / 32 位 DLL 都能构建；
`cargo clippy` 在 `bar.rs` 无新问题。`lib.rs` 里本次之前就有的 3 个
`not_unsafe_ptr_arg_deref` 错误（`DllGetClassObject`，2550:13、2554:23、2554:29）
已随 1.1.20 一起修掉（把该函数标成 `unsafe extern "system" fn` 并补 `# Safety` 说明），
现在 `cargo clippy --all-targets` **0 error**；剩余 167 条全是 E0133 风格告警。

**手测清单**（⬜ 待手测，部署后做）：

| # | 操作 | 期望 | 状态 |
|:--|:--|:--|:--|
| 1 | 至少两个 GUI 应用间切换 30 次，每次等 700 ms | 前台恰一个浮条，后台零个 | ⬜ |
| 2 | 在含多个 TSF 线程的应用里切入 / 切出 inklink 各 30 次，每次等 700 ms | 激活后一个，停用后零个 | ⬜ |
| 3 | 快速交错 Alt+Tab 与 Win+Space | 不稳定出现两条，宿主不崩溃 | ⬜ |
| 4 | 100% DPI 对比修复前后预览 | 句号 / 点左移 1 px、逗号右移 1 px，纵向 / 尺寸 / 颜色不变 | ⬜ |
| 5 | 150%、200% DPI | 偏移按 1.5、2.0 缩放，纵向位置不变 | ⬜ |
| 6 | 100% DPI 点击第三格中心与四个内缩 1 px 的角 | 每次只切换一次标点 | ⬜ |

#### P3：配置外置 + 候选窗暗色（2026-11-01，✅ 1.1.21 已部署）

目标是「改外观立即生效」，不引依赖、不加常驻线程。

**为什么不放 `ui.yaml`**：这几个值在**按键路径上**要读（每页候选数决定 `page_size`、
撤回窗口决定要不要记 `CommitMark`、学习开关决定要不要发 `select`）。读 YAML 得引解析库、
处理编码与 BOM、处理写一半的文件；而注册表读取是原子的、微秒级，也没有"解析失败怎么办"。
这条理由写在 `tsf\src\config.rs` 的文件头注释里。

**存哪**：`HKCU\Software\inklink\Config`，全是 DWORD，**不缓存**（每次现读，与 `State`、
`UI` 两个键同一套做法；`RegNotifyChangeKeyValue` 要常驻线程，违反铁律）。

| 值 | 默认 | 范围 | 说明 |
|:--|:--|:--|:--|
| `Dark` | 0 | 0/1 | 候选窗主题；缺省按浅色 |
| `Cols` | 5 | 3–9 | 候选格列数（同时是收起时的每页条数） |
| `Rows` | 5 | 1–9 | 展开时行数，展开上限 = `Cols × Rows` |
| `UndoMs` | 2000 | 0–10000 | 误选撤回窗口；0 = 完全不记账 |
| `Learn` | 1 | 0/1 | 0 = 只查不学；**缺省按开**（学习是主功能，不能悄悄关掉） |

默认值与 1.1.20 之前写死的常量一致，所以升级不改变手感。

**落点**：

- `tsf\src\config.rs`（新）：`Config` + `from_raw()`（纯函数，脏值夹到范围内）+ `snapshot()`
  （读不到整键就用默认值）。缺省语义刻意不对称：`Dark` 缺失 = 浅色，`Learn` 缺失 = 开。
- `tsf\src\state.rs`：`open_key` 抽出 `open_key_path(path, access)`，`wide` / `query_dword` 升为 `pub(super)`。
- `tsf\src\lib.rs`：删掉 `GRID_COLS` / `PAGE_SIZE_COLLAPSED` / `PAGE_SIZE_EXPANDED` 三个常量，
  改 `grid_cols()` / `page_size(expanded)`；`CommitMark::new()` 读 `undo_window()`（0 就直接不记）；
  三处学习上报（整句、标点连打、`apply_pick`）都套 `if config::snapshot().learn`。
- `tsf\src\candwin.rs`：`Layout { cols, dark }` 在 `show()` 里**锁一份**（尺寸与命中测试用同一份，
  否则改了列数会出现"按新列数排版、按旧列数点选"）；配色抽成 `PALETTE_LIGHT` / `PALETTE_DARK`；
  绘制抽成 `paint_frame(hdc, client)`，`WM_PAINT` 只剩 `BeginPaint` / `paint_frame` / `EndPaint`。
- `tools\config.ps1`（新）：命令行开关，故意全 ASCII（避开 PS 5.1 把无 BOM UTF-8 当 GB18030 的老坑）。
  `-Dark 1`、`-Cols 3 -Rows 3`、`-UndoMs 0`、`-Learn 0`、`-Reset`；无参只打印现值。

**测试**（`cargo test --release` **122 项全绿**，新增 10 项）：配置默认值与夹取、暗色只看非零、
学习只认 0、撤回 0 = 关、读不到不崩；3 列下命中测试跟着列数走；两套主题各渲一帧到
`tsf\target\cand-preview-{light,dark}.bmp`，并用亮度差断言"字看得清"（正文与背景 ≥100、
选中与背景 ≥60、拼音行 ≥40）。

**同一个 `Dark` 管三处外观**（1.1.22 补齐）：候选窗（`PALETTE_LIGHT/PALETTE_DARK`）、
浮条（`PALETTE_LIGHT/PALETTE_DARK`，暗色的激活色取近白——深蓝在深底上等于看不见）、
☰ 菜单（`MENU_LIGHT/MENU_DARK`）。浮条的 `present()` 把当前的 dark 存进 `PAINTED_DARK`，
`WM_TIMER` 里发现和配置不一致就重绘，所以改完 600ms 内自己变色，不用重启也不用重新按键。
新增测试「浮条两套主题对比度」用相对亮度断言：浅色底 >200、暗色底 <70、正文与底色差 ≥100、
开与关差 ≥40、悬停垫底与底色差 ≥3。

**验收**：`.\tools\config.ps1 -Dark 1` 之后下一次按键候选窗就是暗色，不用重启任何程序；
浮条和 ☰ 菜单最迟 600ms 跟着变。


#### P4b：AI 的界面（2026-11-03，✅ 1.1.37 已部署）

P4a 把引擎侧（协议 6/7 + WinHTTP + 后台线程 + `PostMessage` 通知）做完了，这一层只补 DLL 侧：
菜单入口、读选区、写回、设置项。**引擎一行没动。**

```
☰ 菜单（翻译/改写/续写）
  → ai::from_menu(action)
  → TextService 排一次 EditAction::ReadSelection      （单槽位，忙就跳过）
  → DoEditSession 里 GetSelection → GetText → ai::start
  → ipc 协议 6 →[管道]→ 引擎后台线程打 HTTP
  → 引擎 PostMessage(bar hwnd, WM_APP+30, seq)
  → bar 的 wndproc 调 ai::on_done(seq)
  → ipc 协议 7 取回文本（内存读，微秒级）
  → TextService 排一次 EditAction::AiApply → SetText 写回
```

**为什么读和写各排一次队**：编辑会话只有一个槽位（`TextServiceInner::pending`），而
"读选区"必须拿 `ec`、"发请求"不能在按键线程等 HTTP、"写回"又必须回到编辑会话。三段只能
拆开排。AI 的两段用新加的 `request_edit_if_idle()`：**槽位占着就放弃**，不能把用户正在
打的那次组合串更新挤掉（挤掉的症状是"打着打着拼音不刷新了"）。

**写回的两条安全线**（都在 `lib.rs`）：

1. **核对选区**：结果回来要几秒，期间用户可能点了别处、重选了别的段落。写回前重新读一遍
   选区，和发起时的原文（`Job.source`）逐字比对（忽略首尾空白），不一样就只写日志、丢掉。
2. **正在打拼音就丢**：`is_composing()` 为真时结果不进文档 —— 否则会插到组合串中间。

**续写不替换**：`ai::replaces_selection(action)` 只对翻译/改写为真。续写先把选区塌到末尾，
再在光标处插入；译文/改写稿才顶掉原文。

**为什么服务指针按线程存**：TSF 按线程激活（浮条也是按线程一条）。`ai.rs` 用 `thread_local!`
存 `(thunk, ctx)`：本线程的浮条窗口收消息、本线程的窗口过程转给本线程的 `TextService`。
存进程级就会在浏览器那种多线程宿主里把消息交给另一条线程的服务实例。

**菜单**（`menu.rs`）：插在「中文标点」和「设置…」之间一组三项。AI 未启用时三项灰掉，
并多一行灰字「（先到设置里启用 AI）」——否则用户只会觉得点了没反应。命令 ID 用 10/11/12，
和协议里的动作字节 0/1/2 分开（`ai::action_for_cmd` 负责翻译）。

**设置窗**（`settings/src/main.rs`）：加「启用 AI」勾选 + 接口地址 + 模型名，写
`AI_Enable`(DWORD) / `AI_Endpoint`(SZ) / `AI_Model`(SZ)，**默认值跟引擎完全一致**
（`http://127.0.0.1:11434`、`qwen2.5:7b`，清空输入框就落回默认）。窗口 320×270 → 424×420。

**测试**（`cargo test --release` **138 项全绿**，新增 15 项）：命令↔动作映射、只有续写不替换、
按字符截断不切坏汉字、序号不重复、任务记满一次就清、过期任务被扫掉；菜单三个 AI 项的启用
状态与顺序、未启用时多一行灰字且点不中；协议 6/7 的字节布局、结果解析（三种状态 / 短报文 /
长度写大）、超长文本按 UTF-8 边界截断；设置窗的地址/模型留空回默认。

**验收（真机跑通）**：本机假 Ollama（`tools\mock-ollama.py`，`/api/generate` 返回
`{"response":"你好"}`）→ 记事本打 `hello` + 回车原样上屏 → Ctrl+A 选中 → 点浮条 ☰ →
点「翻译选中文字」。DLL 日志：

```
commit-raw hello
menu: closed chosen=10
ai: start seq=1 action=翻译 chars=5
ai: done seq=1 action=翻译 chars=2
ai: apply action=翻译 -> ok
```

假 Ollama 那侧收到的提示词正好是 `…只输出译文：` + 换行 + `hello`，文档里的 `hello` 变成 `你好`。

**两个测试自身的坑**（跟产品无关，但下次别踩）：

- **Windows 11 记事本会恢复上次的未保存标签**。第一次自动化跑出来的选区是
  `deactivate\rhello`（上一次留下的 `inklink-tsf-*.log` 的内容），看着"翻译成功了"其实
  替换错了对象。脚本必须先 `Ctrl+A` + `Delete` 清空文档再打字。
- **DSH 里的 PowerShell 是 DPI unaware 的**：`GetWindowRect` 拿到的是 96 DPI 虚拟坐标，
  `Screen.Bounds` 却是 1536×864，截屏只抓到屏幕左上角一块。脚本里先
  `SetProcessDPIAware()` 再算坐标/截屏，点击坐标才和窗口布局对得上。
- 另外：`Win+Space` 切输入法需要窗口真的在前台。用户在 WPS 里干活时前台锁生效，
  `SetForegroundWindow` 会静默失败（拿到的是 WPS 的 hwnd），自动化会一直在别的应用里
  切输入法。脚本要先核对 `GetForegroundWindow()`，不对就别往下按键。

**1.1.38 打磨（同日）**：补两个体验缺口，不改产品能力。

- **状态字**：请求发出时浮条上盖一行「翻译中…/改写中…/续写中…」（15 秒上限，结果回来就覆盖），
  完成显示「完成 · 退格可撤回」，失败显示「AI 失败（详见日志）」。没有另开窗口 —— 浮条本来
  就在屏幕上，而且菜单就是从它点出来的。
- **退格撤回**：写回成功后挂一个 `AiUndo`（原文、插入的 UTF-16 长度、写入后的锚点，窗口取
  配置里的 `UndoMs`）。窗口内按一次退格，编辑会话核对"光标还在原位"之后，删掉插入的那段、
  把原文写回去；续写只删插入的部分；光标被用户挪过就什么也不做（只写日志）。
  为什么不靠应用的 Ctrl+Z：TSF 的 `SetText` 进不进宿主的撤销栈，各家不一样。

**1.1.39：输入体验补两块（同日）**

- **单字兜底**（引擎 `prune_single_chars`）：多音节输入里单字不再直接删掉，而是挪到候选末尾、
  最多留 5 个。打 `wangjia` 末尾能看到「王 / 望 / 往 / 忘 / 网」——整串没有想要的词时，
  先选「王」，剩下的 `jia` 继续选「佳」。单字仍然只来自第一个音节（librime 的补全），
  第二个字靠分段后的单音节查询自然提供。
- **两个字也能整句学**（`SENTENCE_MIN_CHARS` 4 → 2）：分段选「王」「佳」之后，按整串
  `wangjia` 记一条，下次直接排前。配套修了整句的码怎么拼：`pikeqiu` 选「皮」后剩下的是
  `keqiu`（原码后缀，不拼），而先打 `wang` 再打 `jia` 要拼成 `wangjia`（`merge_sentence_code`）。
- 为什么要这个：名字类输入（王佳、李雷）既不在词库、又够不到 4 字门槛，之前**永远学不会**。

**1.1.40：入口与确认（同日，按用户反馈）**

- **浮条让出三格给 AI**：翻译 / 改写 / 续写直接摆在浮条上（`W_AI = 38`，浮条 5 格 → 7 格）；
  亮/暗切换挪进 ☰ 菜单（「暗色主题」勾选项）。AI 没启用时点这三格，浮条上会提示
  「先在设置里启用 AI」。
- **结果先预览、再确认**（`tsf/src/preview.rs`，新）：AI 回来后弹一个不抢焦点的确认框
  （贴光标、放不下翻到上方），显示结果全文，**点「确定」才写回文档**；Esc / 点外面 /
  「取消」丢弃。为什么非模态：阻塞在浮条窗口过程里会把宿主 UI 消息循环卡住。
- **提示词语义收窄**（引擎）：改写 = 修正错别字 + 优化用词 + 理顺逻辑（有漏洞就补上），
  保持原意；续写 = 前文一个字不动、只输出新增部分（DLL 负责接在后面）。
- 单测 145 项（新增预览框布局/命中/截断 3 条）、引擎 `--selftest` 45 项（新增两条提示词断言）。

**1.1.41：英文原样候选修好了（同日）**

`query()` 里"把原始英文追加成候选"那段有个 `out.size() < MAX_CANDS` 的守卫：
librime 对 `github`/`hello` 这种纯字母会吐满 50 个中文（给/过/国…），于是原始英文
**永远挤不进去**，用户连"原样上屏"都点不到。现在满了就先挤掉最后一个。
实测 `github`/`gith`/`hello` 都排第一，`xiangmu` 不受影响。

**1.1.42：AI 收进一个浮动面板（按用户反馈重做入口）**

反馈原话："AI 功能还是用不了，没有任何提示甚至不知道有没有启用""三个功能放在一个按钮叫 AI"。

- 浮条三个 AI 格并成一个「AI」按钮；点开是 `tsf/src/ai_panel.rs` 的浮动面板
  （不抢焦点、非模态），面板里才有 翻译 / 改写 / 续写。
- 面板打开时先读出当前选中的文字显示在里面（只读一次，不发请求）；选中的文字为空、
  AI 没启用、生成中、失败原因，**全部显示在面板上**——不再只写日志。
- 没启用时面板显示「AI 未启用」+「打开设置」按钮；失败显示「失败：<原因>」。
- 结果出来后：确定 = 写回文档（选区核对仍在）、取消 = 什么都不动、重新生成 = 同动作重发。
- ☰ 菜单里的三项 AI 被删掉（入口只剩浮条那一个按钮）。
- 单测 141（新增面板布局/命中 3 条）。

**已知限制**：AI 失败只在面板里显示原因；选区大于 2000 字不处理；
退格撤回只认"光标没动过"的那一次；面板打开后再改选区需要关掉重开才会重新读取。


#### M2 切片 1：笔记术语进候选（✅ 2026-11-07，ADR-0009）

目标：**笔记里的词，打一遍就出来，而且排在前面**。这是 M2 的第一块，不做目录监听、
不做自动增量，先要一条能验收的闭环。

**落地情况（2026-11-07）**：

- `extractor/build_corpus_tsv.py`（新）：terms.json + 8105 字表 → `corpus.tsv`（码 \t 词 \t 权重），
  只收 2~8 个汉字、多音字取权重最高的读音、上限 `-Max` 条
- `tools/import-corpus.ps1`（新）：`-Notes <目录>` 一条命令跑完 scan_vault → build_corpus_tsv
- `rime-server/rime-server.cc`：`load_corpus()`（启动读 `%LOCALAPPDATA%\inklink\corpus.tsv`）+
  `apply_corpus()`（查询末尾把命中的词顶到最前）+ `--review-corpus` 诊断
- 排序：语料 > 用户学习词 > librime 原序（语料最后压，所以永远第一）
- selftest 71 → 77（键归一化、置顶、去重、空表）

**实测**：测试笔记写「项目代号赤兔」，导入后打 `chitu` 第一条是「赤兔」，
打 `xiangmudaihaochitu` 第一条是「项目代号赤兔」。

**验收**：在 `C:\dsh\work\notes`（或任意 Markdown 目录）里写「项目代号赤兔」，跑一次导入，
打 `chitu` 第一条是「赤兔」；删掉语料重建后恢复原状。

**数据流**：

```
Markdown 目录 ──scan_vault.py──▶ terms.json（词 + 权重）
     └─ 拼音（8105.dict.yaml 字→音）──▶ corpus.tsv（码 \t 词 \t 权重）
          └─ 引擎启动时读入 g_corpus ──▶ query() 里 boost / 补词 ──▶ 候选
```

**为什么是引擎侧 boost，而不是改 Rime 方案**：见 [ADR-0009](adr/0009-个人语料走引擎侧boost层.md)。
一句话：合并词库试过，权重 1e9 也压不过语言模型；`custom_phrase` 试过，加载语义不透明。

**落点**：

| 文件 | 做什么 |
|:---|:---|
| `tools/import-corpus.ps1`（新） | 入口：`-Notes <目录> [-Out corpus.tsv]`；调 extractor + 拼音转换 + 写文件；打印条数 |
| `extractor/scan_vault.py` | 复用（已有增量缓存、标题/双链/标签/粗体/n-gram 权重） |
| `extractor/build_corpus_tsv.py`（新） | terms.json → corpus.tsv：字 → 音节（8105 表里同字取权重最高的读音）、停用词、子串抑制、上限 2000 |
| `rime-server/rime-server.cc` | `load_corpus()`（启动时读 tsv，和用户词库一样放在 `%LOCALAPPDATA%\inklink`）+ `apply_corpus_boost()`（语料排前、缺失补前 3 条）+ `--review-corpus` 诊断 |
| `tsf/` | 不改（语料不经过 DLL） |

**排序规则**（要能单测）：语料命中排最前（按权重），其后才是用户学习词，再后是 librime
原序；Librime 没给的语料补进前 3（沿用现有护栏）；语料不参与撤回、不受 4000 条学习上限影响。

**测试接缝**（引擎侧 `--selftest` 扩展）：

- 字→音节：`赤兔 → chi tu`、多音字按权重选（`的 → de` 不是 `di`）、`ü` 写作 `v`（和 librime 一致）
- tsv 解析：空行/注释/脏权重不崩；超 2000 条按权重截断
- 排序：语料词排第一；语料词不在 librime 候选里时插到最前；大小写与应用标记不影响
- 不参与撤回：`unlearn()` 对语料码无效

**已知取舍**：语料优先级高于语言模型（可能出"不通顺但常用"的第一条）；权重是我们自己定的，
后续可以按"实际被选中次数"回调（那是 M3 的事）。

#### P5：发布工程化（进行中，2026-11-02）

目标：任何人 clone 下来能一键复现出可发布的包，且**不再依赖开发机上那份手工攒出来的引擎目录**。

**已完成：`tools\fetch-librime.ps1`**

从 Weasel 安装包里抽 `rime.dll` 与 `rime\data`（librime 官方不发 Windows 二进制，Weasel 是官方
Windows 前端，它包里那份就是 librime 本体，x86，正是我们要的）。版本与哈希写死在脚本参数里：

```
Weasel 0.17.4   weasel-0.17.4.0-installer.exe   12,431,118 B
sha256 cf509534a8f5f8af9c98ed7cbb8f135439f145a8cbe7e50ede42bb5b5ab45c29
```

下载后校验哈希（不符就删文件重来），7-Zip 解包，按白名单裁 `data`：**90 个文件 13 MB → 15 个 4.16 MB**。
白名单依据是 schema 引用链（`luna_pinyin_simp` → `luna_pinyin.schema` → `dictionary: luna_pinyin`
＋ `dependencies: [stroke]` ＋ `import_preset: symbols/default` ＋ simplifier 的 t2s 与 opencc 词典）。

**顺手挖出来的一个坑（重要）**：Weasel 自带的 `luna_pinyin.dict.yaml` 是**繁体原版**
（`項目` 在、`项目` 不在，简体靠 simplifier 过滤），而且萌典的古籍字排得很前——拿它重建之后
`xiangmu` 出的是 `㐮㙁`，`项目` 连前 30 都进不去。

更麻烦的是：**1.1.x 线上那份好候选，其实来自一个对不上号的旧编译产物**——
`C:\inklink-engine\rime\user\build\luna_pinyin.table.bin` 是 12,713 KB、编于 2026-10-24，
而词库文件是 2025-06-04 的 962 KB。表比词库大十倍，说明它是更早那份**大词库**编出来的，
词库后来被换掉了但表没重建。也就是说今天好用的候选依赖一个陈旧文件，全新安装会明显退化。

**修法**：词库改用仓库里已有的 rime-ice 派生词库（`data\upstream\ice\base.dict.yaml`，
16.2 MB，GPL-3.0，来源与哈希见 `data\manifest.json`），再加一个只做挂载的壳：

```yaml
name: luna_pinyin
sort: by_weight
use_preset_vocabulary: false   # essay.txt 已裁掉，开着只会每次启动报错
import_tables:
  - base
...
```

换回 rime-ice 之后冷启动实测：**4.4 秒**出候选（全新 `rime\user`，含编译），
`xiangmu → 项目 | 橡木 | 香木 | 向慕`，`zhongguo → 中国`，与线上一致。

**另一个必须换的文件：`default.yaml`**

Weasel 那份的 `schema_list` 列了五六套方案，数据已经被裁掉，留着会有两个后果：每次启动刷一屏
`missing input schema: bopomofo / cangjie5 / …`，而且**默认方案会落到列表第一个（实测是 bopomofo）**，
于是打 `xiangmu` 出的是注音候选。所以 `rime-config\default.yaml`（1,258 B）只留
`schema_list: [luna_pinyin_simp]`，其余（标点、按键、`page_size`）与 Weasel 一致，由脚本覆盖过去。

**已完成：`tools\build-engine.ps1`**

把 `vcvarsall.bat x86` + `cl` 那一串手工命令脚本化，自动找 VS2022/2019 的 `vcvarsall.bat`
（找不到就查 `vswhere`），编译完可直接 `-Dest` 铺进引擎目录。

**已完成：`tools\release.ps1` 不再打包 `build\`**

`rime\user\build` 是按本机词库编译出来的产物（**22.85 MB**），带上它既让包大一倍，又会重演
上面那种"表比词库新"的悬空状态。实测全新编译只要 4.4 秒，所以不打进包。同时不再带
`installation.yaml` / `user.yaml`（里面有本机 identity）。

发布包体积：**28.65 MB → 8.87 MB**。

**已完成：GitHub Actions 出包（`.github\workflows\release.yml`）**

推 `v*` tag 或手动触发，在 `windows-latest` 上跑完整链路：`cargo fmt --check` →
`cargo clippy -- -D warnings` → `fetch-librime.ps1 -DownloadLexicon` → `build-engine.ps1` →
`deploy-local.ps1 -NoDeploy`（只构建不部署；CI 机器上没有 TSF 环境）→ `release.ps1` →
上传 zip + setup.exe + `SHA256SUMS.txt` + `RELEASE-NOTES.md`，推 tag 时挂到 Release。

`fetch-librime.ps1` 为此加了 `-DownloadLexicon`：词库缺失时按 `data\manifest.json` 里的 URL
下载 `base.dict.yaml` 并校验 SHA256（`0418d510…`，不符就删文件报错）。

**已完成：单文件安装器 `dist\inklink-<版本>-setup.exe`**

为什么必须做：`SignTool` 只能给 PE 签名，而原来的安装方式是 `install.cmd` + `install.ps1`
两个脚本——脚本签不了，就算签了用户双击的也是 .cmd。所以把「解包 + 写注册表 + 起引擎」
搬进 `installer\setup`（Rust + windows-sys + flate2，编出来 265 KB 的桩）。

载荷格式（`release.ps1` 生成、`main.rs::read_payload` 读）：
`deflate([u32 名字长度][名字][u64 数据长度][数据] × N)` + 尾部
`[u32 N][u64 起始偏移][u64 解压后长度][8 字节 "INKLNK01"]`。名字带 `pf/`（→ Program Files）
或 `eng/`（→ `C:\inklink-engine`）前缀。**没走 zip**：不想为一个解包动作引 zip 解析库，
条目名编码的历史坑也多；自己的格式两边都是我们写的。

23 个文件 / 23 MB 裸数据 → 9.11 MB 的 exe。自带 `--extract <目录>` 只解包不安装，
CI 里拿它做冒烟测试；`--uninstall` 删文件 + 清注册表。

**还没做**：代码签名（SignPath 申请，见下）、Top-3 统计（T5f）、`--uninstall` 挂进
"应用和功能"列表（现在只能命令行调）。

**签名为什么现在不花钱**：开源项目走 [SignPath Foundation](https://signpath.org/) 可以免费拿到
OV 级签名，但硬性前提是"构建能从你自己的仓库可验证"——所以上 CI 是申请签名**之前**必须做完的
那一步。买 OV 证书 $150–300/年，且 2024 起 EV 也不再即时绕过 SmartScreen，不值得现在花。

#### 修引擎学词 use-after-free（2026-12-02，导致 Excel 卡死两次）

**现象**：12-02 19:48 / 20:01，在 Excel 里打字时 Excel 卡住；WER 记录
`rime-server.exe` 两次 access violation（同一偏移 0xd54d）。引擎一死，宿主进程
每次按键都在等管道/等引擎重启，表现就是"输入法把 Excel 卡住了"。

**定位手法**（可复用）：用 `/MAP` 重编引擎 → 按 WER 的异常偏移反查落在
`std::_Tree_val::_Insert_node`；再反汇编找调用点，落到
`map<string,int>::operator[]`——正是 `learn()` 里 `logf(..., w.apps[app])`。

**根因**：`learn()` 先取 `UserWord& w = g_user[key][word]`，再 `prune_user()`。
用户词库长期卡在 `USER_MAX_CODES = 4000`（实测码数恒为 4000），每次学新词都进
prune；新词计数=1 恰好最弱，老逻辑把**刚插入的节点**删了，随后
`w.apps[app]`（operator[] 会插入）往已释放内存写 → 堆坏 → 下一次 map 插入崩。

**修复**：`prune_user/prune_pairs` 加 `keep` 参数（刚学的码不剪）+ 淘汰全局最弱；
`learn/learn_pair` 在 prune 前把计数取到栈上。顺带修"字典满时刚选的词立刻被剪掉"
的体验 bug（等于白学）。

**验证**：`--selftest` 77 项过；新脚本 `tools/stress-engine-learn.py` 用"字典序
最小的弱码"每轮强制触发 prune——旧二进制 2000 轮里 1765 次 UAF（堆未复用所以没
立刻崩），修复版 800 轮全过且新码正确保留。

#### 浮条录音格：实心方块 → 小话筒（2026-12-01）

用户反馈浮条第五格（录音）"像个图表"。原来是几个实心矩形拼的：小尺寸下糊成一块，看不出是
麦克风。改成和句号/逗号同一套 SDF 抗锯齿笔画：**空心胶囊话筒 + 下半圆托架 + 竖杆 + 底座**，
约 9.2 × 14.6 设计像素；录音中仍在右上角点一个红点（不压笔画）。`Glyph::Mic` + `arc_sdf`
新增，`麦克风的距离场内外分明` 把空腔/托架/竖杆/底座/缩放六个特征点钉死。

**顺带修掉一个真 bug**：`tools\deploy-local.ps1` 里 `foreach ($root in @('HKLM:\...CTF\TIP', ...))`
把存仓库根的 `$root` 覆盖了，导致**后面所有 `$root` 引用失效**——
`$engSrc` 变成 `HKLM:\...CTF\TIP\rime-server\rime-server.exe`，`Test-Path` 不成立，
于是"引擎同步"静默跳过；同理预热器编译也拿不到正确路径。`改了引擎、部署完还是老行为`
很可能是这条（不是没编，是压根没拷）。改成 `$tipKey` 并加注释。

#### 冷启动"开机打不出字"：不改引擎，改预热（2026-12-01，🟡 缓解只落了一半）

**现象**（2026-12-01 主人实测）：开机后第一次切到 inklink 打字，候选窗不出来、字打不出来，
等一阵才自己恢复。不是崩溃，是"卡住"。

**根因**：`rime-server.exe` 每次启动都要过 librime 的 maintenance——把词库和方案编译成 build
产物。这段期间 `create_session` 建不了会话、管道也没开；而引擎是 **DLL 在第一次按键时按需
拉起**的（`CreateProcessW` + `CREATE_NO_WINDOW`，见 `tsf\src\ipc.rs`）。所以第一次按键的等待
时间 = 整个引擎冷启动时间。全新 `rime\user` 实测 **4.4 秒**（P5 记录），本机词库更大时更久，
感知上就是"这破软件打不出字"。

**三次尝试，最后都回退了**（都在 2026-12-01 上午，同一台机）：

| 提交 | 做法 | 结果 |
|:---|:---|:---|
| `5d74086` | `join_maintenance` 扔后台线程 detach，主线程立刻建会话 | ❌ `start_maintenance(True)` 让 librime 进部署态，主线程 `create_session` 直接失败 → `return 3`，日志两次 `create session failed`，比原来更糟 |
| `8f32f71` | 干脆删掉 maintenance 整段，指望 `RimeInitialize` 用现成产物 | ⚠️ 能起、约 4 秒就绪、管道正常，但绕开的是 librime 的初始化契约，不可长期依赖 |
| `5f3c3ee` | 回退到原始阻塞式 deploy，只留注释钉住结论 | ✅ 现状（`main` HEAD 当时） |

**结论：这条路不要再试**。librime 要求 deploy 完成后才能建会话，这个契约改不动；"卡"不是
引擎的 bug，而是"开机时没人提前把它热好"。

**弹窗是怎么来的（2026-12-01 15:30 实测，进程树为证）**：

`installer\setup` 把引擎写进 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`，而
`rime-server.exe` 是 **console 子系统**（PE subsystem = 3）。登录时系统为它开控制台：

| 证据 | 值 |
|:---|:---|
| 本次开机 | 15:29:58 |
| `rime-server.exe` 启动 | 15:30:54，**父进程 explorer.exe** → 就是 Run 键拉起的 |
| 同一秒冒出的窗口宿主 | `conhost.exe` + `WindowsTerminal.exe -Embedding` |

于是桌面上多一个终端窗口常驻。`installer\install.ps1` 当年正因为"每次登录都闪一个黑框"把自启
删了——两个安装器长期互相矛盾（setup 写、install.ps1 删），谁后跑听谁的。

**已选方案：新增 2 KB 预热器 `inklink-warm.exe`（2026-12-01 已实施并实测）**

链路：`HKCU\...\Run\inklink-engine` → `C:\Program Files\inklink\inklink-warm.exe`（GUI 子系统，
自己不出窗）→ `CreateProcessW(..., CREATE_NO_WINDOW)` 拉起引擎 → 预热器立刻退出。

为什么是这条路，而不是另外三条（都试过或算过）：

| 方案 | 结论 |
|:---|:---|
| Run 直接挂 `rime-server.exe` | ❌ 就是这次弹窗的成因（console 子系统，登录开终端窗口并常驻） |
| 计划任务 `/SC ONLOGON` 挂引擎 | ❌ **实测会杀引擎**：任务拉起的引擎以 `0xC000013A`（STATUS_CONTROL_C_EXIT，控制台被回收）退出，十几分钟后就没了；`LastTaskResult=3221225786` |
| 引擎改编 `/SUBSYSTEM:WINDOWS` | ❌ `--selftest` 在 PowerShell 里不再被等待、输出会丢，CI 与手工验证全受影响 |
| **GUI 预热器 + `CREATE_NO_WINDOW`** | ✅ 与 TSF DLL 首次打字时的拉起方式完全一致（那条路已跑几个月），引擎零改动 |

预热器还做了两件必须做的事：先探 `\\.\pipe\inklink-engine`（活着就直接退出，**绝不起第二个引擎**），
以及把三个标准流都指向 NUL（不继承预热器句柄，否则父进程一退出引擎会收到控制台关闭事件）。

**改到的地方**：

| 文件 | 改动 |
|:---|:---|
| `warm/`（新 crate） | `inklink-warm.exe`：读 `HKLM\SOFTWARE\inklink\EnginePath`，探管道，`CREATE_NO_WINDOW` 拉起，写一行 `%LOCALAPPDATA%\inklink\warm.log` |
| `installer\setup\src\main.rs` | Run 写预热器路径；卸载时删 Run 值（改用 `RegDeleteValueW`，以前写空 REG_SZ 会留残值）+ 删旧任务 |
| `installer\install.ps1` | Step 5 改为写 Run → 预热器 + 删旧任务；顺手补 UTF-8 BOM（之前没有，PS 5.1 按 ANSI 读中文） |
| `installer\uninstall.ps1` | 删 Run 值 + 删旧任务 |
| `tools\deploy-local.ps1` | 编预热器、拷到安装目录、写 Run、删旧任务 |
| `tools\release.ps1` | 打包前编预热器并放进 payload（CI 走的就是它，所以发布包自动带上） |
| `tools\version.ps1` / `.gitignore` | 版本号同步 `warm/Cargo.toml`；忽略 `warm/target/` |

**实测（本机，当次跑出来的）**：

1. 引擎不在 → 用 explorer 拉起预热器（模拟登录，脱离当前会话进程树）→ 8 秒后
   `rime-server` pid 起来、`MainWindowHandle=0`、没有多余的 `WindowsTerminal`，
   `warm.log` 记到 `warm: spawned -> C:\inklink-engine\rime-server.exe`。
2. 管道通：`Invoke-InklinkEngineAlive` = true，`nihao → 你好 | 拟好 | 利好`。
3. 引擎在跑时再跑预热器：探到管道直接退出，不会起第二个（逻辑见 `engine_alive()`）。
4. `installer\setup` 与 `warm` 都 `cargo build --release` 通过（离线，用本地缓存）。

**还没验证的（别当已完成）**：

- **重启实测**：登录 → 不碰键盘 30 秒 → 打 `nihao` 直接出候选、桌面无任何窗口。
- 已发出去的 2.2.26 安装包仍是旧行为（Run 写引擎），要等下个版本才把这条修给同事。

**不做什么**：不删 `start_maintenance`；不改 `/SUBSYSTEM:WINDOWS`（会破坏 `--selftest` 在
PowerShell 里的输出与等待语义）；不在 `DllMain` 里起线程（ADR-0006）；不自建常驻守护进程。

### 纠错探针怎么工作（2026 10 27）

放在 **C++ 引擎侧**（`rime server/rime server.cc` 的 `query()`），不是 DLL 侧：一次管道往返就能把
所有变体探完，DLL 侧做的话每个变体都要一次 IPC（2–5ms × 8，超 50ms 预算）。协议没变，DLL 不用动。

触发条件是三层筛子，正常输入零开销：

| 输入状态 | 例子 | 行为 |
|:   |:   |:   |
| 整串能切成完整音节 | `xiangmu` / `jintian` | **一个探针都不发** |
| 末尾音节只打了一半 | `zheg` / `xiangm` / `shiq` | 不插手：librime 的前缀匹配本就对，插手会把「项目」换成「向」 |
| 中间多/错/换位一个字母 | `zhemge` / `niihao` / `nihoa` / `jintain` | 生成变体 → 查 → **纠错结果排最前** |

变体按可能性生成并排序：① 删相邻重复字母 ② 相邻换位 ③ 删任意一个字母；每个变体必须先
`is_full_pinyin()` 通过才去查 rime（所以 `github`/`vscode` 这种英文词一个变体都产不出来）。
同一族的变体再用 `variant_score()` 排序——惩罚"需要单字母音节"的切分，`nihoa` 的 `nihao`
（ni+hao）因此排在 `nioha`（ni+o+ha）前面。

兜底：不像拼音的输入，英文原样紧跟纠错结果第二位（`update` 这种"恰好差一个字母就是合法拼音"
的英文词仍然一眼能看到），不像拼音又没有纠错结果时（`github`）原样排第一。

明确不做：插入字母、混淆集替换（模糊音已覆盖）、编辑距离 2。

**Shift 组合键不再误切英文**（2026 10 28 修）：`Shift+=`（`+`）、`Shift+ `（`_`）在空闲态**不认领**（交给应用原样插入半角），于是 TSF 不调 `OnKeyDown`，`shift_used` 一直是 `false`，松开 Shift 就被 `OnKeyUp` 当成"单击切换中英文" —— 用户实测"按了 Shift+加号减号之后切不回中文"。修法：把"这次按键是 Shift 组合键"的判断提到 `OnTestKeyDown`（`is_shift_chord(vk, shift, ctrl_alt_win)`，排除 Shift 本身与 Ctrl/Alt/Win 快捷键），`OnKeyDown` 里再记一次做双保险。**教训**：凡是"根据按键序列推断意图"的状态，都要在最早的那个回调里记，不能挂在"认领之后才走"的路径上。

**鼠标点候选 + 数字后面的半角标点**（2026 10 28 修）：用户实测两个问题 ——「待选的文字我想用鼠标去点击会直接留下英文而不是中文」和「输入数字之后打的。会是.而不是。」。
  鼠标：根因不是"没实现点击"，而是**实现成了点击穿透**（`WM_NCHITTEST  > HTTRANSPARENT`），点候选等于在文档里点了一下，组合串被打断、拼音原样留在文档里。改法：窗口自己收 `WM_LBUTTONDOWN`，`hit_index()` 把窗口坐标换成候选下标（整格可点，含序号那一小块），`hide()` 之后通过 `set_click_handler` 存下的函数指针回调 `lib.rs` 的 `handle_cand_click()` —— 上屏必须走编辑会话，只能在那边发。和空格/数字键走的是同一个 `apply_pick()` + `finish_pick()`，所以分段上屏、学习、撤回标记全都一致。
  标点：`。` `，` `：` 在数字后面应该是半角（`3.14`、`1,000`、`10:30`）。按键线程看不到文档内容，所以新增 `EditAction::InsertPunct(全角, 半角)`，由编辑会话里的 `preceding_char_is_digit()` 用 `ITfRange::ShiftStart( 1)` + `GetText` 读光标前一个字符再决定（读完 `Collapse(TF_ANCHOR_END)` 把光标放回原处）。有选区时直接算"不是数字"，反正接下来是整段替换。
  顺带把 `Insert` 分支里的插字逻辑抽成 `insert_at_caret()`，两个分支共用（含 `SendInput` 兜底）。

**测试能力现状**：

  有：`cargo test` 54 个单测（按键认领、标点映射与引号交替、半角符号不转换、数字后半角标点、Shift 组合键不误判单击切换、拼音切分、分词边界归一、分段上屏消耗字母数、误选撤回与整句撤回的记账、整句上报门槛、候选窗上下翻与贴边、候选窗点击命中格、注入退格按次数放行与过期）
  有：`rime server.exe   selftest` 32 项引擎侧断言（`utf8_char_count` / `strip_separators` /
  `normalize_boundaries` / `split_lengths` / `learn_key` / `should_learn` / `boost_score`），纯 ASCII，不初始化 librime
  有：`tsf/test/test harness.cc` GUI 自动化测试台（需要交互式桌面，agent 抢不到焦点）
  有：`tools/engine pipe.ps1`（`Invoke InklinkQuery`）直连引擎管道，纠错/模糊音/学习都靠它回归
  缺：端到端验证（TSF 是否真把字符插进应用）只能人工测；个人词库的学习效果目前靠管道手工上报验证

**一个教训**：`/` 当初映射成全角 `／`，技术上对（微软拼音如此），但视觉上和 `/` 无法区分，
用户以为没转换。这类"看不出差别"的映射应优先选用户能感知的，而不是照搬某个实现。

## 纠错

**已完成（2.0.7，DLL 侧轻量容错）**：拼音串切不成音节时生成变体再查 ——

- 相邻换位：`nihoa` -> `nihao`
- 删 2~3 个连续字母：`shihikan`（`hi` 不是音节）-> `shikan`
- 顺序：换位优先，其次删；每类最多 6 个变体；只有整串切不成音节时才触发
  （正常拼音零开销）
- 测试：`tests::容错_删换补`（全套 158 项）

**补音节为什么在这一层做不了**（先记下来，避免再走弯路）：
`shikan` 本身就是合法切分、会正常出候选，输入法无从得知用户想打的是
`shishikan`（试试看）。这类"少打一个音节"只能在**候选层**纠：拿到候选后
按编辑距离 / 共现重排，或交给 Rime corrector。2.0.6 里写过的"补重复音节"
分支对合法输入永远不触发，已删掉。

**要做（正经版，候选层）**：

- 补音节：打 `shikan` 时让「试试看」出现在首屏合理位置（需要 Rime corrector
  或自建纠错表）
- 候选重排：纠错候选按用户历史 + 个人语料加权
- 验收：`shikan` 能出「试试看」；`shihikan` / `nihoa` 保持现状；正常拼音
  首屏速度不受影响

## M3：AI 实体（切片 1、2 已完成，2026-11-24）

设计见 [ADR-0010](docs/adr/0010-AI实体走本地抽取与引擎侧boost.md)。切片顺序：

| 切片 | 内容 | 状态 |
|---|---|---|
| 1 | 规则抽实体（设置窗）+ entities.tsv + 引擎 `apply_entities()` 候选 boost | ✅ 2026-11-24 |
| 2 | 联想条接 entities-next.tsv（上屏实体词后给属性/关联词） | ✅ 2026-11-24（靠显式 `实体.md` 的 `A -> B`） |
| 3 | 可选：本地 Ollama 增强抽取（默认关，显式开启才联网到 127.0.0.1） | ⬜ |

优先级链：**用户亲手选过 > 实体 > 语料 > 语言模型**。

**验收（两条都实测通过，2026-11-24）**：

| 场景 | 结果 |
|:---|:---|
| 笔记写 `项目代号：赤兔` / `负责人：张三`，打 `chitu` | 候选第一位是「赤兔」（`吃土 / 赤土 / 驰突 / 此图` 在后面） |
| `实体.md` 里写 `赤兔 -> 张三`，上屏「赤兔」后问联想 | 协议 v9 返回「张三」在第一位（权重 900） |

**抽取规则（写在代码里，别擅自放宽）**：只认 `键：值` 键值对（键必须在 `ENTITY_KEYS` 里）、
以及笔记根目录 `实体.md` 的 `词 = 类型` 和 `A -> B` 关系行。正文里顺口提到的词**不收** ——
宁可少抽，也不往候选里塞垃圾（引号/表格试过，噪声太大）。

**为什么联想只认 `实体.md`**：本机实测 44 篇真实信息稿里，键值对一条实体都抽不到；
自动建的"同段共现"边会把不相干的词串起来。显式表是零噪声的，且用户自己可控。

## M5：语音（输入 / 记录 / 整理）

> 立项：2026-11-25，⬜ 未开工。需求来自用户：希望像讯飞那套一样，能"说话出字"、能把录音转成文字、能把转写整理成纪要。

**为什么加**：输入法只解决"手打"。中文写作里还有大量"说出来的内容"——会议、口述、采访。
讯飞那套（离线录音 / 会议纪要 / 转写整理）验证了需求存在，但它的代价是**上传云端**。
inklink 做同一件事的差异点还是那三条价值观：**离线、默认不联网、只读我自己的音轨**。

**边界（先划死，防范围膨胀）**

| 做 | 不做 |
|:---|:---|
| 按住热键说 → 本地识别 → 直接上屏（输入法本分） | 不做**云端 bot 代听**（见 M5.5：一键入会只在本机做） |
| 长录音 → 本地转写 → 存成本地 Markdown | 不做屏幕录制 |
| 转写稿 → AI 整理成纪要 / 要点 / 待办 / 思维导图（可选，走现有 P4 通路） | 不做"人工精转"这类外包服务 |
| 音频与转写只存本机 | 不做音频云存储 / 跨设备同步 |

**三条能力（对应截图里的东西）**

1. **语音输入（M5.1）**——按住热键说一句，松开上屏；浮条显示「听…」状态。
   识别在独立进程里跑，**绝不阻塞按键路径**。
2. **语音记录（M5.2）**——点「开始录音」→ 长音频 → 本地转写 →
   自动存 `%LOCALAPPDATA%\inklink\voice\2026-11-25-0930.md`（时间戳分段，wav 可选保留）。
   产物直接能被 M2 语料和 M3 实体抽取吃到，形成闭环。
3. **语音整理（M5.3）**——对一份转写稿点「整理」→ 摘要 / 要点 / 待办 / Mermaid 思维导图。
   **只有用户显式开启 AI 才可用**，否则按钮置灰（沿用 AI 默认关的规则）。

**切片顺序**

| 切片 | 内容 | 依赖 | 状态 |
|:---|:---|:---|:---|
| M5.0 | ADR-0011：ASR 选型 + 进程边界（模型不进 DLL） | — | ✅ 2026-12-02：`docs/adr/0011`，sherpa-onnx + SenseVoice int8 + `inklink-voice.exe`；真实会议与 TTS 双材料打样 |
| M5.1 | 语音输入：热键 + 采集 + 流式识别 + 上屏 | M5.0 | 🔸 **省电档已验证可用**（14M int8 29.5MB：干净语音 100%、113MB、实时 0% 落后；会议场景 73% 仍归 SenseVoice，见 ADR-0011）。inklink-voice.exe 的 `mic`/`listen` 与浮条「语音上屏」已通（partial 实时出字、final 上屏）。2026-12-31 已接全局按住听写，待真实麦克风及宿主验收（见下） |
| M5.2 | 语音记录：录音 + 长音频转写 + Markdown 落库 | M5.1 的识别内核 | ✅ **转写内核 = inklink-voice.exe**（2026-12-02：设置窗优先调 voice.exe，Python 降兜底；--archive/--status 协议与 py 一致；30 分钟 71s/RTF 0.039 实测；NewMeeting 落点端到端演练通过）；**模型下载器 2026-12-13 UI 化**（设置窗「语音」页 + `fetch-model`/`check-model`，见下节） |
| M5.3 | 语音整理：转写稿 → 纪要 / 要点 / 待办 / 思维导图 | M5.2 + P4 AI 通路 | ⬜ |
| M5.4 | 说话人分段（本地 diarization） | M5.2 | ⬜ 先不做，等前三条稳定 |
| M5.5 | ~~**一键入会**：链接/会议号 → 唤起客户端 → 自动听记~~ | M5.2 | ❌ **2026-12-21 撤除**（用户拍板）：邀请解析/入会/排期听记全删，`meeting/` crate 一并删除；录音与转写保留在设置窗「语音」页 |
| M5.6 | 麦克风 + loopback 双路混音（"我自己说的话"也进纪要） | M5.5 | ⬜ 增强项 |
| M5.7 | 云端 bot 代听（无客户端入会） | — | ❌ 明确不做 |

**M5.1 按住听写（2026-12-31，已部署 VMware x64 调试包，待桌面与真人验收）**

- 设置 → 语音 → 按住听写。缺省关闭，允许 F1–F11、F13–F24。按住期间只更新浮条预览，松开后向原文档提交一次，Esc 取消。
- 测试沿用按键处理、配置默认值与合法范围的接缝。界面和麦克风按以下清单手测。
- [x] 在指定 VMware 开发机安装并验证后台通路。修复 Windows PowerShell 5.1 下旧预热任务不存在导致安装中止的问题。安装自检 13 项、引擎自检 77 项通过，微软拼音保留，x64、x86 COM 加载成功。按住听写新功能仅部署到 x64。
- [x] 14M 模型就绪，未按键及非法按键行为符合预期。已在开发机用 `listen` 完成 9 组实时模拟和 23 组静音长度对照。在上屏前的定稿文本中复现漏字、重字，详见 HANDOFF。
- [ ] 记事本、浏览器、VS Code 中测试按住说两句、重复同一句、短按、松键尾音。核对无重复上屏、延迟 ≤ 1.5 秒及普通话准确率。
- [ ] 断句后按 Esc、切换窗口或输入法、重新打拼音，确认不写入旧结果。测试关闭、换键、冲突、缺模型及进程异常退出，确认无残留录音、拼音照常。
- [ ] 复测浮条原麦克风入口，检查设置页在 100% 和 125% 缩放下的显示。

**技术选型（ADR-0011 待写，结论已基本收敛）**

**模型用 FunASR 家族，运行时用 sherpa-onnx（ONNX 导出）**：
FunASR 是阿里开源的识别全家桶（Apache-2.0 / MIT，可商用），中文 CER 约 2–8%，
明显好于 whisper large-v3 的中文 10–20%；而 sherpa-onnx 提供 C API / Rust 绑定，
让我们**不需要在用户机器上装 Python / torch**，正好符合"发布物只含 Rust + C++"的约束。

| 层 | 模型（ModelScope id） | 作用 | 体积 |
|:---|:---|:---|:---|
| 语音输入（标准档） | `iic/speech_paraformer-large_asr_nat-zh-cn-16k-common-vocab8404-online` | 流式 Paraformer（chunk 200–300ms） | 中（~200 MB） |
| 语音输入（省电档） | `sherpa-onnx` 的 `streaming-zipformer-zh-14M`（int8） | 14M 参数流式，专为低端 CPU 设计 | **~25 MB** |
| 录音转写（离线精转） | `iic/SenseVoiceSmall` | 高准离线识别（含情感/事件标签） | 小 |
| 断句 | `iic/speech_fsmn_vad_zh-cn-16k-common-pytorch` | VAD 切句，长音频必备 | 极小 |
| 标点 | `iic/punc_ct-transformer_zh-cn-common-vocab272727-pytorch` | 补标点，转写稿可读性 | 极小 |
| 说话人（M5.4） | `iic/speech_campplus_sv_zh-cn_16k-common` | 声纹 embedding，分离 A/B/C | 小 |

**为什么不用现成的三个备选**：

| 方案 | 否决理由 |
|:---|:---|
| Windows `Windows.Media.SpeechRecognition` | 依赖系统语音包，中文离线质量不稳，长音频不友好 |
| whisper.cpp | 非流式、长音频慢、中文准确率一般 |
| 纯 sherpa-onnx 自带英文模型 | 中文不行；我们真正要的是 FunASR 的中文模型，sherpa-onnx 只是运行时 |

**模型分发**：按 `data/` 的老规矩，**不进 git**，作为可选资源包下载；首装不下载，
用户点「启用语音」才拉取（和词库资源包同一套发布方式）。模型缓存**默认放
`%LOCALAPPDATA%\inklink\models\`**，不要写进 C 盘家目录（开发期踩过：ModelScope
默认缓存在 `~\.cache\modelscope`，FunASR 全家桶 2–3 GB 悄悄吃掉系统盘）。

**成本对照（为什么坚持本地）**：讯飞听见零售约 **19.8 元/小时**；阿里百炼 Paraformer
0.288–0.6 元/小时、火山豆包 ~1–2、腾讯云 ~0.8–1.5。看着便宜，但**语音是最私密的数据**，
按本项目铁律三，默认路径必须是本地；云 API 只能作为用户显式配置的可选备胎。

**硬约束**

- 铁律二升级版：**ASR 绝不进同步路径**。识别放到新进程 `inklink-voice.exe`，
  DLL 只负责热键和上屏；识别进程挂了，拼音输入必须完全不受影响。
- 铁律三：**默认不联网**。识别全程本地；只有 M5.3 整理会用到 AI 端点（用户自己配的），
  且必须显式点按钮。抓包验证"没开 AI 时零网络请求"。
- 麦克风只在「按住热键」或「点了录音」时打开，不做常驻监听；浮条要有明确的录音状态指示
  （这点比什么都重要——用户最怕"输入法在偷听"）。
- 磁盘：默认保留 30 天且总量 ≤ 2 GB，超了先删最老的 wav（md 永远留着）。
- **不逆向、不内嵌任何商业客户端**：讯飞听见解包过 —— 它本地只有采集/编解码，
  识别 100% 在云端。我们要的是能力，不是它的二进制。

**ASR 打样结论（2026-12-02，sherpa-onnx 替换 PyTorch）** → 详见 [ADR-0011](docs/adr/0011-ASR用sherpa-onnx与独立语音进程.md)

同一段 30 分钟真实会议 + 一段 TTS 干净语音（有标准答案），只换运行时：

| 对比 | 结果 | 结论 |
|:---|:---|:---|
| int8 vs fp32 | 字符一致率 **100%**，速度相同（RTF 0.025 vs 0.026） | 用 int8，**239 MB 就够**，不必为 937 MB 付代价 |
| sherpa vs PyTorch（TTS 干净语音） | 一致率 **100%**，对标准答案都是 92/96 字，差的 4 字全是 ITN 把"十二月十号"写成"12月10号" | 运行时替换不掉点 |
| sherpa vs PyTorch（真实会议） | 一致率 **94.9%** | 差在专名/同音字/碎句边界，两边在同样难点分歧，无系统性劣化 |
| 速度 | 30 分钟音频 45–100 s（RTF 0.025–0.055） | PLAN 要求 ≤3 分钟，**最慢档也达标** |
| 内存 | 峰值 **857 MB 是地板**（2 线程也降不下来） | 4 GB 机器吃紧；`inklink-voice.exe` 必须压到 ≤500 MB 才算能在弱机默认开 |

调参比换模型更值钱：VAD `min_silence` 从 0.35 → 0.8 秒，一致率 92.4% → 94.9%
（切太碎会让每段缺上下文，同音字更容易选错），代价是 45 s → 83 s。

打样脚本：`tools/probe-asr-sherpa.py`（跑 sherpa）、`tools/compare-asr.py`（算一致率），
只做回归工具，不进发布物。模型在 `C:\dsh\work\models\sherpa\sensevoice\`（int8 239 MB +
fp32 937 MB + silero_vad 0.6 MB），取自 hf-mirror（GitHub Release 直连只有 30 KB/s）。

**还没接的**：标点。SenseVoice 本身不出标点，现在 Python 链路靠 `ct-punc` 补；M5.2 要接
sherpa-onnx 的 `OfflinePunctuation`，否则转写稿可读性明显不如现在。

**ASR 实测对比（2026-11-29，用用户真实会议录音 30 分钟 / 44.1kHz 单声道）**

| 模型 | 输出语言 | 30 分钟耗时 | 实时因子 | 结论 |
|:---|:---|:---|:---|:---|
| faster-whisper `tiny` | 繁体，复读严重 | — | 0.34（2 分钟样本） | ❌ 不能用于中文会议 |
| faster-whisper `small` | 简体混杂，仍复读 | — | 0.83（2 分钟样本） | ❌ 勉强可读，错得太多 |
| **SenseVoiceSmall + fsmn-vad** | **简体、可读** | **24.8 s** | **0.014**（纯推理 4.6 s ≈ 0.003） | ✅ **选它** |

- 两个 whisper 模型都出现"好，好，好…"式复读（静音段幻觉），加了 `condition_on_previous_text=False`、
  `initial_prompt=简体` 也没救；SenseVoice 用 fsmn-vad 断句后基本没有。
- SenseVoice **自带断句**，外挂 `ct-punc` 反而把标点重复量化（`？？`、`，，`），所以**不挂标点模型**。
- 它会在文本里插表情/事件标记（`😊😷🎼`），后处理按 Unicode 类别 `So` 过滤掉。
- 领域词错误（`新入网→新路网`、`预埋→预买`、`嘉禾→嘉产`、`细分→西风`）**正是 M2 语料 / M3 实体该补的**：
  转写稿进 `terms.txt` / 实体表后，下一轮识别和候选都能受益。
- 探针脚本：`tools/asr-whisper.py`、`tools/asr-sensevoice.py`（开发验证用，不进发布物）。

**两层流水线（关键设计，别合并）**

| 层 | 什么时候跑 | 用什么 | 产物 |
|:---|:---|:---|:---|
| **实时层** | 按住热键 / 会议进行中 | 流式 Paraformer（轻） | 光标处草稿字、wav 落盘 |
| **离线层** | 松手 / 散会后按需拉起 | SenseVoice + VAD + 标点 | 高准逐字稿（带时间戳） |
| **理解层** | 用户点「整理」 | 现有 AI 通路（本机或自填端点） | 摘要 / 要点 / 待办 / 思维导图 |

判断标准一句话：**"信息在说话瞬间就要看到" → 实时；"值得事后精加工" → 离线**。
实时层故意做糙（它是字幕，不是档案），也不加载任何大模型 —— 省下来的资源留给识别本身。

**资源预算与串行纪律**

- 目标用户多数**没有独显**：M5.1 / M5.2 必须能在 **CPU 上跑**（8 核笔记本实时因子 < 1，
  即边说边出字）；GPU 只作为加速，检测到就加速，检测不到不许拒绝启动。
- **任何时刻只加载一层**：实时层和离线层不并存（先卸再装），整理层必须等 ASR 卸载后
  才拉模型。这条纪律在 16 GB 显存的机器上都成立，在没有独显的机器上更是唯一活路。
- 空闲 60 秒自动退出识别进程，显存/内存归零；浮条和设置窗都要能显示"当前在听/已停"。

**开发期环境备忘（做 ADR-0011 验证时一定踩到）**

- 模型缓存默认写家目录（`~\.cache\modelscope`）。FunASR 全家桶 2–3 GB 会悄悄吃掉系统盘，
  实验前先设 `MODELSCOPE_CACHE` / `HF_HOME` 指到大盘；
- 实验环境用 `uv venv --python 3.11`（FunASR / torch 在 3.13 上没验证过）；
  本机 `pip` 和 `python` 可能指向两个解释器，一律用 `python -m pip` 或 `uv pip`；
- `funasr` 主包能装，但 `pynini`、部分 `kaldiio` 在 Windows 没有预编译 wheel ——
  主线（SenseVoice + vad + punc + cam++）**不依赖**它们，装不上先跳过，别在这卡住；
- 模型权重走 ModelScope 国内镜像，别直连 HuggingFace；
- **官方"2 小时会议几十秒出稿"是宣传口径**，第一次实测必须自己计时，别拿它当验收。

**按机器分档（"同事电脑很差"怎么办）**

结论先给：**能做，而且不做"统一规格"**。社区里已有人把中文流式模型压到
14M 参数、25 MB，官方口径是"专为 Cortex-A7 设计"，树莓派 4B 上 RTF 还能压到 0.8 以下
（见下面的对照表）。所以我们按机器分三档 + 一个"不装"档：

| 档位 | 判定（启动时探测） | 实时层 | 离线精转 | 预期体验 |
|:---|:---|:---|:---|:---|
| **省电档** | CPU ≤ 4 核 或 内存 ≤ 8 GB 或 无 AVX2 | zh-14M 流式（25 MB） | 不启用长录音；短句用同一模型 | 松手出字，标点靠规则补 |
| **标准档** | 主流 4–8 核 / 8–16 GB | Paraformer streaming（~200 MB） | SenseVoiceSmall（CPU 8 线程约 20× 实时） | 边说边出草稿；会后精转 |
| **性能档** | 检测到独显（≥ 4 GB 显存） | 标准档 + GPU 加速 | SenseVoice + 说话人分离（cam++） | 开会边听边出、散会几十秒出稿 |
| **不装档** | 用户不点「启用语音」/ 内存 < 4 GB | — | — | 与现在完全一样，**零开销** |

三条实现纪律：

1. **模型按需下载、按档下载**：首装不带任何模型；点「启用语音」时先探测本机，
   给一句"你的机器建议用省电档（25 MB）还是标准档（200 MB）"，用户可改。
2. **随时可降档**：设置里能手动切档，切档=卸载当前模型再加载另一个；切到"不装"就删干净。
3. **失败即降级**：实时层启动失败或跟不上（RTF > 1）自动退到"松手后整句识别"，
   再失败就提示"这台机器跑不动实时字幕，只做会后转写"，**绝不允许把输入法拖卡**。

**社区同类项目对照（2026-11-25 查，用来定选型和抄思路）**

| 项目 | 它怎么做的 | 我们能借鉴 / 要避开 |
|:---|:---|:---|
| [水杉输入法 MSIME](https://github.com/metasequoiaime/MSIME-Windows)（开源，纯 TSF） | 输入法内置语音：默认豆包**云端**流式，也支持本地三种模型（中英流式 / 快速整句 / 高精度）；上屏可选 TSF / SendInput / `Ctrl+V`；支持 inline 预编辑 | **直接证明"TSF 输入法里做语音"可行**；inline 预编辑（识别中的字直接显示在输入框）值得抄。差异：它默认走云端，我们默认全本地 |
| [CapsWriter-Offline](https://github.com/HaujetZhao/CapsWriter-Offline)（Windows，本地） | 客户端 + 服务端两进程，按住热键说话；模型可换（FunASR 旗舰约 2 GB 内存，另有更省内存的 Fun-ASR-Nano） | 两进程架构和我们 ADR-0006 同思路；"模型可换 + 低配备选"正是分档的依据 |
| [sherpa-onnx zh-14M](https://github.com/k2-fsa/sherpa-onnx) 流式中文模型 | 14M 参数、约 25 MB，官方定位就是低端设备；有人实测树莓派 RTF < 0.8 | **省电档的底气**：连树莓派都能实时 |
| [SenseVoiceSmall GGUF](https://huggingface.co/FunAudioLLM/SenseVoiceSmall-GGUF) | llama.cpp 运行时，CPU 8 线程约 20× 实时，中文 CER 8.01%（whisper.cpp 22–31%） | 离线精转的效率依据；同时也给了"不装 torch 也能跑"的路径 |
| Windows 自带语音（Win+H） | 系统内置，中文中等，专名/长句错字多，多数情况依赖在线 | 兜底可以提一句，但不能当主力 |

**我们的差异点**（写进选型，避免做成第二个水杉）：**默认全本地 + 按机器分档 + 转写产物直接进
语料/实体管线**。

**模型下载器（M5.2 收尾，2026-12-13）**

发布包**不带模型**（30 MB + 229 MB 进包等于逼所有人下），所以新装机器上点浮条麦克风
原本是没反应的 —— 这三段补的就是那个空档：

| 零件 | 位置 | 干什么 |
|:---|:---|:---|
| `fetch-model <dictation\|meeting\|all>` | `inklink-voice.exe` | WinHTTP 下载（断点续传 + 大小校验），落到 `%LOCALAPPDATA%\inklink\models\<档位>` |
| `check-model` | 同上 | 每个档位一行机器可读结果：`ready\|档位\|字节` 或 `missing\|档位\|缺的文件` |
| 「语音」页 | 设置窗（第 7 页） | 两档各一行状态 + 下载按钮 + 进度行 + 模型目录；进度读 `model.status` |

设计要点（都是踩过才知道的）：

- **下载放独立进程**：点完下载可以立刻关设置窗，下载继续 —— 子进程不跟着窗口死。
- **不引 reqwest**：voice 栈的铁律是不进重依赖；`winhttp.dll` 系统自带，TLS / 系统代理 /
  重定向全归它管（`voice/src/net.rs`，约 300 行含测试）。
- **服务器忽略 Range 要重下**：`python -m http.server` 对 Range 请求照样回 200，这时若把新
  内容追加到旧 `.part` 后面，会得到一个**大小翻倍**的坏模型。代码里 200 + 已有分片 → 先删再下。
- **大小写死**：模型下坏了不报错、加载时才发现形状不对最难查，所以每个文件都写着实测字节数。
- **就绪检查认两处**：`%LOCALAPPDATA%\inklink\models\…` **或** 安装目录 `models\…`
  （`deploy-local.ps1` 就是这么装的）。只查前者会让本机显示「未下载」，用户白点一次 229 MB。
- **缺 VAD 不再致命**：`silero_vad.onnx` 只有 632 KB 但也要 632 KB 的网。没有它时引擎退化成
  定长 18 秒切段（`split_fixed`），转写照出，只在块边界处略差 —— 换掉「点了报错」。
- **标点不进档位**：SenseVoice 自己就出标点，再挂 `ct-punc` 只是多下几十 MB。
- **进度用的总长只信写死的那份**：真机续传时服务器回的 Content-Range 里抠出过比实际小一位的数，
  进度条会显示 900%+。现在 `models.rs` 显示时优先用表里的字节数。

验证（2026-12-13，本地 Range 服务器 + 本机真实音频）：

| 场景 | 结果 |
|:---|:---|
| 全量下载 4 个文件 | 30,975,688 字节，`check-model` → `ready\|dictation\|30975688` |
| 断点续传（预置 5 MB `.part`） | 服务器日志 `start=5242880`，续完 md5 与原文件**一致** |
| 服务器不认 Range（回 200） | 丢弃分片重下，md5 一致、大小没翻倍 |
| 源文件被换成 1 MB | 报「大小不符：下到 1048576 字节，应该是 21621684」，退出码 3，不落坏文件 |
| 会议档 VAD | 安装目录有就复制（不花流量）；整台机器都没有时只警告、退出码 0 |
| 无 VAD 转写 | 同一段 28.3 s 语音：VAD 5 段 / 定长 2 段，**都是 107 字、内容一致** |

**真网验证（2026-12-13 深夜，断网六天后网络恢复，一次做完）**

| 项 | 结果 |
|:---|:---|
| URL 与字节数 | `tools/verify-model-urls.py` 逐个发 Range 请求：7 个文件全部 206/200 且总长与表里一致 |
| 听写档整体 | 真下 30,975,688 字节（2m45s，hf-mirror 当晚约 190 KB/s），`check-model` → ready |
| VAD | `csukuangfj/vad/silero_vad.onnx` 1,807,522 字节 4.7s 下完；喂给引擎转写同一段语音，切段与安装包那份 632 KB 导出**结果一致** |
| 设置窗内 | 点「下载」→ 进度行 31%/83% 实时刷新、按钮置灰、关窗继续；下完显示「下载完成。」 |

> 踩过的坑：先猜的两个 VAD 地址（SenseVoice 仓库根目录、`sherpa-onnx-vad-silero`）**全是 404**。
> 「看着应该存在」的 URL 必须真发一次请求 —— 这就是这个校验脚本存在的理由。

**设置窗视觉重做（2026-12-14）**

原来的设置窗是"顶部一排 BS_PUSHLIKE 页签 + 绝对坐标铺控件"，用系统默认宋体 9pt、
按钮灰当 STATIC 背景，八个页签挤在 600px 里。用户给了一句"有点简陋，不美观"。

现在：**左侧 212px 导航栏 + 白色内容区 + 卡片分组 + 底部固定操作区**（840×620），
颜色/字号收进 `settings/src/theme.rs`，按钮自绘，输入框是"无边框 EDIT + 父窗口画 1px 圆角框"。

| 项 | 值 |
|:---|:---|
| 品牌色 | `#062657`（沿用浮条 `PALETTE_LIGHT.accent`），主按钮填充 + 选中项强调条 |
| 字阶 | 20 / 15 / 14 / 12 四级，字重只用 400 与 600 |
| 中性色 | 侧栏 `#F7F7F9`、卡片与内容 `#FFFFFF`、卡片边 `#E7E7EC` |
| 控件边 | `#8A8A93`（白底 3.24:1，过 WCAG 1.4.11；第一版用 `#D9D9E0` 只有 1.4:1，等于没画边） |
| 圆角 | 卡片 8、控件 6（GDI 无抗锯齿，半径再大边缘就是锯齿） |

三处非视觉的改动：

- **AI 供应商从下拉框改成两个单选**。原生 COMBOBOX 在这个面板里最像"上个时代的控件"，
  而且它只有两个取值；顺带把 `combo_sel()` / `CB_*` 那一串依赖删了。
- **加了 `installer/inklink-settings.exe.manifest`**（外部清单，文件名必须逐字等于 exe 名 + `.manifest`）。
  没有它，复选框是 Win95 那个黑色大对勾、滚动条是 3D 槽 —— 和自绘部分放在一起非常割裂。
- 三个脚本（deploy-local / release / install）都带上这个清单；`release.ps1` 缺它会直接报错。

两个 Windows 坑（都会表现成"控件凭空消失"，各踩一次）：

1. 窗口必须带 `WS_CLIPCHILDREN`。父窗口在 `WM_PAINT` 里铺白底，没有这个标志会把子控件盖掉；
   开视觉样式后子控件是延迟绘制的，症状就是"所有文字和按钮同时消失"。
2. 切页必须 `RedrawWindow(RDW_INVALIDATE|RDW_ERASE|RDW_ALLCHILDREN|RDW_UPDATENOW)`。
   各页在同一个位置叠着各自的控件（标题、说明、底部「生效时机」矩形完全重合），
   只 `InvalidateRect` 时系统认为"这块没变"而跳过，症状是文字随机消失、切回去又出现。

**评审后的第二遍（同日）**：让一个独立评审 agent 只看截图、不看我的自评，挑出来的问题逐条修了：

- **P0 自绘按钮没有键盘焦点态** —— Tab 走一圈界面上毫无变化。现在 `ODS_FOCUS` 时内缩 3px 画焦点环
  （主按钮白环、其余品牌色），导航项也有。用 PostMessage 连按 Tab 截图验证过。
- **控件描边在 125% DPI 下被稀释** —— 本机是 125%，DPI 非感知的窗口被系统按 1.25 倍拉伸，
  1px 线摊到两行、颜色变浅，#8A8A93 实测掉到 2.57:1。两步改：边改成 `FillRect` 四条实心边
  （GDI 的 1px `RoundRect` 只覆盖约 80% 像素），色值加深到 `#74747E`（本身 4.1:1，缩放后仍 3.3:1），
  并把单测门槛从 3:1 提到 4:1。
- **字段标签两套样式** —— 勾选行 14px 深色、文本行 12px 灰，同一张卡里层级读不出。
  现在统一 14px，靠颜色分两级（标签 `#55555E` / 说明 `#6E6E78`）。
- **「恢复默认」其实是全局重置** —— 改名「全部恢复默认」，加确认框（列清会清掉哪些东西）。
- 会议页「排期 / 取消排期」按钮等宽；页脚文案不再承诺"每页都写了生效时机"；
  只读路径补偿 EDIT 的 8px 内边距；侧栏品牌与导航文字左边缘对齐；多行输入不再常显滚动条；
  接上 Enter=保存、Esc=关窗（`IsDialogMessageW` 翻出来的 IDOK/IDCANCEL 原来没人接）。

验收：八页逐页截图检查（含会议页 12 个控件不溢出、语音页两个档位状态同时可见）；
`cargo test` 15 项过（新增 6 项主题断言：白底文字 ≥4.5:1、主按钮白字 ≥7:1、控件边 ≥3:1、
颜色分量别写反、对比度算法锚点）；真机回归"点 Ollama → 保存 → 注册表变 ollama → 点回 OpenAI → 保存"。

**取消排期（同一批，2026-12-13）**

`meeting-schedule.ps1 -Cancel` 删计划任务 + 删 `meeting.scheduled`，设置窗会议页加了
「取消排期」按钮。以前取消只能自己进任务计划程序删。实测：排 12-14 10:30 的会 →
`Get-ScheduledTask` 是 Ready → 点取消 → 任务消失、状态文件删除。前两条是"能装到差电脑上"，第三条是别人没有的闭环。

**会议入会（M5.5，2026-11-29 用户提出）**

需求原话："不想每次手动开客户端、填会议号、切音频、点开始 —— 帮我入会。"
拆成三层，按"我们能负责到哪一步"分：

| 层 | 做什么 | 态度 |
|:---|:---|:---|
| **L1 一键入会（本机）** | 粘贴邀请链接或输入会议号 → 识别客户端 → 用它自己的协议/命令行唤起并带上参数 → 自动切音频路由 → 直接开始听记 | ✅ 主力 |
| **L2 自动填表** | 客户端不支持带参唤起时，用 UI Automation 在窗口里填会议号/昵称再点"加入" | 🟡 兜底，按客户端版本适配 |
| **L3 代听（bot 入会）** | 我们以参会者身份、不要客户端地入会 | ❌ 不做：要云账号/协议逆向，信任与合规代价太大 |

**邀请格式库（实测样本，持续追加）**

输入形态不止"一个链接"：企业 IM / 短信里复制出来的是**一整段文字**，有时只有链接。
所以解析器吃任意文本，逐行抽字段，抽不到就不编。

| # | 客户端 | 来源 | 关键特征 | 状态 |
|:---|:---|:---|:---|:---|
| 1 | 移动会议（云视讯） | 用户 2026-11-29 真实邀请（短信/邮件式，带链接） | `移动会议：376285390` 式的 `键：值` + `yunshixun.125339.com.cn/share/<号>` | ✅ 已解析，单测覆盖 |
| 2 | 移动会议（云视讯） | 用户 2026-11-29 给的 IM 卡片（无链接、会议号带空格） | `会议号： 376 285 390`、标题单独一行 `137****1123发起的会议`、客户端名靠"移动云视讯"关键词 | ✅ 已解析，单测覆盖；唤起方式=**手动入会** |
| 3 | 腾讯会议 | 微信快捷号 `#腾讯会议：896-606-712,腾讯会议的` | 号带连字符、`#客户端：号` 形态 | ✅ 已解析；生成 `wemeet://` 深链 |
| 4 | 腾讯会议 | IM 卡片 | 主题单独一行「…预定的会议」、`会议时间:2026/11/29` 与 `21:30-22:00` **跨两行**、`会议号:896 606 712` | ✅ 已解析；时间两行自动合并 |
| 5 | 腾讯会议 | 手机「会议二维码」页截图的文字 | 号**独占一行** `896 606 712`、时间区间与日期各一行、末尾「腾讯会议」 | ✅ 已解析（独占号要求带分隔符，避免把手机号当会议号） |
| 6 | 移动会议（云视讯） | 2026-11-29 22:14 真实邀请（**快速会议**） | 跟 #1 完全同构，只是主题写成「…发起的快速会议」 | ✅ **零代码改动**，只补了一条回归单测 —— 证明解析器是抽字段、不是背样本 |

样本 #1 原文：

```text
13735881123邀请您参加移动会议
会议主题：137****1123发起的会议
会议时间：2026-11-29 21:20 (GMT+08:00) 北京, 重庆, 香港特别行政区, 乌鲁木齐, 台北
移动会议：376285390
参会链接：https://yunshixun.125339.com.cn/share/376285390?xlocation=PROD
点击链接，进入H5邀请页面。
```

样本 #2 原文（IM 卡片，没有链接）：

```text
137****1123发起的会议
会议时间： 2026-11-29 21:20
会议号： 376 285 390
移动云视讯
```

解析结果（实测）：客户端=移动会议（云视讯）、会议号=**376285390**（空格分组已合并）、
主题=「137****1123发起的会议」（没有 `会议主题：` 键，靠"…发起的会议"兜底）、
时间命中、链接为空 → 唤起方式=**手动入会**（提示打开客户端输入会议号）。

样本 #1 解析结果：客户端=移动会议（云视讯）、会议号=376285390、
主题/时间/发起人全部命中、唤起方式=**打开 H5 邀请页**（深链未实测，不猜）。

**深链支持现状（写死，别猜）**

| 客户端 | 深链 | 状态 |
|:---|:---|:---|
| 腾讯会议 | `wemeet://page/join?meeting_code=<号>` | ✅ 已生成（解析器实测输出），**还没点过真链接** |
| Zoom | `zoommtg://zoom.us/join?confno=<号>` | 格式已知，**未在本机实测** |
| 移动会议（云视讯） | `ysx://com.zhongtai.ysx/app/callup?num=<号>&` | ✅ **已实测抓包**（2026-11-29）：参数是 `num`，**不是** `meetingId`/`confId`（那两个试过，只会把首页叫出来） |
| 飞书 / 钉钉 | 未知 | 走邀请页 |

规则：**只有实测通过的才生成深链**，其余一律交给邀请页 —— 深链写错是静默失败，
用户只会看到"点了没反应"，比打开一个网页还糟。

**界面入口（2026-11-29，已落地）**：设置窗多了一个「会议」页（第 6 个页签）：

- **线上会议**：一个多行输入框（粘整段邀请）+「解析并入会」按钮 → 调 `inklink-meeting.exe --launch`，
  状态行回显"客户端 / 目标 / 已唤起"；
- **浮条第 5 格「录音」**（2026-11-30）：AI 和 ☰ 之间加一个话筒格，点一下开始用麦克风录、
  再点一下停；录音中话筒变红并在右上角点一个实心点。状态靠 `%LOCALAPPDATA%\inklink\recording.on`
  这个文件跨进程共享（浮条在每个宿主里都有一份，只有磁盘标记能让大家看到同一个状态），
  录制脚本仍是 `record-voice.ps1`（不需要 DLL 里起线程，符合 ADR-0006）。
- **线下会议**：「录音目录」输入框（留空 = `%LOCALAPPDATA%\inklink\record`，可填任意绝对路径，
  存 `HKCU\Software\inklink\Config\RecordDir`）+「开始录音 / 停止录音」toggle
  （`record-voice.ps1`，WASAPI 默认麦克风）+「转写录音」（后台跑 `asr-sensevoice.py`，同目录出 `.md`）。

三件套（`inklink-meeting.exe`、`record-voice.ps1`、`asr-sensevoice.py`）由 `deploy-local.ps1`
和 `release.ps1` 一起部署到 exe 同目录。

**还差一块**：线上会议的「听记」还没接 —— 现在按钮只负责入会，录音走的是麦克风（线下）。
线上要把同一套录音换成 loopback 源（`record-voice.ps1 -Source loopback`），并在入会后自动开始。

**归档模板（#8，2026-11-30 完成）**：`asr-sensevoice.py --archive` 会把转写稿按 Obsidian 模板写到
`<笔记目录>\会议记录\YYYY-MM-DD-<主题>.md`（笔记目录没填就落录音旁边）。模板含 YAML front matter
（type/date/title/duration/client/source/tags）+ 元信息 + 逐句时间戳 + 纯文本；设置窗转写完成后
状态行显示真实落点。

**怎么抓到一个新客户端的深链（这次用的方法，下次直接复用）**

1. 用 agent 浏览器打开邀请 H5 页，点「加入会议」→ 会跳到 `share_waitingLaunch/<号>` 页；
2. 在那页注一个 hook：把 `window.open` / `location.assign` / `HTMLAnchorElement.prototype.click` 包一层，
   记录传进来的 URL；
3. 点「启动会议」——H5 就是用 `window.open('ysx://…')` 唤起客户端的，hook 立刻打出完整深链；
4. 拿这条 URL 用 `Start-Process` 轰一次，看客户端窗口/网络连接（媒体端口有流量 = 真进会了）。

移动会议这次抓到的就是 `ysx://com.zhongtai.ysx/app/callup?num=371259500&`。
末尾那个 `&` 是页面原样发的，生成时一并保留。

**已落地的最小件**：`meeting/` 独立 crate（`inklink-meeting.exe`）。
粘文本/文件/链接 → 打印抽取结果与唤起方式；默认演练，加 `--launch` 才真的打开。
11 项单测：移动会议短信式（含"快速会议"变体）/ IM 卡片式（无链接）、腾讯会议三种写法（微信快捷号 / IM 卡片时间跨行 / 手机截图独占号）、腾讯短链、Zoom 号码带空格、只贴链接、无关文本。

**采音路线（相对老方案的关键升级）**

工作台的旧做法是 VB-Audio 虚拟线缆：会议软件输出 → `CABLE Input` → `CABLE Output` → 采集 + 侦听转发，
用户要装驱动、开侦听、防自环，配错就是"录得到听不见"。inklink 是原生程序，可以**不装虚拟声卡**：

| 路线 | 优点 | 缺点 | 定位 |
|:---|:---|:---|:---|
| **WASAPI loopback（首选）** | 零第三方驱动、零配置、听感完全不变 | 只能采"正在播的声音"，客户端独占模式可能采不到 | ✅ **已实测**（2026-11-29） |
| VB-Audio 虚拟线缆（兜底） | 能精确框定"只录某一个应用" | 要装驱动 + **三步系统配置**：会议输出切 CABLE Input、CABLE Output 开「侦听」（否则自己听不见）、侦听目标不能回指线缆（否则自环回声） | 仅兜底，**默认不走** |
| 说明 | 两条路线**不是二选一都要配**：loopback 零配置即可用（已实测）；只有"只想录单个应用"或"客户端独占模式 loopback 采不到"时才需要切虚拟线缆 | — | — |

**实测记录（2026-11-29 22:30，移动会议进行中）**：`tools\probe-loopback.ps1` 采 6 秒，
RMS **-34.7 dBFS**、峰值 0.109 → 确实听到了会议声音（产物 `loopback-test-会议录音.wav` 可回放）。
默认设备 = Realtek 扬声器，**没装也不需要装** VB-Cable。

实现要点与踩过的坑（都试过了，别再重复）：

- mix format 是 **WAVE_FORMAT_EXTENSIBLE（`wFormatTag=-2`）/ 2ch / 48kHz / 32bit float**。
  判 float 必须看 **`wBitsPerSample == 32`**；只认 `tag == 3` 会把 float 当 16 位整数读，
  采出来是噪声或静音（这个坑最费时间）。
- **sounddevice 0.5.6 的 `WasapiSettings` 没有 `loopback` 参数**（报 unexpected keyword）——
  用 Python 试会得出"做不到"的错误结论。
- "主声音捕获驱动程序"、"CABLE Output" 都能打开，但会议声音走的是扬声器，采到**全是静音**；
  "电脑扬声器 (Realtek HD Audio output with HAP)" 在 PortAudio 里直接 `Invalid device`。
- 正式实现用 Rust（`wasapi` crate 或自写 COM）落进 `inklink-voice.exe`，这段 C# 探针只作参照。

**已知约束：同一账号不能多端同时参会（2026-11-29，用户实测推断）**

用户电脑和手机登录的是**同一个腾讯会议账号**，手机上已经在会里 —— 这时 PC 端再点邀请链接，
很可能被客户端拒绝（或进会后把手机那边踢掉）。这解释了"点了深链没进会"的一半原因
（另一半是"从提权会话启动 → 程序初始化异常"，尚未排除）。

这条对产品设计的直接影响：

- 我们**不代登录、不换账号**（这是写死的边界），所以"账号冲突"只能**提示**不能解决；
- 失败时要给一句人话，而不是闷着不动：
  「入会失败 —— 如果这个账号正在手机/另一台电脑上参会，请先用「会议号 + 昵称」免登录加入，
   或在其他设备退出后再试」；
- 验收时要把这条算进去：**同一账号多端**属于已知限制，不算 bug。

**边界与合规（写死，别为了"更智能"越过）**

- **不代登录**：账号密码、扫码永远由用户自己完成；
- **不做无人值守代听**：开始听记时浮条/托盘必须有可见的"正在听记"指示，默认每 30 分钟提示一次；
- **知情**：首次使用弹一次说明（本地录音、不上传），并提示"转写存本机"；
- **不逆向客户端协议**、不做云端 bot。

**验收标准**

| 项 | 标准 |
|:---|:---|
| 一键入会 | 粘贴腾讯会议 / 飞书 / Zoom 任一邀请链接 → 点「入会并听记」→ 客户端起来，15 秒内转录区出字 |
| 协议覆盖 | 至少 3 家（腾讯会议、飞书、Zoom）；移动会议、钉钉做兼容不阻塞 |
| 干净机器 | 没装 VB-Cable 的机器也能完整听记（WASAPI loopback） |
| 失败降级 | 唤起失败 → 提示"手动入会，我照样听"并进入采集等待态，绝不卡住 |
| 隐私 | 会议音频只在本机；关闭听记即释放采集；不产生任何网络请求 |

**测试接缝**

- 会议号 / 链接解析是纯函数：`wemeet://…`、`https://meeting.tencent.com/dm/xxx`、
  `https://zoom.us/j/123456789`、`lark://…` → `(客户端, 会议号或 URL)`，可单测；
- 音频路由切换失败要**回滚**（先记原设备，失败恢复原状）；
- loopback 采集用固定 wav 回放做回归，不需要真开会。

**验收标准**

| 项 | 标准 |
|:---|:---|
| M5.1 准确率 | 普通话 30 条（含行业词）字准确率 ≥ 90% |
| M5.1 延迟 | 松开热键到上屏 ≤ 1.5 s；说话过程中候选区已有草稿字 |
| M5.1 不拖累输入 | 识别进程崩溃 / 卡死时拼音输入无感（断连即降级） |
| M5.2 吞吐 | 30 分钟录音本地转写 ≤ 3 分钟；可中途停止并保留已完成部分 |
| M5.2 产物 | Markdown 带时间戳分段，能直接进 M2 / M3 的抽取管线 |
| M5.3 产物 | 摘要 / 要点 / 待办结构完整；Mermaid 图能在 Obsidian 里渲染 |
| 隐私 | 关掉语音功能后无残留进程、无网络请求、无麦克风占用 |

**测试接缝**

- 固定 10 段 wav（日常 / 行业词 / 数字 / 中英混）做回归，容忍 5% 字错（ASR 本身有随机性）；
- `转写结果 → Markdown 分段` 是纯函数（时间戳切句、空闲合并、标点补全），可单测；
- `整理产物` 做结构校验：必须有标题、至少 3 条要点、Mermaid 块可解析。

**为什么不是"一个通用语音功能"糊上去**：语音输入是**输入法职责**（进按键路径、要上屏），
语音记录和整理是**笔记职责**（长任务、可后台、产物是文件）。混在一个进程里，
M5.2 的长任务会把输入法拖慢——这正是 ADR-0006 挡掉的那类设计。

**风险**

| 风险 | 影响 | 应对 |
|:---|:---|:---|
| 中文离线准确率不够 | 用户说一句改三个字，不如打字 | 优先流式模型 + 允许"说完再改"的编辑态；行业词用 M2/M3 的语料纠偏 |
| 模型体积 / 杀软误报 | 装不上、被拦 | 按需下载、SHA256 校验、开源可审计 |
| 用户对"麦克风"的心理门槛 | 不敢开 | 默认关、热键才听、浮条状态可见、一键彻底关闭 |
| CPU 占用 | 老机器变卡 | 限线程数（默认 min(2, 核数)）、空闲自动退出 |
