# 本机构建 + 部署（开发用）
#
#   powershell -ExecutionPolicy Bypass -File tools\deploy-local.ps1            # 自增修订号 → 构建 → 部署
#   powershell -ExecutionPolicy Bypass -File tools\deploy-local.ps1 -NoBump    # 版本号不变，重新构建部署
#   powershell -ExecutionPolicy Bypass -File tools\deploy-local.ps1 -NoBuild   # 只把已有产物拷过去
#
# 为什么每次都要换 DLL 文件名：DLL 一旦被进程加载就卸不掉，同名覆盖注册表也指向旧文件，
# 只有「新文件名 + 改注册表 + 重启目标程序」才真正换上新代码。

param(
    [switch]$NoBump,
    [switch]$NoBuild,
    [switch]$SkipTest,
    # 只构建，不往 Program Files 铺、不改注册表、不启引擎（CI 用：那里没有 TSF 环境）
    [switch]$NoDeploy
)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\version.ps1"

if (-not $NoBump) { Step-InklinkVersion | Out-Null }
$version = Get-InklinkVersion
$root    = Get-InklinkRepoRoot
$tsf     = Join-Path $root 'tsf'

Write-Host "== inklink $version ==" -ForegroundColor Cyan

$dll64 = Join-Path $tsf 'target-static\release\inklink_tsf.dll'
$dll32 = Join-Path $tsf 'target-static\i686-pc-windows-msvc\release\inklink_tsf.dll'

# ── 构建 ───────────────────────────────────────────────────────
if (-not $NoBuild) {
    $start = Get-Date
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"   # 必须先修 PATH：Program Files 下的 GNU rustc 会盖掉 MSVC
    Push-Location $tsf
    try {
        if (-not $SkipTest) {
            Write-Host '[测试] cargo test --release' -ForegroundColor White
            cargo test --release
            if ($LASTEXITCODE -ne 0) { throw "单测失败（退出码 $LASTEXITCODE）" }
        }
        Write-Host '[构建] x64' -ForegroundColor White
        cargo build --release --lib --target-dir target-static
        $rc64 = $LASTEXITCODE
        Write-Host '[构建] x86' -ForegroundColor White
        cargo build --release --lib --target i686-pc-windows-msvc --target-dir target-static
        $rc32 = $LASTEXITCODE
    } finally { Pop-Location }

    # 设置窗（P2a）：独立小 exe，跟 DLL 放同一个目录，浮条菜单里的「设置…」会拉起它
    $settingsDir = Join-Path $root 'settings'
    if (Test-Path $settingsDir) {
        Write-Host '[构建] 设置窗' -ForegroundColor White
        Push-Location $settingsDir
        try { cargo build --release } finally { Pop-Location }
        if ($LASTEXITCODE -ne 0) { throw "设置窗构建失败（退出码 $LASTEXITCODE）" }
    }

    if ($rc64 -ne 0 -or $rc32 -ne 0) { throw "构建失败（cargo 退出码 x64=$rc64 x86=$rc32）" }
    # 产物必须是这次构建写出来的，否则等于把旧 DLL 换个新名字部署
    foreach ($p in @($dll64, $dll32)) {
        if (-not (Test-Path $p)) { throw "没产出：$p" }
        if ((Get-Item $p).LastWriteTime -lt $start) { throw "产物没更新：$p（最后写入 $((Get-Item $p).LastWriteTime.ToString('HH:mm:ss'))）" }
    }
}

# ── 部署 ───────────────────────────────────────────────────────
if ($NoDeploy) {
    Write-Host "== inklink $version 构建完成（-NoDeploy：没有部署）==" -ForegroundColor Green
    Write-Host "  $dll64"
    Write-Host "  $dll32"
    return
}

$PF      = 'C:\Program Files\inklink'
$ENG     = 'C:\inklink-engine'
$CLSID   = '{8F2A6C1E-4B3D-4F7A-9A21-5C6D7E8F9A0B}'
$target64 = Join-Path $PF "inklink_tsf_$version.dll"
$target32 = Join-Path $PF "inklink_tsf32_$version.dll"

New-Item -ItemType Directory -Force $PF | Out-Null
Copy-Item $dll64 $target64 -Force
Copy-Item $dll32 $target32 -Force

# 注册表指向新 DLL 必须紧跟拷贝 —— 后面任何一步失败（字体/设置窗被占用）都不能
# 把系统留在"新文件已拷、注册表还在指旧 DLL"的半吊子状态（2026-11-08 实际踩到）。
Set-ItemProperty "HKLM:\SOFTWARE\Classes\CLSID\$CLSID\InprocServer32" -Name '(default)' -Value $target64
Set-ItemProperty "HKLM:\SOFTWARE\Classes\Wow6432Node\CLSID\$CLSID\InprocServer32" -Name '(default)' -Value $target32

