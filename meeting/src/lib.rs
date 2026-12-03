//! 会议邀请文本 / 链接的解析（M5.5「一键入会」的第一块）。
//!
//! 输入是企业 IM / 短信里复制出来的一整段邀请，或者一个邀请链接；
//! 输出是「哪个客户端、会议号是多少、用什么方式唤起」。纯逻辑、零依赖、可单测。
//!
//! 为什么单独一个 crate：这段逻辑设置窗要用、将来的 `inklink-meeting` 进程也要用，
//! 而且它跟 Windows API 一点关系都没有 —— 独立成 crate 最好测、也最容易被复用。
//!
//! 实测样本（2026-11-29，移动会议）：
//! ```text
//! 13735881123邀请您参加移动会议
//! 会议主题：137****1123发起的会议
//! 会议时间：2026-11-29 21:20 (GMT+08:00) 北京, 重庆, 香港特别行政区, 乌鲁木齐, 台北
//! 移动会议：376285390
//! 参会链接：https://yunshixun.125339.com.cn/share/376285390?xlocation=PROD
//! 点击链接，进入H5邀请页面。
//! ```

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Client {
    Unknown,
    /// 中国移动「移动会议 / 云视讯」
    Yunshixun,
    /// 腾讯会议
    Tencent,
    /// Zoom
    Zoom,
    /// 飞书
    Feishu,
    /// 钉钉
    DingTalk,
}

impl Default for Client {
    fn default() -> Self {
        Client::Unknown
    }
}

impl Client {
    pub fn label(self) -> &'static str {
        match self {
            Client::Unknown => "未知客户端",
            Client::Yunshixun => "移动会议（云视讯）",
            Client::Tencent => "腾讯会议",
            Client::Zoom => "Zoom",
            Client::Feishu => "飞书",
            Client::DingTalk => "钉钉",
        }
    }

    /// 按邀请链接的域名判断。返回 None 表示这个域名不认识。
    pub fn from_host(host: &str) -> Option<Client> {
        let h = host.to_ascii_lowercase();
        if h.contains("125339.com.cn") || h.contains("yunshixun") {
            return Some(Client::Yunshixun);
        }
        if h.contains("meeting.tencent.com") || h.contains("wemeet") || h.contains("tencent") {
            return Some(Client::Tencent);
        }
        if h.contains("zoom.us") || h.contains("zoom.com") {
            return Some(Client::Zoom);
        }
        if h.contains("feishu.cn") || h.contains("larksuite") || h.contains("lark") {
            return Some(Client::Feishu);
        }
        if h.contains("dingtalk") {
            return Some(Client::DingTalk);
        }
        None
    }

    /// 没有链接时按文字里的关键词猜（邀请文本里一般都会写客户端名字）。
    pub fn from_keywords(text: &str) -> Option<Client> {
        if text.contains("移动会议") || text.contains("云视讯") {
            return Some(Client::Yunshixun);
        }
        if text.contains("腾讯会议") || text.contains("wemeet") {
            return Some(Client::Tencent);
        }
        if text.to_ascii_lowercase().contains("zoom") {
            return Some(Client::Zoom);
        }
        if text.contains("飞书") {
            return Some(Client::Feishu);
        }
        if text.contains("钉钉") {
            return Some(Client::DingTalk);
        }
        None
    }
}

/// 一行邀请文本里能抽出来的东西。字段全部 `Option`：能抽到就填，抽不到不编。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Invite {
    pub client: Client,
    /// 会议号（纯数字，去掉了空格和分隔符）
    pub meeting_no: Option<String>,
    /// 邀请链接（H5 邀请页或客户端深链）
    pub url: Option<String>,
    pub subject: Option<String>,
    /// 会议时间的原文（不解析成时间点：时区写法五花八门，原文最可靠）
    pub time_text: Option<String>,
    /// 发起人：手机号，或者"XX发起的会议"里的 XX
    pub organizer: Option<String>,
}

