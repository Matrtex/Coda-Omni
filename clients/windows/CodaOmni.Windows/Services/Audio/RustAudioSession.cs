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

    [StructLayout(LayoutKind.Sequential)]
    internal readonly struct Snapshot
    {
        public readonly long PositionMs;
        public readonly long DurationMs;
        public readonly PlaybackState State;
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
