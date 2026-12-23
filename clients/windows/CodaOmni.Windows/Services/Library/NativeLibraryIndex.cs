// 用限于应用目录的原生接口传递 UTF-8 曲库批次，旧安装缺少 DLL 时启用兼容路径。

using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class LocalTrackBatch
{
    public List<SongItem> Tracks { get; init; } = new();
    public int[] NewItems { get; init; } = [];
    public long? Cursor { get; init; }
    public int Unchanged { get; init; }
    public int Skipped { get; init; }
}

internal static class NativeLibraryIndex
{
    private static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web);

    [DefaultDllImportSearchPaths(DllImportSearchPath.ApplicationDirectory | DllImportSearchPath.AssemblyDirectory)]
    [DllImport("coda_library.dll", EntryPoint = "coda_library_v1", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr Execute([MarshalAs(UnmanagedType.LPUTF8Str)] string request);

    [DefaultDllImportSearchPaths(DllImportSearchPath.ApplicationDirectory | DllImportSearchPath.AssemblyDirectory)]
    [DllImport("coda_library.dll", EntryPoint = "coda_library_free", CallingConvention = CallingConvention.Cdecl)]
    private static extern void Free(IntPtr response);

    internal static LocalTrackBatch? Call<T>(T request)
    {
        try
        {
            var response = Execute(JsonSerializer.Serialize(request, Json));
            if (response == IntPtr.Zero) throw new InvalidDataException("本地索引暂时不可用");
            try
            {
                var json = Marshal.PtrToStringUTF8(response);
                return JsonSerializer.Deserialize<LocalTrackBatch>(json!, Json)
                    ?? throw new InvalidDataException("本地索引返回的批次为空");
            }
            finally
            {
                Free(response);
            }
        }
        catch (Exception ex) when (ex is DllNotFoundException or EntryPointNotFoundException or BadImageFormatException)
        {
            return null;
        }
    }
}
