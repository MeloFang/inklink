# 录音脚本：走 WASAPI，支持麦克风（线下会议）与 loopback（线上会议）。
#
#   powershell -ExecutionPolicy Bypass -File tools\record-voice.ps1 -Source mic -Out C:\\a.wav
#   powershell -ExecutionPolicy Bypass -File tools\record-voice.ps1 -Source loopback -Out C:\\a.wav
#
# 停止：默认录到 `%LOCALAPPDATA%\inklink\rec.stop` 出现为止（设置窗的「停止录音」按钮会建这个文件）；
#       也可以给 -Seconds 设上限。
param(
    [ValidateSet('mic', 'loopback', 'device')][string]$Source = 'mic',
    # Source=device 时按设备名（子串）采音：虚拟声卡场景用，
    # 例如会议客户端输出到 CABLE Input，就采 "CABLE Output"。
    [string]$DeviceName = '',
    [string]$Out = '',
    [int]$Seconds = 0,
    [ValidateRange(1, 1440)][int]$MaxMinutes = 180,
    # 连续静音超过这么多分钟就自动停（0 = 不启用）。
    # 无人值守听会时用：会议提前散了不会白录几十分钟（2026-12-03 实测：
    # 会 08:58 就散了，却一直录到 40 分钟上限）。
    [ValidateRange(0, 120)][int]$SilenceMinutes = 0,
    [string]$StopFile = (Join-Path $env:LOCALAPPDATA 'inklink\rec.stop')
)

$ErrorActionPreference = 'Stop'

# 不传 -Out 时自己定：设置窗里的「录音目录」优先，否则 %LOCALAPPDATA%\inklink\record
if (-not $Out) {
    $dir = Join-Path $env:LOCALAPPDATA 'inklink\record'
    try {
        $cfg = Get-ItemProperty 'HKCU:\Software\inklink\Config' -Name RecordDir -ErrorAction Stop
        if ($cfg.RecordDir -and $cfg.RecordDir.Trim()) { $dir = $cfg.RecordDir.Trim() }
    } catch { }
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $Out = Join-Path $dir "rec-$stamp.wav"
}
if (-not (Test-Path (Split-Path $Out -Parent))) { New-Item -ItemType Directory -Path (Split-Path $Out -Parent) -Force | Out-Null }

# 单实例锁。必须是 FileShare.None 的独占句柄：
#   - 同一时刻只允许一个 recorder；第二个进程打开就失败，直接退出（exit 2）。
#   - 锁不靠"文件存在"判断，进程崩溃时由操作系统释放句柄，不会留下抢不走的死锁。
#   - 抢锁要在删 rec.stop 之前：否则第二个实例会把正在录的那个的停止信号抹掉。
$lockFile = Join-Path $env:LOCALAPPDATA 'inklink\rec.lock'
$lockDir = Split-Path $lockFile -Parent
if (-not (Test-Path $lockDir)) { New-Item -ItemType Directory -Path $lockDir -Force | Out-Null }
$lockStream = $null
try {
    $lockStream = [System.IO.File]::Open(
        $lockFile,
        [System.IO.FileMode]::OpenOrCreate,
        [System.IO.FileAccess]::ReadWrite,
        [System.IO.FileShare]::None)
} catch {
    Write-Host "已有录音在进行（$lockFile 被占用），本次不启动。要重录请先停掉正在录的那个。"
    exit 2
}
try {
    $info = [System.Text.Encoding]::UTF8.GetBytes("pid=$PID started=$(Get-Date -Format s)`r`n")
    $lockStream.SetLength(0)
    $lockStream.Write($info, 0, $info.Length)
    $lockStream.Flush()
} catch { }

Remove-Item $StopFile -ErrorAction SilentlyContinue
$stateFile = Join-Path $env:LOCALAPPDATA 'inklink\recording.on'
$recordSeconds = if ($Seconds -gt 0) { $Seconds } else { $MaxMinutes * 60 }

