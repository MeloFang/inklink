# 给设置窗逐页截图：改完界面用它自检（八页各一张）。
#
#   powershell -ExecutionPolicy Bypass -File tools\shot-settings.ps1
#   powershell -ExecutionPolicy Bypass -File tools\shot-settings.ps1 -OutDir C:\tmp\shots -Exe "C:\Program Files\inklink\inklink-settings.exe"
#
# 为什么要这个而不是手按 PrintScreen：
#   1) 切页之后必须 `RedrawWindow(RDW_INVALIDATE|RDW_ERASE|RDW_ALLCHILDREN|RDW_UPDATENOW)`
#      再抓，否则 `PrintWindow` 拿到的是**切换前的父窗口表面** —— 表现为"卡片边框消失"
#      这种假 bug（2.2.35 排查时白查了一轮，见 HANDOFF）。
#   2) 页序→按钮 ID 是 `2001 + 页序`；不要手算错。
#   3) 固定按窗口矩形裁，八张图尺寸一致，方便并排对比。
#
# 前提：本机已部署当前版本的 inklink-settings.exe（tools\deploy-local.ps1 之后）。

param(
    # 只截某一页（2001–2008）；不给就截全部
    [int]$Tab = 0,
    [string]$OutDir = "",
    [string]$Exe = "C:\Program Files\inklink\inklink-settings.exe"
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if (-not $OutDir) { $OutDir = Join-Path $root 'docs\design\current' }
New-Item -ItemType Directory -Force $OutDir | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type -Path (Join-Path $PSScriptRoot 'shot-settings-win.cs')

# 页序 → 文件名（和 PAGE_TITLES 一致，改页名时记得同步这里）
$pages = @(
    @{ Id = 2001; Name = 'input' },
    @{ Id = 2002; Name = 'look' },
    @{ Id = 2003; Name = 'learn' },
    @{ Id = 2004; Name = 'corpus' },
    @{ Id = 2005; Name = 'ai' },
    @{ Id = 2006; Name = 'meeting' },
    @{ Id = 2007; Name = 'voice' },
    @{ Id = 2008; Name = 'about' }
)
if ($Tab -ne 0) { $pages = @($pages | Where-Object { $_.Id -eq $Tab }) }
if ($pages.Count -eq 0) { throw "没有这个页：$Tab（有效 2001–2008）" }
if (-not (Test-Path $Exe)) { throw "找不到 $Exe —— 先跑 tools\deploy-local.ps1" }

function Get-MainWindow([System.Diagnostics.Process]$proc) {
    # 按窗口类名 inklink-settings 找，不用 MainWindowHandle：exe 是控制台子系统
    # （为了 --import 命令行模式），从命令行拉起时会多一个控制台窗口，
    # MainWindowHandle 有时拿到的是它，截出来是一张黑图（2026-12-16 踩过）。
    for ($i = 0; $i -lt 25; $i++) {
        $hw = [IntPtr]::Zero
        while ($true) {
            # 标题必须传 [NullString]::Value：PowerShell 会把 $null 转成 ""，只匹配无标题窗口
            $hw = [W]::FindWindowExW([IntPtr]::Zero, $hw, 'inklink-settings', [NullString]::Value)
            if ($hw -eq [IntPtr]::Zero) { break }
            $owner = 0
            [W]::GetWindowThreadProcessId($hw, [ref]$owner) | Out-Null
            if ($owner -eq $proc.Id) { return $hw }
        }
        Start-Sleep -Milliseconds 200
    }
    return [IntPtr]::Zero
}

function Save-Window([IntPtr]$hwnd, [string]$path) {
    $r = New-Object W+RECT
    [W]::GetWindowRect($hwnd, [ref]$r) | Out-Null
    $w = $r.Right - $r.Left
    $h = $r.Bottom - $r.Top
    $bmp = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc()
    $ok = [W]::PrintWindow($hwnd, $hdc, 2)
    $g.ReleaseHdc($hdc)
    if (-not $ok) {
        $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
        Write-Host "  （PrintWindow 失败，退回屏幕抓取）" -ForegroundColor Yellow
    }
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose()
    $bmp.Dispose()
    return "$w x $h"
}

$p = Start-Process -FilePath $Exe -PassThru
$h = Get-MainWindow $p
if ($h -eq [IntPtr]::Zero) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; throw "没拿到设置窗句柄" }
$sb = New-Object System.Text.StringBuilder 256
[W]::GetWindowTextW($h, $sb, 256) | Out-Null
Write-Host "窗口：$($sb.ToString())  pid=$($p.Id)"

$failed = 0
foreach ($pg in $pages) {
    [W]::SendMessage($h, 0x0111, [IntPtr]$pg.Id, [IntPtr]::Zero) | Out-Null
    Start-Sleep -Milliseconds 500
    # 关键：整窗 + 全部子控件强制重画，再抓
    [W]::RedrawWindow($h, [IntPtr]::Zero, [IntPtr]::Zero, 0x0185) | Out-Null
    Start-Sleep -Milliseconds 500
    $out = Join-Path $OutDir ("{0}-{1}.png" -f $pg.Id, $pg.Name)
    try {
        $size = Save-Window $h $out
        Write-Host ("  saved {0}  ({1})" -f (Split-Path $out -Leaf), $size)
    } catch {
        $failed++
        Write-Host ("  FAIL {0}: {1}" -f $pg.Name, $_.Exception.Message) -ForegroundColor Red
    }
}
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
if ($failed -gt 0) { exit 1 }
Write-Host "全部截完 → $OutDir"
