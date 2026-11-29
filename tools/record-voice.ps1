# 录音脚本：走 WASAPI，支持麦克风（线下会议）与 loopback（线上会议）。
#
#   powershell -ExecutionPolicy Bypass -File tools\record-voice.ps1 -Source mic -Out C:\\a.wav
#   powershell -ExecutionPolicy Bypass -File tools\record-voice.ps1 -Source loopback -Out C:\\a.wav
#
# 停止：默认录到 `%LOCALAPPDATA%\inklink\rec.stop` 出现为止（设置窗的「停止录音」按钮会建这个文件）；
#       也可以给 -Seconds 设上限。
param(
    [ValidateSet('mic', 'loopback')][string]$Source = 'mic',
    [string]$Out = '',
    [int]$Seconds = 0,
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
Remove-Item $StopFile -ErrorAction SilentlyContinue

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

    public static string Record(bool mic, int maxSeconds, string wavPath, string stopFile)
    {
        var sb = new StringBuilder();
        var en = (IMMDeviceEnumerator)(new MMDeviceEnumeratorComObject());
        IMMDevice dev;
        int flow = mic ? 1 : 0; // eCapture=1 / eRender=0
        if (en.GetDefaultAudioEndpoint(flow, 0, out dev) != 0) return "no device";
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
        int flags = mic ? 0 : LOOPBACK;
        if (client.Initialize(SHARED, flags, 1000000, 0, fmt, IntPtr.Zero) != 0) return "init failed";
        Guid iidCap = new Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317");
        IntPtr capPtr;
        if (client.GetService(ref iidCap, out capPtr) != 0) return "no capture client";
        var cap = (IAudioCaptureClient)Marshal.GetObjectForIUnknown(capPtr);
        if (client.Start() != 0) return "start failed";

        int dataBytes = 0;
        var deadline = maxSeconds > 0 ? DateTime.UtcNow.AddSeconds(maxSeconds) : DateTime.MaxValue;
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
                        }
                    }
                    cap.ReleaseBuffer(frames);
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
        return sb.ToString();
    }
}
'@ | Out-File -FilePath $cs -Encoding UTF8
Add-Type -Path $cs
$r = [VoiceRec]::Record(($Source -eq 'mic'), $Seconds, $Out, $StopFile)
Write-Host $r
