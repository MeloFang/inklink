//! 语音模型清单 + 下载编排（ADR-0011 的「模型下载器」）。
//!
//! 装机时**不带模型**（发布包只有 exe 和 DLL），所以全新机器上点语音格是没反应的。
//! 这个模块就是补那一块：把模型按档位下载到 `%LOCALAPPDATA%\inklink\models\<档位>`，
//! 也就是 `voice/src/main.rs` 里 `default_model_dir()` / `mic_model_dir()` 查的第一顺位。
//!
//! 两个档位（命名对用户说，别用仓库名）：
//!   dictation 省电档听写  streaming-zipformer-zh-14M int8   约 30 MB  说话上屏用
//!   meeting   会议转写    SenseVoiceSmall int8               约 229 MB 会议纪要 / 录音转写
//!
//! 为什么不带标点模型：SenseVoice 自己就出标点（实测转写稿标点齐），
//! 再挂一层 ct-punc 只是多下几十 MB 和一条崩溃路径。
//!
//! 大小是**写死**的（从已下载好的真文件量出来的）：模型下坏了不报错、加载时才发现
//! 形状不对，是最难查的一类问题，宁可当场报「大小不符」。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::net;

/// 镜像顺序：国内先试 hf-mirror（实测 4 MB/s），再退回官方域。
pub const MIRRORS: &[&str] = &["https://hf-mirror.com", "https://huggingface.co"];

pub struct ModelFile {
    /// 相对档位目录的路径（`/` 分隔）
    pub rel: &'static str,
    /// 相对镜像根的 URL 路径
    pub path: &'static str,
    /// 已知字节数（0 = 不知道，按服务器 Content-Length 校验）
    pub size: u64,
}

pub struct Tier {
    /// 命令行用的键
    pub key: &'static str,
    /// 落在 %LOCALAPPDATA%\inklink\models\ 下的子目录名，必须和 voice main.rs 查的一致
    pub dir: &'static str,
    /// 设置窗上显示的名字
    pub title: &'static str,
    pub files: &'static [ModelFile],
    /// 是否需要 VAD（长音频切段）
    pub need_vad: bool,
    /// 安装目录 models\ 下再往哪层找（""=就在 models\ 里）。
    /// 必须和 voice/src/main.rs 的 default_model_dir / mic_model_dir 一致：
    /// 会议档是本机部署布局（模型直接摊在 models\ 下），听写档在 models\streaming-zh-14m\。
    pub exe_rel: &'static str,
}

pub const TIERS: &[Tier] = &[
    Tier {
        key: "dictation",
        dir: "streaming-zh-14m",
        title: "省电档听写（30 MB）",
        files: &[
            ModelFile {
                rel: "encoder-epoch-99-avg-1.int8.onnx",
                path: concat!(
                    "/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23",
                    "/resolve/main/encoder-epoch-99-avg-1.int8.onnx"
                ),
                size: 21_621_684,
            },
            ModelFile {
                rel: "decoder-epoch-99-avg-1.onnx",
                path: concat!(
                    "/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23",
                    "/resolve/main/decoder-epoch-99-avg-1.onnx"
                ),
                size: 7_509_745,
            },
            ModelFile {
                rel: "joiner-epoch-99-avg-1.int8.onnx",
                path: concat!(
                    "/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23",
                    "/resolve/main/joiner-epoch-99-avg-1.int8.onnx"
                ),
                size: 1_795_562,
            },
            ModelFile {
                rel: "tokens.txt",
                path: concat!(
                    "/csukuangfj/sherpa-onnx-streaming-zipformer-zh-14M-2023-02-23",
                    "/resolve/main/tokens.txt"
                ),
                size: 48_697,
            },
        ],
        need_vad: false,
        exe_rel: "streaming-zh-14m",
    },
    Tier {
        key: "meeting",
        dir: "sensevoice",
        title: "会议转写（229 MB）",
        files: &[
            ModelFile {
                rel: "model.int8.onnx",
                path: concat!(
                    "/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17",
                    "/resolve/main/model.int8.onnx"
                ),
                size: 239_233_841,
            },
            ModelFile {
                rel: "tokens.txt",
                path: concat!(
                    "/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17",
                    "/resolve/main/tokens.txt"
                ),
                size: 315_894,
            },
        ],
        need_vad: true,
        exe_rel: "",
    },
];

