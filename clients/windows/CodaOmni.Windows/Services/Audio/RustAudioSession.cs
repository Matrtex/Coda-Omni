// Windows 原生音频与歌词共享库接口，安全句柄保证后台播放期间不会重复释放会话。

using System.Runtime.InteropServices;
using System.Text;
using CodaOmni.Windows.Models;
using Microsoft.Win32.SafeHandles;

namespace CodaOmni.Windows.Services;

internal sealed class RustAudioSession : SafeHandleZeroOrMinusOneIsInvalid
{
    private const string Library = "coda_native.dll";
    private const CallingConvention Abi = CallingConvention.Cdecl;
    private const DllImportSearchPath SearchPath = DllImportSearchPath.ApplicationDirectory | DllImportSearchPath.System32;
    private static readonly Lazy<bool> Available = new(CheckLibrary);

    internal enum PlaybackState : uint
    {
        Opening,
        Ready,
        Ended,
        Failed
    }

    internal enum FailureStage : uint
    {
        Init = 0,
        Fetch = 1,
        Duration = 2,
        Decode = 3,
        Output = 4
    }

    internal enum FailureReason : uint
    {
        Request = 0,
        Timeout = 1,
        Rejected = 2,
        InvalidLength = 3,
        ShortRead = 4,
        InvalidManifest = 5,
        ClockRejected = 6,
        Open = 7,
        Seek = 8,
        Incomplete = 9,
        FrameMismatch = 10,
        Empty = 11,
        EarlyEnd = 12,
        Device = 13
    }

