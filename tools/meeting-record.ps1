# 线上听记一键编排：粘邀请 → 唤起客户端 → 自动 loopback 录音 → 停止后自动转写出 .md。
#
#   powershell -ExecutionPolicy Bypass -File tools\meeting-record.ps1 -InviteFile C:\invite.txt
#   powershell -ExecutionPolicy Bypass -File tools\meeting-record.ps1 -Invite "腾讯会议邀请...会议号 123"
#
# 这条脚本只做"串起来"，本身不录音、不转写，全复用已实测跑通的零件：
#   1) inklink-meeting.exe --launch  解析邀请并唤起客户端（黑盒，不逆向）
#   2) record-voice.ps1 -Source loopback  采默认输出设备的声音，录到 rec.stop 出现
#   3) asr-sensevoice.py --status         会后台上把 wav 转成 .md
# 客户端是黑盒、没有"入会成功"信号，所以"开始录音"靠的是"唤起后固定等几秒"，
# 交给用户用停止按钮控制结束；超时上限透传给 record-voice 兜底。

param(
    [string]$Invite = '',
    [string]$InviteFile = '',
    [int]$JoinDelaySeconds = 3,
    [ValidateRange(1, 1440)][int]$MaxMinutes = 180,
    # 采哪个声音：''  = 默认扬声器 loopback（人要在电脑前听会）
    #           名字 = 按采集设备名采（虚拟声卡场景：客户端输出到 CABLE Input，
    #                  这里传 'CABLE Output'，人离开电脑也不影响录音）
    [string]$AudioDevice = '',
    # 连续静音多少分钟自动停（0=不启用）。无人值守听会默认 5 分钟：
    # 会议提前散了不会白录到 40 分钟上限（2026-12-03 实际踩到）。
    [ValidateRange(0, 120)][int]$SilenceMinutes = 5,
    [string]$StageFile = (Join-Path $env:LOCALAPPDATA 'inklink\meeting.stage')
)

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot

function Write-Stage([string]$text) {
    # 每行一条「阶段|ISO时间戳」，设置窗定时器读最后一条展示。和 asr.status 一个套路。
    if (-not $StageFile) { return }
    try {
        $dir = Split-Path $StageFile -Parent
        if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
        Add-Content -Path $StageFile -Value ("{0}|{1}" -f $text, (Get-Date -Format s)) -Encoding UTF8
    } catch { }
}

# 邀请来源：-InviteFile 优先，其次 -Invite 文本写进临时文件。解析器读文件最稳（命令行中文易炸）。
$inv = $InviteFile
if (-not $inv -and $Invite) {
    $inv = Join-Path $env:TEMP 'inklink-invite.txt'
    Set-Content -Path $inv -Value $Invite -Encoding UTF8
}
if (-not $inv -or -not (Test-Path $inv)) {
    Write-Host '没给邀请：用 -Invite 传文本，或 -InviteFile 指个文件。'
    exit 2
}

$meetExe = Join-Path $here 'inklink-meeting.exe'
if (-not (Test-Path $meetExe)) { Write-Host "找不到 $meetExe（重新部署一次）"; exit 1 }

# 每次从头写，别和上一次听记的阶段串台。
if ($StageFile) {
    $sd = Split-Path $StageFile -Parent
    if (-not (Test-Path $sd)) { New-Item -ItemType Directory -Path $sd -Force | Out-Null }
    Set-Content -Path $StageFile -Value '' -Encoding UTF8 -NoNewline
}

# ── 1 唤起客户端 ──────────────────────────────────────────
Write-Stage '解析邀请并唤起客户端…'
$out = & $meetExe $inv --launch 2>&1 | Out-String
$lines = $out -split "`r?`n" | ForEach-Object { $_.Trim() }
$subject = ($lines | Where-Object { $_ -like '主题*' } | Select-Object -First 1)
# 归档标题：优先邀请里的主题/正文第一句；没有就用「客户端+会议号」，
# 绝不拿录音时间戳当标题（2026-12-03 的纪要是 2026-12-03-meet-20261203-085636，
# 一眼看不出是哪个会）。
$title = ''
if ($subject -and $subject -match '主题\s*[:：]\s*(.+)$') { $title = $Matches[1].Trim() }
if (-not $title -or $title -match '^（没抽到）$|^（空）$') {
    $client = ($lines | Where-Object { $_ -like '客户端*' } | Select-Object -First 1)
    $no = ($lines | Where-Object { $_ -like '会议号*' } | Select-Object -First 1)
    $c = if ($client -match '[:：]\s*(.+)$') { $Matches[1].Trim() } else { '' }
    $n = if ($no -match '[:：]\s*(\d+)$') { $Matches[1].Trim() } else { '' }
    $title = (@($c, $n) | Where-Object { $_ }) -join ' '
}
if (-not $title) { $title = '会议' }
Write-Stage "标题：$title"
if ($out -match '唤起失败|无法确定') {
    Write-Host "唤起客户端失败：`n$out"
    Write-Stage '唤起失败，未录音'
    exit 1
}
Write-Host $out