/// silero_vad.onnx 的来源：sherpa-onnx 作者自己的仓库（csukuangfj/vad）。
///
/// 2026-12-13 联网核对过：HTTP 206 / 1,807,522 字节；下下来喂给我们的引擎，
/// 同一段 28.3 s 语音切 5 段、107 字，和安装包里那份 632 KB 的导出结果一模一样。
///
/// 踩过的坑：先猜过「SenseVoice 仓库根目录」「sherpa-onnx-vad-silero」两个地址，
/// 全是 404 —— 这类"看着应该存在"的 URL 必须真发一次请求才算数。
const VAD_PATH: &str = "/csukuangfj/vad/resolve/main/silero_vad.onnx";
/// 官方那份的字节数（写死，下坏了当场发现）
const VAD_SIZE: u64 = 1_807_522;
/// 安装目录里那份是另一个导出（632 KB），只验"像不像一个模型文件"
const VAD_MIN: u64 = 100 * 1024;
const VAD_NAME: &str = "silero_vad.onnx";

pub fn tier(key: &str) -> Option<&'static Tier> {
    TIERS.iter().find(|t| t.key == key)
}

/// `%LOCALAPPDATA%\inklink\models` —— voice 主程序查模型的第一顺位。
pub fn dest_root() -> PathBuf {
    if let Some(la) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(la).join("inklink").join("models");
    }
    PathBuf::from(".")
}

/// 下载进度留痕文件：设置窗按它刷进度条文字。
/// 格式 `状态|档位|文件|已下|总长|说明`，每次整行重写（文件很小，不做 append）。
pub fn status_path() -> PathBuf {
    if let Some(la) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(la).join("inklink").join("model.status");
    }
    std::env::temp_dir().join("inklink-model.status")
}

pub fn tier_dir(t: &Tier, root: &Path) -> PathBuf {
    root.join(t.dir)
}

/// 安装目录里的模型位置（本机部署 / 便携版布局）。没装或没有目录就 None。
pub fn install_dir(t: &Tier) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let m = exe.parent()?.join("models");
    let d = if t.exe_rel.is_empty() {
        m
    } else {
        m.join(t.exe_rel)
    };
    d.is_dir().then_some(d)
}

/// 某个**具体目录**里缺了（或大小不对）的文件。空 = 就绪。
pub fn lacking_at(t: &Tier, dir: &Path) -> Vec<&'static str> {
    t.files
        .iter()
        .filter(|f| {
            let p = dir.join(f.rel);
            match std::fs::metadata(&p) {
                Ok(m) => {
                    if f.size == 0 {
                        m.len() == 0
                    } else {
                        m.len() != f.size
                    }
                }
                Err(_) => true,
            }
        })
        .map(|f| f.rel)
        .collect()
}

/// 下载目录里缺什么（设置窗「未下载（缺 N 个）」用这个）。
pub fn lacking(t: &Tier, root: &Path) -> Vec<&'static str> {
    lacking_at(t, &tier_dir(t, root))
}

pub fn is_ready_at(t: &Tier, dir: &Path) -> bool {
    lacking_at(t, dir).is_empty()
}

/// 就绪 = 下载目录里齐了 **或** 安装目录里已经有了。
///
/// 后者不能漏：本机部署（deploy-local.ps1）把模型装在 C:\Program Files\inklink\models，
/// 只查 %LOCALAPPDATA% 会显示「未下载」，用户点了就白下 229 MB。
pub fn is_ready(t: &Tier, root: &Path) -> bool {
    is_ready_at(t, &tier_dir(t, root)) || install_dir(t).is_some_and(|d| is_ready_at(t, &d))
}

/// 这个档位现在能用多少字节（设置窗显示「已就绪（30 MB）」用）。
pub fn have_bytes(t: &Tier, root: &Path) -> u64 {
    let local = tier_dir(t, root);
    if is_ready_at(t, &local) {
        return have_bytes_at(t, &local);
    }
    install_dir(t).map(|d| have_bytes_at(t, &d)).unwrap_or(0)
}

fn have_bytes_at(t: &Tier, dir: &Path) -> u64 {
    t.files
        .iter()
        .filter_map(|f| {
            let m = std::fs::metadata(dir.join(f.rel)).ok()?;
            (f.size == 0 || m.len() == f.size).then_some(m.len())
        })
        .sum()
}

pub fn total_bytes(t: &Tier) -> u64 {
    t.files.iter().map(|f| f.size).sum()
}

