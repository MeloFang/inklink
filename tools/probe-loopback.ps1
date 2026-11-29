# 采音探针：验证"能不能听到系统正在播放的声音"，不装任何虚拟声卡。
#
#   powershell -ExecutionPolicy Bypass -File tools\probe-loopback.ps1
#   powershell -ExecutionPolicy Bypass -File tools\probe-loopback.ps1 -Seconds 10 -Out D:\a.wav
#
# 原理：WASAPI loopback（AUDCLNT_STREAMFLAGS_LOOPBACK）直接采默认播放设备正在播的混音。
# 实测（2026-11-29，会议进行中）：默认设备 Realtek 扬声器，mix format = WAVE_FORMAT_EXTENSIBLE
# (tag=-2) 2ch/48k/32bit float；6 秒采到 RMS -34.7 dBFS、峰值 0.109 —— 有声音，不需要 VB-Cable。
#
# 踩过的坑（别再试一遍）：
#   - sounddevice 0.5.6 的 WasapiSettings **没有** loopback 参数（会报 unexpected keyword）
#   - "电脑扬声器 (Realtek HD Audio output with HAP)" 在 PortAudio 里打不开（Invalid device）
#   - "主声音捕获驱动程序" / "CABLE Output" 都能打开，但会议声音走的是扬声器，采到的是静音
param(
    [int]$Seconds = 6,
    [string]$Out = (Join-Path $env:TEMP 'inklink-loopback-test.wav')
)

$ErrorActionPreference = 'Stop'
$src = Join-Path $env:TEMP ('inklink-loopback-' + [guid]::NewGuid().ToString('N') + '.cs')
@'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class LoopbackRecord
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

    public static string Record(int seconds, string wavPath)
    {
        var sb = new StringBuilder();
        var en = (IMMDeviceEnumerator)(new MMDeviceEnumeratorComObject());
        IMMDevice dev;
        if (en.GetDefaultAudioEndpoint(0, 0, out dev) != 0) return "no render device";
        Guid iid = new Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2");
        object o;
        if (dev.Activate(ref iid, CLSCTX_ALL, IntPtr.Zero, out o) != 0) return "activate failed";
        var client = (IAudioClient)o;
        IntPtr fmt;
        if (client.GetMixFormat(out fmt) != 0) return "no mix format";
        short tag = Marshal.ReadInt16(fmt, 0);
        short ch = Marshal.ReadInt16(fmt, 2);
        int rate = Marshal.ReadInt32(fmt, 4);
        short bits = Marshal.ReadInt16(fmt, 14);
        bool isFloat = bits == 32;
        sb.AppendLine(string.Format("tag={0} ch={1} rate={2} bits={3} float={4}", tag, ch, rate, bits, isFloat));
        if (client.Initialize(SHARED, LOOPBACK, 1000000, 0, fmt, IntPtr.Zero) != 0) return sb + "init failed";
        Guid iidCap = new Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317");
        IntPtr capPtr;
        if (client.GetService(ref iidCap, out capPtr) != 0) return sb + "no capture client";
        var cap = (IAudioCaptureClient)Marshal.GetObjectForIUnknown(capPtr);
        if (client.Start() != 0) return sb + "start failed";

        int dataBytes = 0;
        using (var fs = new FileStream(wavPath, FileMode.Create, FileAccess.Write))
        using (var bw = new BinaryWriter(fs))
        {
            bw.Write(new char[44]);
            var deadline = DateTime.UtcNow.AddSeconds(seconds);
            var buf = new byte[2];
            while (DateTime.UtcNow < deadline)
            {
                uint packet;
                while (cap.GetNextPacketSize(out packet) == 0 && packet > 0)
                {
                    IntPtr data; uint frames; uint flags; ulong dp, qp;
                    if (cap.GetBuffer(out data, out frames, out flags, out dp, out qp) != 0) break;
                    int samples = (int)frames * ch;
                    if ((flags & 2) != 0)
                    {
                        int z = samples * 2;
                        bw.Write(new byte[z]);
                        dataBytes += z;
                    }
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
            sb.AppendLine("wav=" + wavPath + " secs=" + (dataBytes / 2.0 / ch / rate).ToString("F2"));
        }
        return sb.ToString();
    }
}

'@ | Out-File -FilePath $src -Encoding UTF8

Add-Type -Path $src
$r = [LoopbackRecord]::Record($Seconds, $Out)
Write-Host $r
if (Test-Path $Out) { Write-Host ("wav: " + $Out + "  (" + [math]::Round((Get-Item $Out).Length / 1KB) + " KB)") }