/// 怎么把用户送进会议。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// 客户端支持的深链协议，直接唤起并带会议号
    Protocol { target: String, why: &'static str },
    /// 只能打开邀请页（H5 / 落地页），由页面再唤起客户端
    Url { target: String, why: &'static str },
    /// 知道客户端和会议号，但既没链接也没验证过深链：只能打开客户端让人手动输入
    Manual {
        client: Client,
        meeting_no: String,
        why: &'static str,
    },
}

impl Invite {
    /// 给出唤起方式。故意做成"能直接带号就带号，不能就交给页面"：
    /// 深链参数各家不同且会变，写错会静默失败，所以只对**已知可用**的两种生成深链。
    pub fn launch(&self) -> Option<Launch> {
        let no = self.meeting_no.as_deref();
        match self.client {
            Client::Tencent => match no {
                Some(no) => Some(Launch::Protocol {
                    target: format!("wemeet://page/join?meeting_code={no}"),
                    why: "腾讯会议深链已实测（2026-11-30：带会议号自动入会，无需确认页）",
                }),
                None => self.url.clone().map(|u| Launch::Url {
                    target: u,
                    why: "没有会议号，只能打开邀请页",
                }),
            },
            Client::Zoom => match no {
                Some(no) => Some(Launch::Protocol {
                    target: format!("zoommtg://zoom.us/join?confno={no}"),
                    why: "Zoom 官方深链",
                }),
                None => self.url.clone().map(|u| Launch::Url {
                    target: u,
                    why: "没有会议号，只能打开邀请页",
                }),
            },
            // 移动会议：深链是从 H5 页面上抓到的真实格式（2026-11-29 实测），参数是 num 不是 meetingId。
            // 末尾那个 `&` 是页面原样发的，跟着保留，免得对面解析器挑剔。
            Client::Yunshixun => match no {
                Some(no) => Some(Launch::Protocol {
                    target: format!("ysx://com.zhongtai.ysx/app/callup?num={no}&"),
                    why: "移动会议真实深链（从 H5 页抓包，非猜测）",
                }),
                None => self.url.clone().map(|u| Launch::Url {
                    target: u,
                    why: "没有会议号，只能打开邀请页",
                }),
            },
            // 飞书 / 钉钉：深链格式还没实测，先老实用邀请页，别猜
            _ => match (&self.url, no) {
                (Some(u), _) => Some(Launch::Url {
                    target: u.clone(),
                    why: "深链未实测，交给邀请页唤起客户端",
                }),
                // 像 IM 卡片那种：只有客户端名 + 会议号，一个链接都没有
                (None, Some(no)) => Some(Launch::Manual {
                    client: self.client,
                    meeting_no: no.to_string(),
                    why: "没有邀请链接、深链也没实测：打开客户端后手动输入会议号",
                }),
                (None, None) => None,
            },
        }
    }
}

/// 从任意文本里解析邀请信息。粘一整段、只粘一个链接、粘一行都行。
pub fn parse(text: &str) -> Invite {
    let mut inv = Invite::default();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }

        if inv.subject.is_none() {
            if let Some(v) = take_after_key(line, &["会议主题", "主题"]) {
                inv.subject = Some(v);
            } else if is_subject_line(line) {
                // IM 卡片式邀请没有「会议主题：」这个键，标题就单独一行
                inv.subject = Some(line.to_string());
            } else if looks_like_body_subject(line) {
                // 再兜底：拿通知正文第一句当标题（移动会议常见形态）
                inv.subject = Some(line.trim().to_string());
            }
        }
        if inv.time_text.is_none() {
            if let Some(v) = take_after_key(line, &["会议时间", "时间"]) {
                inv.time_text = Some(v);
            }
        }
        if inv.meeting_no.is_none() {
            // 「移动会议：376285390」「会议号：123456789」「会议 ID：123 456 7890」
            for key in [
                "移动会议",
                "会议号",
                "会议 ID",
                "会议ID",
                "会议id",
                "Meeting ID",
                "meeting id",
                // 微信里的快捷格式：`#腾讯会议：896-606-712,腾讯会议的`
                "腾讯会议",
            ] {
                if let Some(v) = take_after_key(line, &[key]) {
                    if let Some(no) = pick_number(&v, 6, 12) {
                        inv.meeting_no = Some(no);
                        break;
                    }
                }
            }
        }
        if inv.organizer.is_none() {
            if let Some(v) = organizer_of(line) {
                inv.organizer = Some(v);
            }
        }
        if inv.url.is_none() {
            if let Some(u) = find_url(line) {
                inv.url = Some(u);
            }
        }
    }

    // 时间常常换行成两行：`会议时间:2026/11/29` + 下一行 `21:30-22:00`
    if let Some(t) = inv.time_text.as_mut() {
        if !looks_like_time_range(t) {
            if let Some(r) = text
                .lines()
                .map(str::trim)
                .find(|l| looks_like_time_range(l))
            {
                t.push(' ');
                t.push_str(r);
            }
        }
    }
    // 完全没有「会议时间：」键时（手机截图那种）：时间区间和日期通常各占一行，两个都收
    if inv.time_text.is_none() {
        let range = text
            .lines()
            .map(str::trim)
            .find(|l| looks_like_time_range(l));
        let date = text
            .lines()
            .map(str::trim)
            .find(|l| l.contains("GMT") || (l.contains('年') && l.contains('月')));
        inv.time_text = match (range, date) {
            (Some(r), Some(d)) if r != d => Some(format!("{r} {d}")),
            (Some(r), _) => Some(r.to_string()),
            (None, Some(d)) => Some(d.to_string()),
            (None, None) => None,
        };
    }
    // 会议号也可能独占一行（手机截图：`896 606 712`）。
    // 要求带分隔符且不是纯 11 位手机号，避免把电话号码当会议号。
    if inv.meeting_no.is_none() {
        for line in text.lines().map(str::trim) {
            let only_num = !line.is_empty()
                && line
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == ' ' || c == '-');
            let separated = line.contains(' ') || line.contains('-');
            if only_num && separated {
                if let Some(no) = pick_number(line, 6, 11) {
                    inv.meeting_no = Some(no);
                    break;
                }
            }
        }
    }

    // 客户端：域名优先，其次文字关键词
    if let Some(host) = inv.url.as_deref().and_then(host_of) {
        if let Some(c) = Client::from_host(&host) {
            inv.client = c;
        }
    }
    if inv.client == Client::Unknown {
        if let Some(c) = Client::from_keywords(text) {
            inv.client = c;
        }
    }

    // 会议号兜底：从链接路径里抠（/j/123456789、/share/376285390、confno=…）
    if inv.meeting_no.is_none() {
        if let Some(u) = inv.url.as_deref() {
            inv.meeting_no = number_from_url(u);
        }
    }

    inv
}