struct Status {
    path: PathBuf,
    tier: &'static str,
    last: Instant,
    last_pct: u64,
    warned: bool,
}

impl Status {
    fn new(t: &Tier, path: Option<&Path>) -> Self {
        Status {
            path: path.map(|p| p.to_path_buf()).unwrap_or_else(status_path),
            tier: t.key,
            last: Instant::now() - Duration::from_secs(60),
            last_pct: u64::MAX,
            warned: false,
        }
    }

    /// 写一行状态。`force=false` 时会按「百分比变了或过了 400ms」节流，
    /// 免得每读 256 KB 就刷一次盘（240 MB 会写近千次）。
    fn put(&mut self, state: &str, file: &str, done: u64, total: u64, msg: &str, force: bool) {
        let pct = if total == 0 { 0 } else { done * 100 / total };
        if !force && pct == self.last_pct && self.last.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.last = Instant::now();
        self.last_pct = pct;
        let line = format!(
            "{}|{}|{}|{}|{}|{}",
            state,
            self.tier,
            file,
            done,
            total,
            msg.replace(['\r', '\n', '|'], " ")
        );
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // 状态文件写不进去不致命（下载照样跑），但必须让人看见——本机 difile 这类
        // 过滤驱动会拦"新编译的未签名 exe 写 %LOCALAPPDATA%"，静默失败会让人以为下载卡死。
        if let Err(e) = std::fs::write(&self.path, format!("{line}\n")) {
            if !self.warned {
                self.warned = true;
                eprintln!("voice: 警告：写不了进度文件 {}：{e}", self.path.display());
            }
        }
    }
}

/// 下载一个档位。返回 Err 时状态文件里已经写好了 `fail|…`（设置窗直接显示）。
pub fn fetch(
    t: &'static Tier,
    root: &Path,
    mirror: Option<&str>,
    status: Option<&Path>,
    verbose: bool,
) -> Result<(), String> {
    let mut st = Status::new(t, status);
    let bases: Vec<String> = match mirror {
        Some(m) => vec![m.trim_end_matches('/').to_string()],
        None => MIRRORS.iter().map(|m| m.to_string()).collect(),
    };
    let dir = tier_dir(t, root);
    std::fs::create_dir_all(&dir).map_err(|e| {
        let msg = format!("建目录失败 {}：{e}", dir.display());
        st.put("fail", "", 0, 0, &msg, true);
        msg
    })?;

    for f in t.files {
        let dst = dir.join(f.rel);
        if std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0) == f.size && f.size > 0 {
            if verbose {
                println!("  已有 {}", f.rel);
            }
            continue;
        }
        let mut done_any = false;
        let mut last_err = String::new();
        for base in &bases {
            let url = format!("{base}{}", f.path);
            st.put("downloading", f.rel, 0, f.size, "", true);
            if verbose {
                println!("  下载 {url}");
            }
            let mut progress = |done: u64, total: Option<u64>| {
                // 显示用的总长优先用写死的那份：进度条宁可准，也不要跟着服务器飘
                let shown = if f.size > 0 {
                    f.size
                } else {
                    total.unwrap_or(0)
                };
                st.put("downloading", f.rel, done, shown, "", false);
            };
            match net::download(&url, &dst, (f.size > 0).then_some(f.size), &mut progress) {
                Ok(n) => {
                    st.put("downloading", f.rel, n, n, "done", true);
                    if verbose {
                        println!("    {} → {:.1} MB", f.rel, n as f64 / 1048576.0);
                    }
                    done_any = true;
                    break;
                }
                Err(e) => last_err = format!("{}：{e}", short_host(base)),
            }
        }
        if !done_any {
            let msg = format!("{} 下不下来（{last_err}）", f.rel);
            st.put("fail", f.rel, 0, f.size, &last_err, true);
            return Err(msg);
        }
    }

    if t.need_vad {
        if let Err(e) = ensure_vad(&dir, &mut st, &bases, verbose) {
            // VAD 缺失不致命：引擎会退化成定长切段（能转写，接缝处稍差）。
            st.put("done", "", 0, 0, &format!("已就绪，但 {e}"), true);
            eprintln!("voice: 警告：{e}（转写会退化成定长切段）");
            return Ok(());
        }
    }
    st.put("done", "", total_bytes(t), total_bytes(t), "", true);
    Ok(())
}

fn short_host(u: &str) -> &str {
    u.split("//")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or(u)
}

