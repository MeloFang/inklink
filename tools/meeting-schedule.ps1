# 会议排期：从邀请里读出会议时间，排一个「会前 N 分钟提醒」的计划任务。
#
#   powershell -ExecutionPolicy Bypass -File tools\meeting-schedule.ps1 -InviteFile C:\invite.txt
#   powershell -ExecutionPolicy Bypass -File tools\meeting-schedule.ps1 -Invite "…会议时间：2026-12-02 16:30…" -RemindMinutes 5
#
# 设计（2026-12-02 按用户要求定）：
#   T-5min 提醒 → 用户当场选「替我入会」还是「我自己来」
#     · 替我入会 → T 时刻自动：唤起客户端 + 录系统声音 + 到点自动停 + 转写归档
#     · 我自己来 / 不管它（超时）→ 什么都不做，不留后台任务
#
# 为什么用计划任务而不是常驻进程：不用一直挂着监听，机器重启也不丢；
# 且任务只跑一次（/SC ONCE），跑完自己删，不留残留。
#
# 状态留痕：写 %LOCALAPPDATA%\inklink\meeting.scheduled（键=值，UTF-8），
# 设置窗会议页读它显示「已排期：12-03 16:30（会前 5 分钟提醒）」。

param(
    [string]$Invite = '',
    [string]$InviteFile = '',
    [ValidateRange(1, 120)][int]$RemindMinutes = 5,
    # 会议时长（分钟）：无人值守录音录这么久就自动停。邀请里写着"半小时左右"这类
    # 模糊说法时用它兜底；默认 45 分钟足够覆盖"半小時左右"的会。
    [ValidateRange(5, 600)][int]$DurationMinutes = 45,
    # 取消已排的提醒（设置窗会议页的「取消排期」按钮）：只删任务和状态，不看邀请
    [switch]$Cancel,
    [string]$StateFile = (Join-Path $env:LOCALAPPDATA 'inklink\meeting.scheduled')
)

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$taskName = 'inklink-meeting-remind'

# ── -1 取消排期 ───────────────────────────────────────────────
# 放在最前面：取消不需要邀请，也不该因为"邀请文件不存在"报错。
if ($Cancel) {
    try {
        Unregister-ScheduledTask -TaskName $taskName -Confirm:$false -ErrorAction SilentlyContinue
        if (Test-Path $StateFile) { Remove-Item $StateFile -Force -ErrorAction SilentlyContinue }
        Write-Output 'OK: 已取消排期（计划任务和状态都清掉了）'
    } catch {
        Write-Output "FAIL: 取消失败：$($_.Exception.Message)"
        exit 5
    }
    exit 0
}

# ── 0 邀请来源：-InviteFile 优先，其次 -Invite 写临时文件 ─────────
# 命令行传中文在 PS 5.1 里会被按 ANSI 解码搞坏，所以统一走文件。
$inv = $InviteFile
if (-not $inv -and $Invite) {
    $inv = Join-Path $env:LOCALAPPDATA 'inklink\meeting-invite.txt'
    New-Item -ItemType Directory -Force (Split-Path $inv -Parent) | Out-Null
    Set-Content -Path $inv -Value $Invite -Encoding UTF8
}
if (-not $inv -or -not (Test-Path $inv)) {
    Write-Output 'FAIL: 没给邀请（-Invite 或 -InviteFile）'
    exit 2
}

$text = Get-Content -Path $inv -Raw -Encoding UTF8

# ── 1 从邀请里读会议时间 ──────────────────────────────────────
# 已知格式（移动会议实测）：`会议时间：2026-12-02  16:30  (GMT+08:00) …`
# 也兼容 2026/12/2、2026年12月2日、12月2日 16:30、只有 16:30。
$start = $null
$patterns = @(
    '(?<y>20\d{2})[-/年](?<mo>\d{1,2})[-/月](?<d>\d{1,2})日?\s+(?<h>\d{1,2}):(?<mi>\d{2})',
    '(?<mo>\d{1,2})月(?<d>\d{1,2})日\s+(?<h>\d{1,2}):(?<mi>\d{2})',
    '(?<h>\d{1,2}):(?<mi>\d{2})\s*(?:开始|开会)'
)
foreach ($p in $patterns) {
    $m = [regex]::Match($text, $p)
    if (-not $m.Success) { continue }
    $now = Get-Date
    $y = if ($m.Groups['y'].Success) { [int]$m.Groups['y'].Value } else { $now.Year }
    $mo = [int]$m.Groups['mo'].Value
    $d = [int]$m.Groups['d'].Value
    $h = [int]$m.Groups['h'].Value
    $mi = [int]$m.Groups['mi'].Value
    try { $start = Get-Date -Year $y -Month $mo -Day $d -Hour $h -Minute $mi -Second 0 } catch { $start = $null }
    if ($start -and -not $m.Groups['y'].Success -and $start -lt $now.AddMinutes(-30)) {
        # 只写了月日、且已过去 → 认为说的是明天
        $start = $start.AddDays(1)
    }
    if ($start) { break }
}
if (-not $start) {
    Write-Output 'FAIL: 邀请里没认出会议时间（要能读到 2026-12-02 16:30 这类写法）'
    exit 3
}

$remindAt = $start.AddMinutes(-$RemindMinutes)
if ($remindAt -le (Get-Date)) {
    Write-Output ("FAIL: 会议时间 {0:MM-dd HH:mm} 已经过了（或不足 {1} 分钟），没法排期" -f $start, $RemindMinutes)
    exit 4
}

# ── 2 排「会前提醒」计划任务 ─────────────────────────────────
$remindScript = Join-Path $here 'meeting-remind.ps1'
if (-not (Test-Path $remindScript)) { Write-Output "FAIL: 缺 $remindScript"; exit 1 }

# 用 Register-ScheduledTask 而不是 schtasks.exe：
# schtasks 的 /TR 参数里有空格时，PowerShell 传给原生 exe 会按空格拆开，
# 报 "Invalid argument/option - 'Files\inklink\meeting-remind.ps1 ...'"（实测踩过）。
# ScheduledTasks 模块的 -Argument 是整串字符串，引号由它自己处理。
$arg = '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "{0}" -InviteFile "{1}" -StartAt "{2}" -DurationMinutes {3} -RemindMinutes {4}' -f `
    $remindScript, $inv, $start.ToString('s'), $DurationMinutes, $RemindMinutes
try {
    Unregister-ScheduledTask -TaskName $taskName -Confirm:$false -ErrorAction SilentlyContinue
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument $arg
    $trigger = New-ScheduledTaskTrigger -Once -At $remindAt
    $principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Limited
    Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger `
        -Principal $principal -Force | Out-Null
} catch {
    Write-Output "FAIL: 建计划任务失败：$($_.Exception.Message)"
    exit 5
}

# ── 3 状态留痕（设置窗读它显示排期）─────────────────────────
$dir = Split-Path $StateFile -Parent
if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
@(
    "start=$($start.ToString('s'))",
    "remindAt=$($remindAt.ToString('s'))",
    "remindMinutes=$RemindMinutes",
    "durationMinutes=$DurationMinutes",
    "inviteFile=$inv",
    "task=$taskName"
) | Set-Content -Path $StateFile -Encoding UTF8

Write-Output ("OK: 已排期 {0:MM-dd HH:mm} 开会，{1:MM-dd HH:mm} 提醒（{2} 分钟前）；无人值守录音上限 {3} 分钟" -f `
    $start, $remindAt, $RemindMinutes, $DurationMinutes)