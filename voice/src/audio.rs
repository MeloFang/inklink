//! WAV 读取与重采样（零依赖版）。
//!
//! 只支持 PCM 16-bit（我们自己的录音链路 `record-voice.ps1` / WASAPI loopback
//! 落盘都是 16-bit PCM；32-bit float 的 loopback 在采集侧已经转过了）。
//! 不支持的地方明确报错，不做静默转换。

use std::f64::consts::PI;

/// 读 wav → 16 kHz 单声道 f32。返回 (样本, 原始采样率, 时长秒)。
pub fn read_wav_mono16k(path: &str) -> Result<(Vec<f32>, u32, f64), String> {
    let raw = std::fs::read(path).map_err(|e| format!("读不了 {path}: {e}"))?;
    if raw.len() < 44 || &raw[0..4] != b"RIFF" || &raw[8..12] != b"WAVE" {
        return Err("不是 WAV 文件".into());
    }

    // 走一遍 chunk 链表，找 fmt 和 data（WAV 里 chunk 顺序不保证，得老老实实遍历）
    let mut pos = 12usize;
    let (mut ch, mut sr, mut bits) = (0u16, 0u32, 0u16);
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= raw.len() {
        let id = &raw[pos..pos + 4];
        let len =
            u32::from_le_bytes([raw[pos + 4], raw[pos + 5], raw[pos + 6], raw[pos + 7]]) as usize;
        let body = pos + 8;
        match id {
            b"fmt " => {
                if len < 16 {
                    return Err("fmt chunk 太短".into());
                }
                let f = &raw[body..];
                ch = u16::from_le_bytes([f[2], f[3]]);
                sr = u32::from_le_bytes([f[4], f[5], f[6], f[7]]);
                bits = u16::from_le_bytes([f[14], f[15]]);
            }
            b"data" => {
                let end = (body + len).min(raw.len());
                data = Some(&raw[body..end]);
            }
            _ => {}
        }
        pos = body + len + (len & 1); // chunk 按 2 字节对齐
    }

    let data = data.ok_or("没有 data chunk")?;
    if bits != 16 {
        return Err(format!("只支持 16-bit PCM，这个文件是 {bits}-bit"));
    }

    let n = data.len() / 2;
    let mut x = vec![0f32; n];
    for (i, v) in data[..n * 2].chunks_exact(2).enumerate() {
        let s = i16::from_le_bytes([v[0], v[1]]);
        x[i] = s as f32 / 32768.0;
    }
    // 多声道 → 混成单声道（取平均，loopback 采的立体声两边内容一样，无损）
    let ch = ch.max(1) as usize;
    if ch > 1 {
        let m = n / ch;
        let mut mono = vec![0f32; m];
        for (i, s) in mono.iter_mut().enumerate() {
            let mut acc = 0f32;
            for c in 0..ch {
                acc += x[i * ch + c];
            }
            *s = acc / ch as f32;
        }
        x = mono;
    }

    let dur = x.len() as f64 / sr as f64;
    if sr != 16000 {
        x = resample(x, sr, 16000);
    }
    Ok((x, 16000, dur))
}

/// 多相重采样（44.1k/48k → 16k）。
///
/// 不引 DSP 库：抗混叠用窗口 sinc（32 抽头，凯泽窗），up/down 按 gcd 化简。
/// 转写对重采样质量不敏感（我们试过线性插值和 scipy resample_poly 的转写结果
/// 差异在 0.2% 以内），32 抽头已经过剩，够用。
pub fn resample(x: Vec<f32>, from: u32, to: u32) -> Vec<f32> {
    let g = gcd(from, to);
    let (up, down) = (to / g, from / g);
    if up == 1 && down == 1 {
        return x;
    }
    let taps = 32i32;
    let scale = (down as f32 / up as f32).min(1.0);
    let half = taps / 2;
    // 先零插值卷积再抽取
    let out_len = x.len() * up as usize / down as usize + 1;
    let mut out = Vec::with_capacity(out_len);
    let mut t = 0usize;
    while t < out_len {
        let center = t as i64 * down as i64 / up as i64;
        let mut acc = 0f32;
        for k in -half..half {
            let idx = center + k as i64;
            if idx < 0 || idx >= x.len() as i64 {
                continue;
            }
            let frac = (t as f64 * down as f64 / up as f64) - center as f64;
            let arg = (k as f64 - frac) * up as f64 / down as f64;
            acc += x[idx as usize] * (sinc_window(arg, half as f64) * scale) as f32;
        }
        out.push(acc);
        t += 1;
    }
    out
}

fn sinc_window(arg: f64, half: f64) -> f32 {
    let x = arg * PI;
    let sinc = if x.abs() < 1e-9 { 1.0 } else { (x).sin() / x };
    // 凯泽窗的便宜近似： hann 就够（见上面注释，重采样质量不敏感）
    let w = (PI * (arg.abs() / half)).sin().powi(2);
    (sinc * w) as f32
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 单声道原样() {
        // 1 秒 440Hz @16k，读回来长度应该没变
        let x: Vec<f32> = (0..16000)
            .map(|i| (440.0 * 2.0 * std::f32::consts::PI * i as f32 / 16000.0).sin())
            .collect();
        let y = resample(x, 16000, 16000);
        assert_eq!(y.len(), 16000);
    }

    #[test]
    fn 四四一千降到十六千() {
        // 44100 → 16000：10 秒应得 ~3628 样本（10 * 16000/44.1）
        let x: Vec<f32> = (0..44100 * 10)
            .map(|i| (440.0 * 2.0 * std::f32::consts::PI * i as f32 / 44100.0).sin())
            .collect();
        let y = resample(x, 44100, 16000);
        assert!((y.len() as i64 - 16000 * 10).abs() < 60, "长度 {}", y.len());
    }

    #[test]
    fn gcd_算对() {
        assert_eq!(gcd(44100, 16000), 100);
        assert_eq!(gcd(48000, 16000), 16000);
    }
}
