# 会前提醒：弹一个带倒计时的选择框，决定「替我入会」还是「我自己来」。
#
# 由 meeting-schedule.ps1 排的计划任务在 T-RemindMinutes 调起，不手动跑。
#
# 用 WScript.Shell.Popup 而不是 WinForms：
#   · 它是系统原生消息框，支持**倒计时自动关闭**（WinForms 的 MessageBox 不行）
#   · 不依赖 .NET WinForms 加载，冷启动快、在计划任务会话里也稳
# 返回值：6=是（替我入会）｜7=否（我自己来）｜-1=超时（等同"我自己来"，安全默认）
#
# 安全默认很关键：无人值守录系统声音是"用户显式授权"的行为，
# **超时绝不自动录**——宁可漏记，也不能在用户没确认时偷偷录音。

param(
    [Parameter(Mandatory = $true)][string]$InviteFile,
    [Parameter(Mandatory = $true)][string]$StartAt,
    [int]$DurationMinutes = 45,
    [int]$RemindMinutes = 5,
    [int]$TimeoutSeconds = 60,
    # 仅测试/回归用：6=强制按「是」7=强制按「否」，跳过弹框。
    # 生产路径不传（必须用户在弹框里点）。
    [int]$ForceAnswer = 0,
    [string]$StageFile = (Join-Path $env:LOCALAPPDATA 'inklink\meeting.stage')
)

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$autoTask = 'inklink-meeting-auto'

function Write-Stage([string]$text) {
    try {
        $dir = Split-Path $StageFile -Parent
        if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
        Add-Content -Path $StageFile -Value ("{0}|{1}" -f $text, (Get-Date -Format s)) -Encoding UTF8
    } catch { }
}

$start = [datetime]::Parse($StartAt)
$left = [int][Math]::Max(0, ($start - (Get-Date)).TotalMinutes)

# 提醒这一条本身跑完就删（一次性）
try { Unregister-ScheduledTask -TaskName 'inklink-meeting-remind' -Confirm:$false -ErrorAction SilentlyContinue } catch { }

$msg = @"
{0} 分钟后开会（{1:MM-dd HH:mm} 开始）。

要我替你入会并自动记录吗？

「是」— 替你入会：自动唤起客户端、录电脑里的声音，到点自动停，
       转写成文字稿归档到会议记录目录（不会上传，只在本地）。
「否」— 你自己入会，我不做任何事。

不选的话 {2} 秒后自动按「否」处理（不会录音）。
"@ -f $left, $start, $TimeoutSeconds

if ($ForceAnswer -eq 6 -or $ForceAnswer -eq 7) {
    $answer = $ForceAnswer
} else {
    $shell = New-Object -ComObject WScript.Shell
    # 4+64 = 是/否按钮 + 信息图标；返回 6=是 7=否 -1=超时
    $answer = $shell.Popup($msg, $TimeoutSeconds, 'inklink 会议提醒', 4 + 64)
}

if ($answer -eq 6) {
    # 替我入会：排一个 T 时刻的一次性任务
    $recordScript = Join-Path $here 'meeting-record.ps1'
    if (-not (Test-Path $recordScript)) {
        Write-Stage '排期失败：缺 meeting-record.ps1'
        exit 1
    }
    # 同 meeting-schedule.ps1：用 ScheduledTasks 模块，避免 schtasks 的 /TR 拆词坑
    try {
        Unregister-ScheduledTask -TaskName $autoTask -Confirm:$false -ErrorAction SilentlyContinue
        $arg = '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "{0}" -InviteFile "{1}" -MaxMinutes {2}' -f `
            $recordScript, $InviteFile, $DurationMinutes
        $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument $arg
        $trigger = New-ScheduledTaskTrigger -Once -At $start
        $principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Limited
        Register-ScheduledTask -TaskName $autoTask -Action $action -Trigger $trigger `
            -Principal $principal -Force | Out-Null
    } catch {
        Write-Stage "自动入会排期失败：$($_.Exception.Message)"
        exit 1
    }
    Write-Stage ("已排期 {0:HH:mm} 自动入会听记（上限 {1} 分钟）" -f $start, $DurationMinutes)
} else {
    # 否 / 超时：什么都不做，并清掉可能残留的自动任务
    try { Unregister-ScheduledTask -TaskName $autoTask -Confirm:$false -ErrorAction SilentlyContinue } catch { }
    $why = if ($answer -eq 7) { '你自己入会' } else { '未确认（超时），不录音' }
    Write-Stage ("会议 {0:HH:mm}：{1}，未开自动听记" -f $start, $why)
}
exit 0