# ── 2 等客户端起来再开始采音 ───────────────────────────────
Write-Stage "已唤起，${JoinDelaySeconds}秒后开始录音"
Start-Sleep -Seconds $JoinDelaySeconds

# ── 3 loopback 录音（录到 rec.stop 出现，或到 MaxMinutes 上限）──
# 自己定 wav 路径，用 -Out 传给 record-voice，避免解析它的输出（Write-Host 不进管道）。
$recScript = Join-Path $here 'record-voice.ps1'
$dir = Join-Path $env:LOCALAPPDATA 'inklink\record'
try {
    $cfg = Get-ItemProperty 'HKCU:\Software\inklink\Config' -Name RecordDir -ErrorAction Stop
    if ($cfg.RecordDir -and $cfg.RecordDir.Trim()) { $dir = $cfg.RecordDir.Trim() }
} catch { }
$wav = Join-Path $dir ("meet-" + (Get-Date -Format 'yyyyMMdd-HHmmss') + ".wav")
Write-Stage '录音中（点停止结束）'
if ($AudioDevice) {
    & $recScript -Source device -DeviceName $AudioDevice -Out $wav -MaxMinutes $MaxMinutes -SilenceMinutes $SilenceMinutes
} else {
    & $recScript -Source loopback -Out $wav -MaxMinutes $MaxMinutes -SilenceMinutes $SilenceMinutes
}
if (-not (Test-Path $wav)) { Write-Host '录音没产出 wav，停在这。'; exit 1 }

# ── 4 会后自动转写出 .md ──────────────────────────────────
# 优先 inklink-voice.exe（Rust+ONNX，模型自带、不依赖 Python，ADR-0011）；
# 没装 voice.exe 或没模型时回落到 asr-sensevoice.py（老机器路径）。
$md = [System.IO.Path]::ChangeExtension($wav, '.md')
$asrStatus = Join-Path $env:LOCALAPPDATA 'inklink\asr.status'
Write-Stage '转写中…'
$voiceExe = Join-Path $here 'inklink-voice.exe'
$voiceModel = Join-Path $here 'models'
$usedVoice = $false
if ((Test-Path $voiceExe) -and (Test-Path (Join-Path $voiceModel 'model.int8.onnx'))) {
    & $voiceExe transcribe $wav --model-dir $voiceModel --threads 4 --archive --status $asrStatus --title $title
    $usedVoice = $true
} else {
    $asr = Join-Path $here 'asr-sensevoice.py'
    $env:ASR_STATUS_FILE = $asrStatus
    & python $asr --wav $wav --seconds 10800 --archive --status $asrStatus --title $title
}
# --archive 的落点在脚本里算（<笔记目录>\会议记录\…），从状态文件的"完成|路径"取回来
if (Test-Path $asrStatus) {
    # 必须显式 -Encoding UTF8：PS 5.1 的 Get-Content 默认按 ANSI(GBK) 读，
    # 中文「完成」会变成乱码，正则永远匹配不上 → 明明归档成功却报"转写失败"
    # （2026-12-03 实际踩到：纪要文件在、却提示失败）。
    $lastLine = (Get-Content $asrStatus -Tail 1 -Encoding UTF8) -as [string]
    if ($lastLine -match '^完成\|([^|]+)') { $md = $Matches[1].Trim() }
}
if (Test-Path $md) {
    Write-Stage "完成：$md"
    Write-Host "文字稿：$md"
} else {
    Write-Stage '转写失败，wav 仍在'
    if ($usedVoice) { Write-Host "转写没出 .md（voice.exe 失败，看 asr.status）。wav：$wav" }
    else { Write-Host "转写没出 .md（需要 python + funasr）。wav：$wav" }
    exit 1
}