# 随包字体（朱雀仿宋）：AI 面板按 <DLL 目录>\fonts 私有加载
$fontsSrc = Join-Path $root 'installer\fonts'
if (Test-Path $fontsSrc) {
    New-Item -ItemType Directory -Force (Join-Path $PF 'fonts') | Out-Null
    try {
        Copy-Item "$fontsSrc\*" (Join-Path $PF 'fonts') -Force -ErrorAction Stop
    } catch {
        Write-Host "  字体跳过（正被占用，重启后重跑 -NoBump 即可）：$($_.Exception.Message)" -ForegroundColor Yellow
    }
}

# 语言列表里那一行的图标（DllRegisterServer 会按 DLL 同目录的 inklink.ico 找它）
$ico = Join-Path $root 'installer\inklink.ico'
if (Test-Path $ico) { Copy-Item $ico (Join-Path $PF 'inklink.ico') -Force
        $badge = Join-Path $root 'installer\inklink-badge.ico'
        if (Test-Path $badge) { Copy-Item $badge (Join-Path $PF 'inklink-badge.ico') -Force } }
# 设置窗图标变体（深海蓝底 + 冰蓝字，见 docs\brand\logo-usage.md 1.1e）。
# 设置窗按 exe 同目录找它，找不到退回 inklink.ico。
$setIco = Join-Path $root 'installer\inklink-settings.ico'
if (Test-Path $setIco) { Copy-Item $setIco (Join-Path $PF 'inklink-settings.ico') -Force }

# 设置窗：浮条菜单点「设置…」时按 DLL 同目录找它
# 会议页（M5.5）三件套：设置在 exe 同目录找它们
$meetingExe = Join-Path $root 'meeting\target\release\inklink-meeting.exe'
if (Test-Path $meetingExe) { Copy-Item $meetingExe (Join-Path $PF 'inklink-meeting.exe') -Force }
foreach ($f in 'record-voice.ps1', 'asr-sensevoice.py', 'meeting-record.ps1', 'meeting-schedule.ps1', 'meeting-remind.ps1') {
    $src = Join-Path $root "tools\$f"
    if (Test-Path $src) { Copy-Item $src (Join-Path $PF $f) -Force }
}

