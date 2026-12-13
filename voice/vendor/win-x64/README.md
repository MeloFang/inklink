# 语音运行库（Windows x64）

这两个 DLL 是 `inklink-voice.exe` 的运行时依赖，必须和 exe 放在同一目录：

| 文件 | 大小 | 作用 |
|:---|:---|:---|
| `sherpa-onnx-c-api.dll` | 4.6 MB | sherpa-onnx 的 C API（`voice/src/ffi.rs` 按它的头文件逐字段声明结构体） |
| `onnxruntime.dll` | 17 MB | ONNX Runtime，版本号取自文件版本资源：**1.28.2** |

## 为什么破例放进 git

其余二进制（词库、ASR 模型）一律不进仓库，这两个是例外：

1. 它们不是模型，是**可执行代码的依赖**，缺了 `inklink-voice.exe` 直接起不来；
2. 发布包必须完整。2026-12-13 的 2.2.33 就是因为打包机上没有这两个文件、`release.ps1`
   静默跳过，发出去一个"有语音 exe、没有运行库"的包 —— 用户点语音只会看到加载失败；
3. 这台开发机的出口到 GitHub release 只有 2–20 KB/s 且频繁重置，21 MB 拉不下来，
   而 CI 上用 `tools/fetch-sherpa.ps1` 去上游取又要先确定版本号。

## 版本与来源

- 取自 sherpa-onnx 的 Windows 共享库发行物（`sherpa-onnx-*-win-x64-shared*.tar.bz2`）。
- 二进制里能搜到 `1.12.30` 与 "From sherpa-onnx v1.12.15…" 两种版本痕迹，**没能最终确认**
  是哪一个 tag 打出来的；`onnxruntime.dll` 的文件版本是 1.28.2。
- 因此这份二进制以"**本机长期验证过的那一份**"为准：`voice/` 的全部单测、真实会议转写、
  28.3 s 语音回归（5 段 / 107 字）都是用它跑出来的。
- 若要换成上游新版本，**必须**重新核对 `voice/src/ffi.rs` 里的结构体字段与
  `sizeof` 断言，并重跑一遍 `inklink-voice.exe transcribe` 回归；不能只是替换文件。

## 许可

sherpa-onnx 与 ONNX Runtime 均为 Apache-2.0，随本项目（GPL-3.0）一起再分发是允许的；
保留各自的许可与版权声明即可。

## 谁在用

- `tools/release.ps1`：优先从这里拷进发布包；这里也没有才去 `voice/target/release` 找；
  两处都没有就直接**报错中止**（不允许再出现静默跳过的包）。
- `tools/deploy-local.ps1`：本机部署同样按这个顺序找。