/// `键：值` / `键:值` 里取冒号后面的部分（冒号可能是全角）。
fn take_after_key<'a>(line: &'a str, keys: &[&str]) -> Option<String> {
    for key in keys {
        let Some(pos) = line.find(key) else { continue };
        let rest = &line[pos + key.len()..];
        let rest = rest.trim_start();
        let rest = rest.strip_prefix('：').or_else(|| rest.strip_prefix(':'))?;
        let v = rest.trim();
        if !v.is_empty() {
            return Some(v.to_string());
        }
    }
    None
}

/// 从一段文字里取第一个合法长度的数字串（去掉空格、连字符、括号）。
fn pick_number(s: &str, min: usize, max: usize) -> Option<String> {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if (min..=max).contains(&digits.len()) {
        Some(digits)
    } else {
        None
    }
}

/// 「13735881123邀请您参加移动会议」→ 手机号；「张三邀请您…」→ 张三。
fn organizer_of(line: &str) -> Option<String> {
    let pos = line
        .find("邀请您参加")
        .or_else(|| line.find("邀请你参加"))?;
    let head = line[..pos].trim();
    if head.is_empty() || head.chars().count() > 20 {
        return None;
    }
    Some(head.to_string())
}

/// 行内第一个 http(s) 链接。中文标点会中断链接，末尾的标点要剪掉。
fn find_url(line: &str) -> Option<String> {
    let start = [("https://", 0usize), ("http://", 0)]
        .iter()
        .filter_map(|(p, _)| line.find(p))
        .min()?;
    let mut end = start;
    for (i, c) in line[start..].char_indices() {
        let stop = c.is_whitespace()
            || is_cjk(c)
            || matches!(
                c,
                '。' | '，' | '、' | '）' | '」' | '』' | '"' | '\'' | '“' | '”'
            );
        if stop {
            break;
        }
        end = start + i + c.len_utf8();
    }
    let mut url = line[start..end].to_string();
    while url.ends_with(['.', ',', ';', ')', ']']) {
        url.pop();
    }
    if url.len() > "https://".len() {
        Some(url)
    } else {
        None
    }
}

