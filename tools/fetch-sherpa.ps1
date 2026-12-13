# 取 sherpa-onnx 的 Windows 运行库（sherpa-onnx-c-api.dll + onnxruntime.dll）。
#
#   powershell -ExecutionPolicy Bypass -File tools\fetch-sherpa.ps1
#   powershell -ExecutionPolicy Bypass -File tools\fetch-sherpa.ps1 -Dest D:\tmp -Version 1.12.15
#
# 为什么需要这个：这两个 DLL 加起来 21 MB，走 .gitignore 不进仓库（二进制不放 git）；
# 开发机是手工塞进 voice\target\release 的，于是 CI 打包时"文件不存在就跳过"，
# 打出一个**有 inklink-voice.exe、没有运行库**的包 —— 2.2.33 就是这么发出去的，
# 语音功能在用户机器上直接报"加载不了 sherpa"。现在 release.ps1 缺文件时调这个补。
#
# 版本钉死在 $Version：ffi.rs 里的结构体布局是对着 c-api.h 逐个字段核过并用
# sizeof 断言钉住的，换版本必须重新核对，不能悄悄跟着上游漂。

param(
    # 必须显式给版本！我们手上这份运行库到底是哪个 tag 打出来的没最终确认
    # （二进制里有 1.12.15 与 1.12.30 两种痕迹），所以不敢给默认值 ——
    # 换版本必须重新核对 voice/src/ffi.rs 的结构体字段与 sizeof 断言。
    [Parameter(Mandatory = $true)][string]$Version,
    # 拷到哪；默认 voice\target\release（voice 构建产物旁边，release.ps1 从这里取）
    [string]$Dest = '',
    # 下载缓存与断点续传的落地目录
    [string]$CacheDir = ''
)

$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot -Parent
if (-not $Dest) { $Dest = Join-Path $root 'voice\target\release' }
if (-not $CacheDir) { $CacheDir = Join-Path $root 'vendor\downloads' }
New-Item -ItemType Directory -Force $Dest    | Out-Null
New-Item -ItemType Directory -Force $CacheDir | Out-Null

$asset = "sherpa-onnx-v$Version-win-x64-shared-no-tts.tar.bz2"
$url   = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v$Version/$asset"
$tar   = Join-Path $CacheDir $asset

if (-not (Test-Path $tar)) {
    Write-Host "  下载 $asset（约 21 MB）..."
    # 用 curl.exe（Win10 1803+ 自带）：断点续传、跟随重定向、失败能看出是哪一步
    & curl.exe -sSL --ssl-no-revoke -C - -o $tar $url
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $tar)) {
        throw "下载失败：$url（curl exit $LASTEXITCODE）。手动下好放到 $tar 也行。"
    }
} else {
    Write-Host "  用缓存 $tar"
}

# tar.exe 也是 Win10 1803+ 自带（bsdtar），解 bz2 不用额外依赖
$tmp = Join-Path $env:TEMP ("inklink-sherpa-" + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    & tar.exe -xjf $tar -C $tmp
    if ($LASTEXITCODE -ne 0) { throw "解压失败（tar exit $LASTEXITCODE）：$tar" }
    $copied = 0
    foreach ($dll in @('sherpa-onnx-c-api.dll', 'onnxruntime.dll')) {
        $hit = Get-ChildItem -Path $tmp -Recurse -Filter $dll -File | Select-Object -First 1
        if (-not $hit) { throw "压缩包里没有 $dll —— 上游改了包结构，检查 $asset" }
        Copy-Item $hit.FullName (Join-Path $Dest $dll) -Force
        $mb = [math]::Round($hit.Length / 1MB, 1)
        $sha = (Get-FileHash $hit.FullName -Algorithm SHA256).Hash.Substring(0, 12)
        Write-Host ("  {0,-26} {1,5} MB  sha256:{2}..." -f $dll, $mb, $sha)
        $copied++
    }
    if ($copied -ne 2) { throw "只取到 $copied 个 DLL（要 2 个）" }
    Write-Host "  已放进 $Dest" -ForegroundColor Green
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