    [StructLayout(LayoutKind.Sequential)]
    internal readonly struct Snapshot
    {
        public readonly long PositionMs;
        public readonly long DurationMs;
        public readonly PlaybackState State;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal readonly struct FailureSnapshot
    {
        public readonly uint HasFailure;
        public readonly FailureStage Stage;
        public readonly FailureReason Reason;
        public readonly uint HasSegment;
        public readonly ulong Segment;
        public readonly uint HasFrameDelta;
        public readonly long FrameDelta;

        public FailureSnapshot(
            FailureStage stage,
            FailureReason reason,
            ulong? segment = null,
            long? frameDelta = null)
        {
            HasFailure = 1;
            Stage = stage;
            Reason = reason;
            HasSegment = segment.HasValue ? 1u : 0u;
            Segment = segment ?? 0;
            HasFrameDelta = frameDelta.HasValue ? 1u : 0u;
            FrameDelta = frameDelta ?? 0;
        }
    }

    [UnmanagedFunctionPointer(Abi)]
    private delegate int EmitLine(long start, long end, IntPtr text, nuint length);

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_native_abi", CallingConvention = Abi)]
    private static extern uint NativeAbi();

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_audio_open", CallingConvention = Abi)]
    private static extern IntPtr Open(byte[] source, nuint length, float volume);

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_audio_status", CallingConvention = Abi)]
    private static extern Snapshot GetStatus(RustAudioSession session);

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_audio_failure", CallingConvention = Abi)]
    private static extern FailureSnapshot GetFailure(RustAudioSession session);

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_audio_volume", CallingConvention = Abi)]
    private static extern void SetVolume(RustAudioSession session, float volume);

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_audio_pause", CallingConvention = Abi)]
    private static extern void SetPaused(RustAudioSession session, int paused);

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_audio_seek", CallingConvention = Abi)]
    private static extern void SetPosition(RustAudioSession session, long ms);

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_audio_close", CallingConvention = Abi)]
    private static extern void CloseSession(IntPtr session);

    [DefaultDllImportSearchPaths(SearchPath)]
    [DllImport(Library, EntryPoint = "coda_parse_lrc", CallingConvention = Abi)]
    private static extern int ParseLrc(byte[] text, nuint length, EmitLine emit);

    private RustAudioSession(IntPtr value) : base(true) => SetHandle(value);

    protected override bool ReleaseHandle()
    {
        CloseSession(handle);
        return true;
    }

    private static bool CheckLibrary()
    {
        try
        {
            return NativeAbi() == 1;
        }
        catch (Exception e) when (e is DllNotFoundException or BadImageFormatException or EntryPointNotFoundException)
        {
            return false;
        }
    }

    public static RustAudioSession? TryOpen(Uri uri, double volume)
    {
        if (!Available.Value || !uri.IsAbsoluteUri || uri.IsUnc) return null;
        if (!uri.IsFile && (uri.Scheme != Uri.UriSchemeHttp || uri.Host != "127.0.0.1")) return null;
        var source = Encoding.UTF8.GetBytes(uri.IsFile ? uri.LocalPath : uri.AbsoluteUri);
        try
        {
            var value = Open(source, (nuint)source.Length, (float)volume);
            return value == IntPtr.Zero ? null : new RustAudioSession(value);
        }
        catch (EntryPointNotFoundException)
        {
            // 仅带歌词解析能力的跨端构建没有音频接口。
            return null;
        }
    }

    public Snapshot Status => GetStatus(this);
    public void Pause(bool paused) => SetPaused(this, paused ? 1 : 0);
    public void Seek(long ms) => SetPosition(this, Math.Max(0, ms));
    public void ChangeVolume(double volume) => SetVolume(this, (float)volume);

    public FailureSnapshot? TryGetFailure()
    {
        try
        {
            var snap = GetFailure(this);
            return snap.HasFailure != 0 ? snap : null;
        }
        catch (EntryPointNotFoundException)
        {
            return null;
        }
    }

    internal static bool IsSegmentedStreamUri(Uri? uri)
    {
        if (uri is null || !uri.IsAbsoluteUri || uri.IsUnc) return false;
        if (uri.Scheme != Uri.UriSchemeHttp || uri.Host != "127.0.0.1" || uri.Port <= 0) return false;
        if (!string.IsNullOrEmpty(uri.Query) || !string.IsNullOrEmpty(uri.Fragment)) return false;
        const string Prefix = "/api/proxy/stream/";
        const string Suffix = "/index.m3u8";
        var path = uri.AbsolutePath;
        if (!path.StartsWith(Prefix, StringComparison.Ordinal) || !path.EndsWith(Suffix, StringComparison.Ordinal))
            return false;
        var ticketLen = path.Length - Prefix.Length - Suffix.Length;
        if (ticketLen != 32) return false;
        for (var i = 0; i < ticketLen; i++)
        {
            var ch = path[Prefix.Length + i];
            var isHex = (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f');
            if (!isHex) return false;
        }
        return true;
    }

    internal static string FormatSegmentedFailure(FailureSnapshot? failure, bool openRejected = false)
    {
        if (failure is { HasFailure: not 0 } f)
        {
            var stage = Enum.IsDefined(f.Stage) ? f.Stage.ToString() : "Unknown";
            var reason = Enum.IsDefined(f.Reason) ? f.Reason.ToString() : "Unknown";
            var sb = new StringBuilder();
            sb.Append("分段音频播放失败 [stage=").Append(stage).Append(" reason=").Append(reason);
            if (f.HasSegment != 0) sb.Append(" segment=").Append(f.Segment);
            if (f.HasFrameDelta != 0) sb.Append(" frame_delta=").Append(f.FrameDelta);
            sb.Append(']');
            return sb.ToString();
        }
        return openRejected
            ? "分段音频不可用 [stage=Init reason=Open]"
            : "分段音频播放失败 [stage=Output reason=Rejected]";
    }

    public static List<LyricLineItem>? TryParseLrc(string raw)
    {
        if (!Available.Value) return null;
        var buffer = Encoding.UTF8.GetBytes(raw);
        var lines = new List<LyricLineItem>();
        int Append(long start, long end, IntPtr text, nuint length)
        {
            try
            {
                lines.Add(new LyricLineItem
                {
                    StartMs = start,
                    EndMs = end,
                    Text = Marshal.PtrToStringUTF8(text, checked((int)length)) ?? string.Empty
                });
                return 1;
            }
            catch
            {
                // 回调异常不得跨越非托管栈。
                return 0;
            }
        }
        return ParseLrc(buffer, (nuint)buffer.Length, Append) == 1 ? lines : null;
    }
}