/// 这一行像不像"会议标题"（IM 卡片往往把标题单独放一行）。
///
/// 收敛条件都来自实测样本：`形而上的快速会议`、`137****1123发起的快速会议`、
/// `形而上学预定的会议` 要收；`腾讯会议`（客户端名）、`会议已经开始，请尽快加入会议`
/// （状态提示）不能收。
/// 兜底取标题：邀请里既没有「主题：」也没有「XX会议」独立标题行时
/// （移动会议的通知就是"@所有人 + 正文 + 时间 + 号 + 链接"），
/// 拿第一句正文当标题——否则归档文件名只能是录音时间戳，毫无信息量。
///
/// 判定：不以 @/【 开头、不含字段关键词、长度 6..80 字符、不是纯数字。
fn looks_like_body_subject(line: &str) -> bool {
    const FIELD_WORDS: [&str; 10] = [
        "会议时间",
        "移动会议",
        "会议号",
        "参会链接",
        "点击链接",
        "入会",
        "敬请",
        "邀请你",
        "时间：",
        "链接：",
    ];
    let t = line.trim();
    let n = t.chars().count();
    if n < 6 || n > 80 {
        return false;
    }
    if t.starts_with('@') || t.starts_with("【") {
        return false;
    }
    // 链接行不是标题（只粘一个链接的邀请，标题就该是 None）
    if t.contains("://") || t.starts_with("www.") {
        return false;
    }
    if FIELD_WORDS.iter().any(|w| t.contains(w)) {
        return false;
    }
    if t.chars().all(|c| c.is_ascii_digit() || c.is_whitespace()) {
        return false;
    }
    true
}

fn is_subject_line(line: &str) -> bool {
    const CLIENT_WORDS: [&str; 5] = ["腾讯会议", "移动会议", "云视讯", "飞书", "钉钉"];
    const NOISE: [&str; 8] = ["请", "点击", "立即", "已经", "加入", "链接", "开始", "主题"];
    let t = line.trim();
    if t.chars().count() > 20 || !t.ends_with("会议") {
        return false;
    }
    if CLIENT_WORDS.contains(&t) {
        return false;
    }
    if NOISE.iter().any(|w| t.contains(w)) {
        return false;
    }
    // 号码不一定被脱敏：`137****1123发起的会议` 带数字，但它确实是标题；
    // 其它带数字的（时间、会议号）不算。
    let has_digits = t.chars().any(|c| c.is_ascii_digit());
    let phone_style = t.ends_with("的会议") && (t.contains("发起") || t.contains("预定"));
    if has_digits && !phone_style {
        return false;
    }
    true
}
/// 像 `21:30-22:00` / `21:30 - 22:00` / `21:30—22:00` 这样的时间区间。
fn looks_like_time_range(s: &str) -> bool {
    let t = s.trim();
    let Some((h, m)) = t.split_once(':') else {
        return false;
    };
    if h.is_empty() || !h.chars().all(|c| c.is_ascii_digit()) || h.len() > 2 {
        return false;
    }
    let minute_ok = m.chars().take(2).count() == 2 && m.chars().take(2).all(|c| c.is_ascii_digit());
    minute_ok && (t.contains('-') || t.contains('～') || t.contains('—'))
}

fn is_cjk(c: char) -> bool {
    let n = c as u32;
    (0x4e00..=0x9fff).contains(&n)
}
/// 从 URL 里取 host（小写，不带端口）。
fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://").map(|(_, r)| r)?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.split('@').next_back()?; // 去掉可能的 user@
    Some(host.split(':').next()?.to_ascii_lowercase())
}