# 语音转写（M5.2）：inklink-voice.exe + sherpa-onnx 两件套 + 模型目录（models\sensevoice）
$voiceExe = Join-Path $root 'voice\target\release\inklink-voice.exe'
if (Test-Path $voiceExe) {
    Copy-Item $voiceExe (Join-Path $PF 'inklink-voice.exe') -Force
    # 运行库优先用仓库里那份（voice\vendor\win-x64），再回退到构建目录
    $vendored = Join-Path $root 'voice\vendor\win-x64'
    $shSrc = Join-Path $root 'voice\target\release'
    foreach ($d in 'sherpa-onnx-c-api.dll', 'onnxruntime.dll') {
        foreach ($cand in @((Join-Path $vendored $d), (Join-Path $shSrc $d))) {
            if (Test-Path $cand) { Copy-Item $cand (Join-Path $PF $d) -Force; break }
        }
    }
    # 模型目录：从开发机模型库拷 sensevoice 三件套 + 标点（有则拷）
    # 模型布局必须与 voice.exe/settings 的解析一致：models\ 下**直接**放
    # model.int8.onnx / tokens.txt / silero_vad.onnx（不带 sensevoice 子目录），
    # 标点放 models\punctuation\。第一版拷进 models\sensevoice\ 就是空转
    # —— exe 找不到模型全靠兜底路径才跑起来（2026-12-02 实测抓的）。
    $mdlSrc = 'C:\dsh\work\models\sherpa\sensevoice'
    $mdlDst = Join-Path $PF 'models'
    if (Test-Path $mdlSrc) {
        New-Item -ItemType Directory -Force $mdlDst | Out-Null
        foreach ($f in 'model.int8.onnx', 'tokens.txt', 'silero_vad.onnx') {
            $s2 = Join-Path $mdlSrc $f
            if (Test-Path $s2) { Copy-Item $s2 (Join-Path $mdlDst $f) -Force }
        }
        $punctSrc = 'C:\dsh\work\models\sherpa\punctuation'
        if (Test-Path $punctSrc) {
            New-Item -ItemType Directory -Force (Join-Path $PF 'models\punctuation') | Out-Null
            Copy-Item "$punctSrc\*" (Join-Path $PF 'models\punctuation\') -Force
        }
        # 流式模型（mic/listen 说话上屏，M5.1）：四件套 ~29.5MB，落 models\streaming-zh-14m
        $stSrc = 'C:\dsh\work\models\sherpa\streaming-zh-14m'
        if (Test-Path $stSrc) {
            $stDst = Join-Path $PF 'models\streaming-zh-14m'
            New-Item -ItemType Directory -Force $stDst | Out-Null
            Copy-Item "$stSrc\*" "$stDst\" -Force
        }
        Write-Host '  voice.exe + sherpa DLL + 模型已部署' -ForegroundColor Green
    }
}

$settingsExe = Join-Path $root 'settings\target\release\inklink-settings.exe'
if (Test-Path $settingsExe) {
    $dstSet = Join-Path $PF 'inklink-settings.exe'
    try {
        Copy-Item $settingsExe $dstSet -Force -ErrorAction Stop
    } catch {
        Write-Host "  设置窗跳过（先关掉「inklink 设置」再跑一次 -NoBump）：$($_.Exception.Message)" -ForegroundColor Yellow
    }
    # 应用程序清单：让设置窗用 comctl32 v6（视觉样式）。没有它复选框是 Win95 那个样子。
    # Windows 读的是同名 + .manifest，所以文件名必须逐字是 inklink-settings.exe.manifest。
    $manifest = Join-Path $root 'installer\inklink-settings.exe.manifest'
    if (Test-Path $manifest) {
        Copy-Item $manifest (Join-Path $PF 'inklink-settings.exe.manifest') -Force
    }
}

# 浮条现在画在 DLL 里（宿主进程内，搜狗那种），不再有独立的 inklink-ui.exe。
Set-ItemProperty "HKLM:\SOFTWARE\Classes\CLSID\$CLSID\InprocServer32" -Name '(default)' -Value $target64
Set-ItemProperty "HKLM:\SOFTWARE\Classes\Wow6432Node\CLSID\$CLSID\InprocServer32" -Name '(default)' -Value $target32

# 语言列表里那一行的小图标指到 inklink.ico。
# 不指 DLL：DLL 里没有编图标资源（build.rs 只写版本号），指过去系统会退回显示
# 「简体」两个字；而且每次部署 DLL 都换文件名，指 DLL 的话 IconFile 立刻变成死路径
# （2026-11-02 就是这么坏的：安装器写的是不带版本号的 inklink_tsf.dll，部署后那个文件没了）。
$iconPath = Join-Path $PF 'inklink.ico'
if (Test-Path $iconPath) {
    $profile = '{1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}'
    # 注意：这里**不能**用 $root 当循环变量——它上面存的是仓库根，被覆盖后
    # 后面的引擎同步、预热器编译会全部静默跳过（2026-12-01 抓到的真 bug：
    # "改了引擎、部署完还是老行为"多半就是这条）。
    foreach ($tipKey in @('HKLM:\SOFTWARE\Microsoft\CTF\TIP', 'HKLM:\SOFTWARE\Wow6432Node\Microsoft\CTF\TIP')) {
        $lp = "$tipKey\$CLSID\LanguageProfile\0x00000804\$profile"
        if (Test-Path $lp) {
            Set-ItemProperty $lp -Name 'IconFile'  -Value $iconPath
            Set-ItemProperty $lp -Name 'IconIndex' -Value 0 -Type DWord
        }
    }
}

# ── 清理旧 DLL ─────────────────────────────────────────────────
# DLL 被加载后不能热替换，所以每次部署都是新文件名 + 改注册表，旧文件会一直堆着。
# 这里删掉注册表已经不再引用的 inklink_tsf*.dll（包括 v19 时代的旧命名）。
# 被正在运行的程序占着的会删不掉 —— 跳过并提示，下次部署再收拾，不让它变成硬错误。
$keep = @($target64, $target32) | ForEach-Object { (Split-Path $_ -Leaf).ToLowerInvariant() }
$staleDlls = Get-ChildItem $PF -Filter 'inklink_tsf*.dll' -ErrorAction SilentlyContinue |
    Where-Object { $keep -notcontains $_.Name.ToLowerInvariant() -and $_.DirectoryName -eq $PF }
if ($staleDlls) {
    $removed = 0
    $locked  = @()
    foreach ($d in $staleDlls) {
        if (-not $d.FullName.StartsWith($PF + '\', [StringComparison]::OrdinalIgnoreCase)) { continue }
        try {
            Remove-Item $d.FullName -Force -ErrorAction Stop
            $removed++
        } catch {
            $locked += $d.Name
        }
    }
    if ($removed -gt 0) { Write-Host "  已清理旧 DLL $removed 个" -ForegroundColor DarkGray }
    if ($locked.Count -gt 0) {
        Write-Host ("  有 {0} 个旧 DLL 正被程序占用（重启那些程序后再跑一次 -NoBump 即可清掉）：{1}" -f $locked.Count, ($locked -join ', ')) -ForegroundColor Yellow
    }
}

# ── 引擎 ───────────────────────────────────────────────────────
# 把刚编出来的引擎同步过去。以前这里只"没在跑就启动"，编完的 exe 留在
# 源码目录里从不下发 —— 表现为"改了引擎、重启引擎还是老行为"
# （2026-11-11 实测：AI provider 改成 openai 后仍走 Ollama 协议）。
$engSrc = Join-Path $root 'rime-server\rime-server.exe'
if (Test-Path $engSrc) {
    $engDst = Join-Path $ENG 'rime-server.exe'
    if (-not (Test-Path $engDst) -or
        (Get-Item $engSrc).LastWriteTime -gt (Get-Item $engDst).LastWriteTime) {
        Get-Process rime-server -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 500
        New-Item -ItemType Directory -Force $ENG | Out-Null
        Copy-Item $engSrc $engDst -Force
        Write-Host '  引擎已更新' -ForegroundColor Green
    }
}

if (-not (Get-Process rime-server -ErrorAction SilentlyContinue)) {
    if (Test-Path (Join-Path $ENG 'rime-server.exe')) {
        # 输出重定向到文件：不重定向的话引擎会继承调用者的控制台/管道句柄，
        # 用 Start-Process -Wait -Redirect* 之类的调用会一直等不到 EOF（踩过好几次）。
        Start-Process (Join-Path $ENG 'rime-server.exe') -WorkingDirectory $ENG -WindowStyle Hidden `
            -RedirectStandardOutput (Join-Path $ENG 'rime-server.stdout.log') `
            -RedirectStandardError (Join-Path $ENG 'rime-server.stderr.log')
        Write-Host '  引擎已启动' -ForegroundColor Green
    } else {
        Write-Host "  警告：找不到 $ENG\rime-server.exe，引擎没起" -ForegroundColor Yellow
    }
}

# ── 开机预热：Run 指向 inklink-warm.exe（GUI，不出窗口）─────────
# rime-server 是 console 子系统：直接挂 Run，登录时系统会开一个终端窗口并常驻
# （2026-12-01 实测：引擎父进程 explorer，同一秒冒出 conhost + WindowsTerminal）。
# 计划任务那条也试过：任务拉起的引擎会以 0xC000013A（控制台被回收）十几分钟内退出，废弃。
$warmSrc = Join-Path $root 'warm\target\release\inklink-warm.exe'
$warmLog = Join-Path $env:TEMP 'inklink-warm-cargo.log'
# cargo 会把进度写到 stderr，而脚本全局是 $ErrorActionPreference = 'Stop'，
# 那样任何一行输出都变成终止错误（release.ps1 里踩过同一个坑）。临时切回 Continue。
$prevEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
& cargo build --release --manifest-path (Join-Path $root 'warm\Cargo.toml') *> $warmLog
if (-not (Test-Path $warmSrc)) {
    & cargo build --release --offline --manifest-path (Join-Path $root 'warm\Cargo.toml') *> $warmLog
}
$ErrorActionPreference = $prevEap
if (Test-Path $warmSrc) {
    $warmDst = Join-Path $PF 'inklink-warm.exe'
    try {
        Copy-Item $warmSrc $warmDst -Force -ErrorAction Stop
        Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'inklink-engine' -Value "`"$warmDst`""
        & schtasks /Delete /F /TN 'inklink-engine' 2>$null | Out-Null
        Write-Host '  开机预热已指向 inklink-warm.exe' -ForegroundColor Green
    } catch {
        Write-Host "  预热器跳过（可能被占用）：$($_.Exception.Message)" -ForegroundColor Yellow
    }
} else {
    Write-Host '  警告：预热器没编出来，登录不预热（引擎仍按需拉起）' -ForegroundColor Yellow
}

# ── 模糊音配置 ─────────────────────────────────────────────────
# 按 rime-config\fuzzy.yaml 生成引擎的 luna_pinyin_simp.custom.yaml；
# 内容没变就什么都不做（不会白白重启引擎）
& (Join-Path $PSScriptRoot 'apply-fuzzy.ps1') -Destination (Join-Path $ENG 'rime\user')

Write-Host ''
Write-Host "已部署 $version" -ForegroundColor Green
Write-Host "  64 位 : $target64"
Write-Host "  32 位 : $target32"
Write-Host '  已加载旧 DLL 的程序要重启一次才会用上新版本' -ForegroundColor Yellow