/// 保证 VAD 在位：先把安装目录里的现成文件复制过来（不花流量），没有再下载。
fn ensure_vad(dir: &Path, st: &mut Status, bases: &[String], verbose: bool) -> Result<(), String> {
    let dst = dir.join(VAD_NAME);
    if std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0) >= VAD_MIN {
        return Ok(());
    }
    // 1. 安装目录（deploy/安装包会在 exe 同目录的 models\ 里放一份）
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            for cand in [p.join("models").join(VAD_NAME), p.join(VAD_NAME)] {
                if std::fs::metadata(&cand).map(|m| m.len()).unwrap_or(0) >= VAD_MIN {
                    if std::fs::copy(&cand, &dst).is_ok() {
                        if verbose {
                            println!("  VAD 从 {} 复制", cand.display());
                        }
                        return Ok(());
                    }
                }
            }
        }
    }
    // 2. 镜像下载（大小写死：VAD 下坏了引擎会退化成定长切段，宁可当场报错）
    let mut last = String::new();
    for base in bases {
        let url = format!("{base}{VAD_PATH}");
        st.put("downloading", VAD_NAME, 0, VAD_SIZE, "", true);
        let mut progress = |done: u64, total: Option<u64>| {
            st.put(
                "downloading",
                VAD_NAME,
                done,
                total.unwrap_or(VAD_SIZE),
                "",
                false,
            );
        };
        match net::download(&url, &dst, Some(VAD_SIZE), &mut progress) {
            Ok(n) => {
                if verbose {
                    println!("  VAD 下好了（{n} 字节）");
                }
                return Ok(());
            }
            Err(e) => last = format!("{}：{e}", short_host(base)),
        }
    }
    Err(format!("没拿到 {VAD_NAME}（{last}）"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试用的临时根目录。
    ///
    /// 不放在 %TEMP%：本机的 difile 过滤驱动会拦"新编译出来的未签名 exe 写
    /// %LOCALAPPDATA%"（实测 create_dir_all 直接拒绝访问），放仓库 target/ 下不受影响。
    fn tmp_root(name: &str) -> std::path::PathBuf {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(name);
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn 档位键能查到() {
        assert!(tier("dictation").is_some());
        assert!(tier("meeting").is_some());
        assert!(tier("sensevoice").is_none());
    }

    #[test]
    fn 目录名和主程序查的一致() {
        // 这两个名字写错就等于下了模型但没人用，是最隐蔽的一类 bug
        assert_eq!(tier("dictation").unwrap().dir, "streaming-zh-14m");
        assert_eq!(tier("meeting").unwrap().dir, "sensevoice");
    }

    #[test]
    fn 总大小和实测一致() {
        // 数据来源：本机 C:\Program Files\inklink\models 里的真文件
        assert_eq!(total_bytes(tier("dictation").unwrap()), 30_975_688);
        assert_eq!(total_bytes(tier("meeting").unwrap()), 239_549_735);
    }

    #[test]
    fn 路径先斜杠且拼得上镜像() {
        for f in tier("meeting").unwrap().files {
            assert!(f.path.starts_with('/'), "{} 要以 / 开头", f.path);
            assert!(!f.path.contains("//"));
        }
        assert_eq!(
            format!("https://hf-mirror.com{}", tier("meeting").unwrap().files[0].path),
            "https://hf-mirror.com/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/main/model.int8.onnx"
        );
    }

    #[test]
    fn 空目录算缺文件() {
        let tmp = tmp_root("empty-tier");
        let t = tier("dictation").unwrap();
        // 用 lacking_at 而不是 is_ready：后者还会看安装目录，测试机上有模型就会晃
        assert!(!is_ready_at(t, &tmp));
        assert_eq!(lacking_at(t, &tmp).len(), 4);
        assert_eq!(have_bytes_at(t, &tmp), 0);
    }

    #[test]
    fn 大小不对也算缺() {
        let tmp = tmp_root("bad-size");
        let dir = tmp.join("streaming-zh-14m");
        std::fs::create_dir_all(&dir).unwrap();
        for f in tier("dictation").unwrap().files {
            std::fs::write(dir.join(f.rel), b"x").unwrap();
        }
        let t = tier("dictation").unwrap();
        assert!(!is_ready_at(t, &tmp));
        assert_eq!(lacking_at(t, &tmp).len(), 4);
    }
}