$cs = Join-Path $env:TEMP ('inklink-voice-' + [guid]::NewGuid().ToString('N') + '.cs')
@'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class VoiceRec
{
    const int SHARED = 0;
    const int LOOPBACK = 0x00020000;
    const int CLSCTX_ALL = 0x17;

    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorComObject { }
    [StructLayout(LayoutKind.Sequential)]
    struct PROPERTYKEY { public Guid fmtid; public int pid; }
    [StructLayout(LayoutKind.Sequential)]
    struct PROPVARIANT { public short vt; public short r1; public short r2; public short r3; public IntPtr p; public IntPtr p2; }
    [ComImport, Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore {
        int GetCount(out uint c);
        int GetAt(uint i, out PROPERTYKEY k);
        int GetValue(ref PROPERTYKEY k, out PROPVARIANT v);
        int SetValue(ref PROPERTYKEY k, ref PROPVARIANT v);
        int Commit();
    }
    [ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceCollection {
        int GetCount(out uint c);
        int Item(uint i, out IMMDevice d);
    }
    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceEnumerator {
        int EnumAudioEndpoints(int f, int s, out IntPtr d);
        int GetDefaultAudioEndpoint(int f, int r, out IMMDevice d);
        int GetDevice(string id, out IMMDevice d);
        int RegisterEndpointNotificationCallback(IntPtr c);
        int UnregisterEndpointNotificationCallback(IntPtr c);
    }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDevice {
        int Activate(ref Guid iid, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o);
        int OpenPropertyStore(int access, out IntPtr store);
        int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
        int GetState(out int state);
    }
    [ComImport, Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioClient {
        int Initialize(int m, int flags, long dur, long per, IntPtr fmt, IntPtr g);
        int GetBufferSize(out uint f);
        int GetStreamLatency(out long l);
        int GetCurrentPadding(out uint f);
        int IsFormatSupported(int m, IntPtr f, out IntPtr c);
        int GetMixFormat(out IntPtr f);
        int GetDevicePeriod(out long a, out long b);
        int Start();
        int Stop();
        int Reset();
        int SetEventHandle(IntPtr h);
        int GetService(ref Guid iid, out IntPtr s);
    }
    [ComImport, Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioCaptureClient {
        int GetBuffer(out IntPtr d, out uint f, out uint flags, out ulong dp, out ulong qp);
        int ReleaseBuffer(uint f);
        int GetNextPacketSize(out uint f);
    }

    public static string Record(bool mic, int maxSeconds, string wavPath, string stopFile, int silenceMs)
    {
        var en = (IMMDeviceEnumerator)(new MMDeviceEnumeratorComObject());
        IMMDevice dev;
        int flow = mic ? 1 : 0; // eCapture=1 / eRender=0
        if (en.GetDefaultAudioEndpoint(flow, 0, out dev) != 0) return "no device";
        return Capture(dev, !mic, maxSeconds, wavPath, stopFile, silenceMs);
    }

    /// 按设备名（子串、不区分大小写）采音。
    ///
    /// 用于 VB-Audio Virtual Cable 这类虚拟声卡：会议客户端把声音**输出**到
    /// "CABLE Input"，那我们就从对应的采集端点 "CABLE Output" 录——
    /// 这样人能离开电脑、扬声器不出声，但会议声音照样被录下来。
    /// （2026-12-03 实测：客户端选了 CABLE Input 后，默认扬声器 loopback 全是静音，
    ///  必须先有这个入口才能录到会。）
    public static string RecordDevice(string nameSubstr, int maxSeconds, string wavPath, string stopFile, int silenceMs)
    {
        var en = (IMMDeviceEnumerator)(new MMDeviceEnumeratorComObject());
        IntPtr collPtr;
        if (en.EnumAudioEndpoints(1, 1, out collPtr) != 0) return "enum failed";
        var coll = (IMMDeviceCollection)Marshal.GetObjectForIUnknown(collPtr);
        uint n; coll.GetCount(out n);
        var names = new StringBuilder();
        for (uint i = 0; i < n; i++)
        {
            IMMDevice d; if (coll.Item(i, out d) != 0) continue;
            string nm = FriendlyName(d);
            names.Append(nm).Append("; ");
            if (nm.IndexOf(nameSubstr, StringComparison.OrdinalIgnoreCase) >= 0)
                return Capture(d, false, maxSeconds, wavPath, stopFile, silenceMs);
        }
        return "device not found: " + nameSubstr + " (available: " + names + ")";
    }

    static string FriendlyName(IMMDevice d)
    {
        IntPtr ps;
        if (d.OpenPropertyStore(0, out ps) != 0) return "";
        var store = (IPropertyStore)Marshal.GetObjectForIUnknown(ps);
        var key = new PROPERTYKEY();
        key.fmtid = new Guid("A45C254E-DF1C-4EFD-8020-67D146A850E0");
        key.pid = 14; // PKEY_Device_FriendlyName
        PROPVARIANT v;
        if (store.GetValue(ref key, out v) != 0) return "";
        return v.p == IntPtr.Zero ? "" : Marshal.PtrToStringUni(v.p);
    }

    static string Capture(IMMDevice dev, bool loopback, int maxSeconds, string wavPath, string stopFile, int silenceMs)
    {
        var sb = new StringBuilder();
        Guid iid = new Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2");
        object o;
        if (dev.Activate(ref iid, CLSCTX_ALL, IntPtr.Zero, out o) != 0) return "activate failed";
        var client = (IAudioClient)o;
        IntPtr fmt;
        if (client.GetMixFormat(out fmt) != 0) return "no mix format";
        short ch = Marshal.ReadInt16(fmt, 2);
        int rate = Marshal.ReadInt32(fmt, 4);
        short bits = Marshal.ReadInt16(fmt, 14);
        bool isFloat = bits == 32;
        int flags = loopback ? LOOPBACK : 0;
        if (client.Initialize(SHARED, flags, 1000000, 0, fmt, IntPtr.Zero) != 0) return "init failed";
        Guid iidCap = new Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317");
        IntPtr capPtr;
        if (client.GetService(ref iidCap, out capPtr) != 0) return "no capture client";
        var cap = (IAudioCaptureClient)Marshal.GetObjectForIUnknown(capPtr);
        if (client.Start() != 0) return "start failed";

        int dataBytes = 0;
        var deadline = maxSeconds > 0 ? DateTime.UtcNow.AddSeconds(maxSeconds) : DateTime.MaxValue;
        // 静音自动停：连续 silenceMs 毫秒无有效声音就结束录音。
        // 阈值 -55 dBFS（会议人声实测 -24 dBFS，静音几乎 -999；虚拟声卡 idle
        // 的极小底噪会被这个阈值算作静音）。
        // 变量放在 using 之外：结果输出（stopped=silence）在 using 之后要用。
        const double SILENCE_RMS = 0.00178;
        var lastSound = DateTime.UtcNow;
        double frameAcc = 0; long frameN = 0;
        bool stoppedBySilence = false;
        using (var fs = new FileStream(wavPath, FileMode.Create, FileAccess.Write))
        using (var bw = new BinaryWriter(fs))
        {
            bw.Write(new char[44]);
            var buf = new byte[2];
            while (DateTime.UtcNow < deadline)
            {
                if (!string.IsNullOrEmpty(stopFile) && File.Exists(stopFile)) break;
                uint packet;
                while (cap.GetNextPacketSize(out packet) == 0 && packet > 0)
                {
                    IntPtr data; uint frames; uint flags2; ulong dp, qp;
                    if (cap.GetBuffer(out data, out frames, out flags2, out dp, out qp) != 0) break;
                    int samples = (int)frames * ch;
                    if ((flags2 & 2) != 0) { bw.Write(new byte[samples * 2]); dataBytes += samples * 2; }
                    else
                    {
                        for (int i = 0; i < samples; i++)
                        {
                            short s;
                            if (isFloat) { float v = Marshal.PtrToStructure<float>(IntPtr.Add(data, i * 4)); s = (short)Math.Max(-32768, Math.Min(32767, (int)(v * 32767f))); }
                            else { s = Marshal.PtrToStructure<short>(IntPtr.Add(data, i * 2)); }
                            buf[0] = (byte)(s & 0xFF); buf[1] = (byte)((s >> 8) & 0xFF);
                            bw.Write(buf, 0, 2);
                            dataBytes += 2;
                            double v2 = s / 32768.0; frameAcc += v2 * v2; frameN++;
                        }
                    }
                    cap.ReleaseBuffer(frames);
                }
                if (frameN > 0)
                {
                    double frameRms = Math.Sqrt(frameAcc / frameN);
                    if (frameRms >= SILENCE_RMS) lastSound = DateTime.UtcNow;
                    frameAcc = 0; frameN = 0;
                }
                if (silenceMs > 0 && (DateTime.UtcNow - lastSound).TotalMilliseconds >= silenceMs)
                {
                    stoppedBySilence = true;
                    break;
                }
                System.Threading.Thread.Sleep(15);
            }
            client.Stop();
            fs.Position = 0;
            bw.Write(Encoding.ASCII.GetBytes("RIFF")); bw.Write(36 + dataBytes);
            bw.Write(Encoding.ASCII.GetBytes("WAVEfmt ")); bw.Write(16);
            bw.Write((short)1); bw.Write(ch); bw.Write(rate); bw.Write(rate * ch * 2); bw.Write((short)(ch * 2)); bw.Write((short)16);
            bw.Write(Encoding.ASCII.GetBytes("data")); bw.Write(dataBytes);
        }
        sb.AppendLine("wav=" + wavPath);
        sb.AppendLine("ch=" + ch + " rate=" + rate + " seconds=" + (dataBytes / 2.0 / ch / rate).ToString("F1"));
        if (stoppedBySilence) sb.AppendLine("stopped=silence");
        return sb.ToString();
    }
}
'@ | Out-File -FilePath $cs -Encoding UTF8
Add-Type -Path $cs
try {
    # 由脚本自己维护状态，设置窗启动录音时浮条也能看到真实状态。
    New-Item -ItemType File -Path $stateFile -Force | Out-Null
    $silenceMs = [int]($SilenceMinutes * 60 * 1000)
    # 录音上限：显式 -Seconds 用于短测；正常录音默认受 -MaxMinutes（180 分钟）保护。
    if ($Source -eq 'device') {
        if (-not $DeviceName) { throw "Source=device 需要 -DeviceName（如 'CABLE Output'）" }
        $r = [VoiceRec]::RecordDevice($DeviceName, $recordSeconds, $Out, $StopFile, $silenceMs)
    } else {
        $r = [VoiceRec]::Record(($Source -eq 'mic'), $recordSeconds, $Out, $StopFile, $silenceMs)
    }
    Write-Host $r
}
finally {
    # 无论用户停止、超时、设备异常还是脚本被中断，都不能留下“录音中”假状态。
    Remove-Item $stateFile -ErrorAction SilentlyContinue
    if ($lockStream) {
        $lockStream.Dispose()
        $lockStream = $null
        # 句柄释放后再删锁文件；删不掉（别的进程刚打开）也无所谓，下次 OpenOrCreate 会复用。
        Remove-Item $lockFile -ErrorAction SilentlyContinue
    }
}
