// 一次性授权挑战只允许相同 HTTPS 来源、精确回调地址和匹配本次会话的结果。

using System.Security.Cryptography;
using System.Text;

namespace CodaOmni.Windows.Services;

public sealed class PluginAuthorization
{
    private const string Callback = "codaomni-auth://complete#";
    private readonly string _state = Convert.ToHexStringLower(RandomNumberGenerator.GetBytes(16));
    private readonly TimeProvider _clock;
    private readonly long _started;
    private int _completed;

    public static TimeSpan Lifetime { get; } = TimeSpan.FromMinutes(5);
    public Uri Entry { get; }
    public string LaunchUrl => $"{Entry.AbsoluteUri}#state={_state}&client=native";

    public PluginAuthorization(Uri entry, TimeProvider? clock = null)
    {
        Entry = Https(entry.OriginalString) ?? throw new ArgumentException("无效授权页");
        _clock = clock ?? TimeProvider.System;
        _started = _clock.GetTimestamp();
    }

    public static Uri? Https(string? input) =>
        input is { Length: > 0 and <= 8192 } && !input.Contains('#') ? NavigationUri(input) : null;

    internal static Uri? NavigationUri(string? input)
    {
        if (input is null || input.Length > 32768 || !input.StartsWith("https://", StringComparison.OrdinalIgnoreCase)
            || input.Contains('\\') || input.Any(char.IsWhiteSpace) || input.Any(char.IsControl)
            || !Uri.TryCreate(input, UriKind.Absolute, out var uri) || uri.Scheme != Uri.UriSchemeHttps
            || uri.UserInfo.Length != 0 || uri.Port is < 1 or > 65535
            || uri.HostNameType is not (UriHostNameType.Dns or UriHostNameType.IPv4 or UriHostNameType.IPv6)) return null;
        var authority = input.AsSpan("https://".Length);
        var end = authority.IndexOfAny('/', '?', '#');
        if (end >= 0) authority = authority[..end];
        if (authority.IsEmpty || authority.Contains('@') || authority.Contains('%') || authority[^1] == ':') return null;
        try { return uri.IdnHost.Length > 0 ? uri : null; }
        catch (UriFormatException) { return null; }
    }

    public static string Origin(Uri uri)
    {
        var host = uri.HostNameType == UriHostNameType.IPv6 ? $"[{uri.IdnHost}]" : uri.IdnHost;
        return uri.IsDefaultPort ? $"https://{host}" : $"https://{host}:{uri.Port}";
    }

    public bool IsEntryOrigin(string? raw) =>
        NavigationUri(raw) is { } url && url.IdnHost == Entry.IdnHost && url.Port == Entry.Port;

    public bool TryComplete(string? source, string callback, out string? credential)
    {
        credential = null;
        if (Interlocked.Exchange(ref _completed, 1) != 0 || _clock.GetElapsedTime(_started) >= Lifetime || !IsEntryOrigin(source)
            || !callback.StartsWith(Callback, StringComparison.Ordinal) || callback.Length > 25000) return false;
        var parts = callback[Callback.Length..].Split('&');
        if (parts.Length != 2 || !parts.Contains("state=" + _state)) return false;
        var result = parts.FirstOrDefault(p => !p.StartsWith("state=", StringComparison.Ordinal));
        if (result == "error=cancelled") return true;
        if (result?.StartsWith("credential=", StringComparison.Ordinal) != true) return false;
        var raw = result["credential=".Length..];
        if (raw.Length == 0 || raw.Any(c => !char.IsAsciiLetterOrDigit(c) && !"*_.%+~-".Contains(c))) return false;
        for (var i = 0; i < raw.Length; i++)
        {
            if (raw[i] != '%') continue;
            if (i + 2 >= raw.Length || !Uri.IsHexDigit(raw[i + 1]) || !Uri.IsHexDigit(raw[i + 2])) return false;
            i += 2;
        }
        var value = System.Net.WebUtility.UrlDecode(raw);
        if (string.IsNullOrWhiteSpace(value) || value != value.Trim() || value.Any(char.IsControl)
            || value.Contains('\uFFFD') || Encoding.UTF8.GetByteCount(value) > 8192) return false;
        credential = value;
        return true;
    }
}