/// 链接路径里的会议号：Zoom `/j/123456789`、云视讯 `/share/376285390`、`confno=`、`meeting_code=`。
fn number_from_url(url: &str) -> Option<String> {
    for key in ["/j/", "/share/", "confno=", "meeting_code=", "meetingCode="] {
        let Some(pos) = url.find(key) else { continue };
        let rest = &url[pos + key.len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if (6..=12).contains(&digits.len()) {
            return Some(digits);
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;

    /// 用户 2026-11-29 提供的真实样本（移动会议）。解析错了这里最先红。
    const REAL_YUNSHIXUN: &str = "13735881123邀请您参加移动会议
会议主题：137****1123发起的会议
会议时间：2026-11-29 21:20 (GMT+08:00) 北京, 重庆, 香港特别行政区, 乌鲁木齐, 台北
移动会议：376285390
参会链接：https://yunshixun.125339.com.cn/share/376285390?xlocation=PROD
点击链接，进入H5邀请页面。";

    #[test]
    fn 解析移动会议的真实邀请() {
        let inv = parse(REAL_YUNSHIXUN);
        assert_eq!(inv.client, Client::Yunshixun);
        assert_eq!(inv.meeting_no.as_deref(), Some("376285390"));
        assert_eq!(inv.subject.as_deref(), Some("137****1123发起的会议"));
        assert_eq!(inv.organizer.as_deref(), Some("13735881123"));
        assert!(
            inv.time_text
                .as_deref()
                .unwrap_or("")
                .starts_with("2026-11-29 21:20"),
            "时间原文要留下来：{:?}",
            inv.time_text
        );
        assert_eq!(
            inv.url.as_deref(),
            Some("https://yunshixun.125339.com.cn/share/376285390?xlocation=PROD")
        );
        // 深链是从 H5 抓到的真实格式
        match inv.launch() {
            Some(Launch::Protocol { target, .. }) => {
                assert_eq!(target, "ysx://com.zhongtai.ysx/app/callup?num=376285390&")
            }
            other => panic!("移动会议应该走 ysx 深链，实际 {other:?}"),
        }
    }

    #[test]
    fn 只粘一个链接也能认出来() {
        let inv = parse("https://yunshixun.125339.com.cn/share/376285390?xlocation=PROD");
        assert_eq!(inv.client, Client::Yunshixun);
        assert_eq!(
            inv.meeting_no.as_deref(),
            Some("376285390"),
            "会议号从 /share/ 兜底"
        );
        assert!(inv.subject.is_none());
    }

    #[test]
    fn 腾讯会議带会议号走官方深链() {
        let inv = parse(
            "腾讯会议\n会议号：123456789\n点击链接入会：https://meeting.tencent.com/dm/AbCdEfGh",
        );
        assert_eq!(inv.client, Client::Tencent);
        assert_eq!(inv.meeting_no.as_deref(), Some("123456789"));
        match inv.launch() {
            Some(Launch::Protocol { target, .. }) => {
                assert_eq!(target, "wemeet://page/join?meeting_code=123456789")
            }
            other => panic!("应该走腾讯官方深链，实际 {other:?}"),
        }
    }

    #[test]
    fn 腾讯短链没有会议号就打开邀请页() {
        let inv = parse("https://meeting.tencent.com/dm/AbCdEfGh");
        assert_eq!(inv.client, Client::Tencent);
        assert!(inv.meeting_no.is_none(), "短链里没有数字号，别瞎编");
        assert!(matches!(inv.launch(), Some(Launch::Url { .. })));
    }

    /// 2026-11-30 真实 IM 卡片：文字里没写"腾讯会议"、也没有链接，图标是唯一线索
    /// 但文字解析看不见图标。主人拍板：暂不加"9 位号→腾讯"推断（别的客户端可能也用 9 位号）。
    #[test]
    fn 纯卡片没客户端线索就诚实手动入会() {
        let inv = parse("柒的快速会议\n会议已经开始，请尽快加入会议\n会议号:632 767 770");
        assert_eq!(inv.client, Client::Unknown);
        assert_eq!(inv.meeting_no.as_deref(), Some("632767770"));
        assert_eq!(inv.subject.as_deref(), Some("柒的快速会议"));
        match inv.launch() {
            Some(Launch::Manual { meeting_no, .. }) => assert_eq!(meeting_no, "632767770"),
            other => panic!("无链接无关键词应诚实 Manual，实际 {other:?}"),
        }
    }

    #[test]
    fn zoom_会议号里的空格要清掉() {
        let inv = parse("Zoom 会议\n会议 ID：123 456 7890\nhttps://zoom.us/j/1234567890");
        assert_eq!(inv.client, Client::Zoom);
        assert_eq!(inv.meeting_no.as_deref(), Some("1234567890"));
        match inv.launch() {
            Some(Launch::Protocol { target, .. }) => {
                assert_eq!(target, "zoommtg://zoom.us/join?confno=1234567890")
            }
            other => panic!("应该走 zoommtg，实际 {other:?}"),
        }
    }

    #[test]
    fn 不是邀请的文本不要硬解析() {
        let inv = parse("今天晚上吃什么？张三说去吃面。");
        assert_eq!(inv.client, Client::Unknown);
        assert!(inv.meeting_no.is_none());
        assert!(inv.launch().is_none(), "没链接没号码，不能给出唤起方式");
    }

    /// 用户 2026-11-29 给的第二种格式：IM 卡片（没有链接，会议号带空格分组）。
    #[test]
    fn 解析im卡片式邀请_无链接() {
        let card = "137****1123发起的会议
会议时间： 2026-11-29 21:20
会议号： 376 285 390
移动云视讯";
        let inv = parse(card);
        assert_eq!(inv.client, Client::Yunshixun);
        assert_eq!(
            inv.meeting_no.as_deref(),
            Some("376285390"),
            "卡片里的号是空格分组的"
        );
        assert_eq!(inv.subject.as_deref(), Some("137****1123发起的会议"));
        assert!(inv.url.is_none(), "这种卡片里没有链接");
        // 拿到 ysx 真实深链之后，只有号也能直达
        match inv.launch() {
            Some(Launch::Protocol { target, .. }) => {
                assert_eq!(target, "ysx://com.zhongtai.ysx/app/callup?num=376285390&")
            }
            other => panic!("卡片式有号应走 ysx 深链，实际 {other:?}"),
        }
    }

    /// 第三种格式：微信里的快捷会议号 `#腾讯会议：896-606-712,腾讯会议的`
    #[test]
    fn 解析腾讯会议微信快捷格式() {
        let inv = parse("#腾讯会议：896-606-712,腾讯会议的");
        assert_eq!(inv.client, Client::Tencent);
        assert_eq!(inv.meeting_no.as_deref(), Some("896606712"));
        match inv.launch() {
            Some(Launch::Protocol { target, .. }) => {
                assert_eq!(target, "wemeet://page/join?meeting_code=896606712")
            }
            other => panic!("腾讯会议带号应走 wemeet 深链，实际 {other:?}"),
        }
    }

    /// 第三种格式的 IM 卡片：主题单独一行、时间跨两行、号带空格
    #[test]
    fn 解析腾讯会议卡片_时间跨行() {
        let card = "形而上学预定的会议
会议时间:2026/11/29
21:30-22:00
会议号:896 606 712
腾讯会议";
        let inv = parse(card);
        assert_eq!(inv.client, Client::Tencent);
        assert_eq!(inv.meeting_no.as_deref(), Some("896606712"));
        assert_eq!(inv.subject.as_deref(), Some("形而上学预定的会议"));
        let t = inv.time_text.as_deref().unwrap_or("");
        assert!(
            t.contains("2026/11/29") && t.contains("21:30-22:00"),
            "时间两行要合并，实际 {t:?}"
        );
    }

    /// 第三种格式的手机截图（无「会议号：」键，号独占一行）
    #[test]
    fn 解析腾讯会议手机截图文本() {
        let shot = "形而上学预定的会议
896 606 712
21:30 - 22:00
2026年11月29日 (GMT+08:00) 2026年11月29日
前往「腾讯会议App-头像-扫一扫」扫码入会
腾讯会议";
        let inv = parse(shot);
        assert_eq!(inv.client, Client::Tencent);
        assert_eq!(
            inv.meeting_no.as_deref(),
            Some("896606712"),
            "号独占一行也要认出来"
        );
        assert_eq!(inv.subject.as_deref(), Some("形而上学预定的会议"));
        let t = inv.time_text.as_deref().unwrap_or("");
        assert!(t.contains("21:30"), "时间区间要留下，实际 {t:?}");
    }

    /// 2026-11-29 22:14 的真实样本：同一套格式，但主题是「快速会议」。
    /// 这条故意不做任何代码改动 —— 用来证明解析器是"抽字段"，不是背样本。
    #[test]
    /// 2026-12-03 真实样本：移动会议通知没有「主题」，只有 @所有人 + 时间 + 号 + 链接。
    /// 正文第一句要能兜底成标题（归档文件名才有意义）。
    #[test]
    fn 移动会议通知正文当标题() {
        let raw = "@所有人
会议时间：2026-12-03  08:35  (GMT+08:00) 北京、重庆
移动会议：375744381
参会链接：https://yunshixun.125339.com.cn/share/375744381?xlocation=PROD
点击链接，进入H5邀请页面。";
        let inv = parse(raw);
        assert_eq!(inv.meeting_no.as_deref(), Some("375744381"));
        // 这条通知里没有任何正文（只有 @所有人 + 字段 + "点击链接…"），
        // 所以标题就该是 None —— 由上层用「客户端+会议号」兜底，不硬编造。
        assert!(
            inv.subject.is_none(),
            "不该把字段行当标题：{:?}",
            inv.subject
        );
    }

    /// 有正文的通知（昨天 16:30 那条真实邀请就是）：正文第一句要能当标题。
    #[test]
    fn 移动会议通知_有正文时抽取标题() {
        let raw = "@所有人
等下四点半开一个短会，跟大家分享一下安保行业的打法以及京东站点合作情况的相关事宜
会议时间：2026-12-03  16:30  (GMT+08:00) 北京
移动会议：374574243
参会链接：https://yunshixun.125339.com.cn/share/374574243?xlocation=PROD";
        let inv = parse(raw);
        assert_eq!(inv.meeting_no.as_deref(), Some("374574243"));
        let subj = inv.subject.expect("正文第一句应被抽成标题");
        assert!(subj.contains("安保行业"), "抽到的标题不对：{subj}");
    }

    #[test]
    fn 解析移动会议_快速会议变体() {
        let inv = parse(
            "13735881123邀请您参加移动会议
会议主题：137****1123发起的快速会议
会议时间：2026-11-29 22:14 (GMT+08:00) 北京, 重庆, 香港特别行政区, 乌鲁木齐, 台北
移动会议：371259500
参会链接：https://yunshixun.125339.com.cn/share/371259500?xlocation=PROD
点击链接，进入H5邀请页面。",
        );
        assert_eq!(inv.client, Client::Yunshixun);
        assert_eq!(inv.meeting_no.as_deref(), Some("371259500"));
        assert_eq!(inv.subject.as_deref(), Some("137****1123发起的快速会议"));
        assert_eq!(inv.organizer.as_deref(), Some("13735881123"));
        assert!(
            inv.url
                .as_deref()
                .unwrap_or("")
                .ends_with("/share/371259500?xlocation=PROD"),
            "链接要原样保留：{:?}",
            inv.url
        );
        match inv.launch() {
            Some(Launch::Protocol { target, .. }) => {
                assert_eq!(target, "ysx://com.zhongtai.ysx/app/callup?num=371259500&")
            }
            other => panic!("有号就该走 ysx 深链，实际 {other:?}"),
        }
    }

    /// 2026-11-29 22:4x 的腾讯卡片：标题是「形而上的快速会议」，第二行是状态提示。
    /// 标题规则要收前者、别收后者（也别把「腾讯会议」当标题）。
    #[test]
    fn 解析腾讯会议卡片_标题不含的会议() {
        let card = "形而上的快速会议
会议已经开始，请尽快加入会议
会议号:192 162 407
腾讯会议";
        let inv = parse(card);
        assert_eq!(inv.client, Client::Tencent);
        assert_eq!(inv.meeting_no.as_deref(), Some("192162407"));
        assert_eq!(inv.subject.as_deref(), Some("形而上的快速会议"));
        match inv.launch() {
            Some(Launch::Protocol { target, .. }) => {
                assert_eq!(target, "wemeet://page/join?meeting_code=192162407")
            }
            other => panic!("腾讯会议应走 wemeet 深链，实际 {other:?}"),
        }
    }
}
