// 歌单 JSON 安全清洗与原子写盘工具：拦截 URL userinfo、敏感查询与递归路径/签名泄漏，确保 UTF-8 严格校验与落盘替换。

using System.IO;
using System.Text;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace CodaOmni.Windows.Services;

public static class PlaylistSanitizeHelper
{
    public const int MaxBytes = 16 * 1024 * 1024;
    public const int MaxDepth = 64;
    public static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    private static readonly HashSet<string> SensitiveKeys = new(StringComparer.OrdinalIgnoreCase)
    {
        "cookie", "cookies", "setcookie", "authorization", "auth", "authkey", "bearer", "credential",
        "credentials", "password", "passwd", "secret", "session", "sessionid", "sid", "headers",
        "ticket", "token", "accesstoken", "refreshtoken", "idtoken", "authtoken", "csrf", "csrftoken",
        "apikey", "privatekey", "proxypassword", "proxyusername", "proxy", "proxyhost", "proxyport",
        "proxyurl", "url", "audiourl", "streamurl", "playurl", "downloadurl", "previewurl", "proxiedurl",
        "mediaurl", "signedurl", "src", "uri", "audio", "audiodata", "audiobase64", "blob", "bytes",
        "encryption", "localpath", "localuri", "locallrcpath", "filepath", "fullpath", "abspath",
        "realpath", "fspath", "temppath", "cachepath", "lrcpath", "lyricpath", "path", "dir", "folder",
        "directory", "filename", "file", "sig", "sign", "signature", "vkey", "hmac", "mac", "digest",
        "jwt", "policy", "expires", "expire", "wssecret", "wstime", "hdnts", "hdnea", "uin", "guid",
        "referer", "referrer", "coverreferer", "origin", "useragent", "oauth", "nonce", "key",
        "ossaccesskeyid", "qsignature", "qkeytime", "qak", "xamzsignature", "xamzcredential",
        "xamzsecuritytoken", "xamzdate", "xamzexpires", "xgoogsignature", "xgoogcredential"
    };

    private static readonly HashSet<string> SensitiveQueryKeys = new(StringComparer.OrdinalIgnoreCase)
    {
        "sig", "sign", "signature", "vkey", "ticket", "token", "accesstoken", "refreshtoken",
        "idtoken", "authtoken", "auth", "authkey", "key", "apikey", "secret", "cookie", "cookies",
        "setcookie", "session", "sessionid", "sid", "password", "passwd", "credential", "credentials",
        "policy", "expires", "expire", "hmac", "mac", "digest", "jwt", "bearer", "csrf", "csrftoken",
        "ossaccesskeyid", "xamzsignature", "xamzcredential", "xamzsecuritytoken", "xamzdate",
        "xamzexpires", "xgoogsignature", "xgoogcredential", "qsignature", "qkeytime", "qak",
        "wssecret", "wstime", "hdnts", "hdnea", "uin", "guid", "authorization", "proxy", "oauth", "nonce"
    };

    private static readonly Regex JwtRegex = new(@"\beyJ[A-Za-z0-9_-]{4,}\.eyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\b", RegexOptions.Compiled);
    private static readonly Regex WinDriveRegex = new(@"^[a-zA-Z]:[\\/]", RegexOptions.Compiled);
    private static readonly Regex UnixAbsRegex = new(
        @"^/(?:Users|home|storage|data|sdcard|var|tmp|etc|mnt|opt|private|Volumes|proc|sys|root|Library|System|Applications)/",
        RegexOptions.Compiled | RegexOptions.IgnoreCase);
    private static readonly Regex AudioExtRegex = new(@"\.(?:mp3|flac|m4a|wav|ogg|aac|wma|m3u8|mpd)(?:$|[?#])", RegexOptions.Compiled | RegexOptions.IgnoreCase);

    private static string NormToken(string key) =>
        new(key.Where(char.IsLetterOrDigit).Select(char.ToLowerInvariant).ToArray());

    public static bool IsSensitiveKey(string key)
    {
        var norm = NormToken(key);
        return SensitiveKeys.Contains(norm)
            || norm.StartsWith("xamz", StringComparison.Ordinal)
            || norm.StartsWith("xgoog", StringComparison.Ordinal)
            || norm.StartsWith("qsign", StringComparison.Ordinal)
            || norm.EndsWith("cookie", StringComparison.Ordinal)
            || norm.EndsWith("cookies", StringComparison.Ordinal)
            || norm.EndsWith("password", StringComparison.Ordinal)
            || norm.EndsWith("secret", StringComparison.Ordinal)
            || norm.EndsWith("token", StringComparison.Ordinal)
            || norm.EndsWith("signature", StringComparison.Ordinal)
            || norm.EndsWith("authkey", StringComparison.Ordinal)
            || norm.EndsWith("path", StringComparison.Ordinal)
            || norm.EndsWith("uri", StringComparison.Ordinal);
    }

    private static bool IsSensitiveQueryKey(string key)
    {
        var norm = NormToken(key);
        return SensitiveQueryKeys.Contains(norm)
            || norm.StartsWith("xamz", StringComparison.Ordinal)
            || norm.StartsWith("xgoog", StringComparison.Ordinal)
            || norm.StartsWith("qsign", StringComparison.Ordinal)
            || norm.StartsWith("oss", StringComparison.Ordinal)
            || norm.EndsWith("cookie", StringComparison.Ordinal)
            || norm.EndsWith("cookies", StringComparison.Ordinal)
            || norm.EndsWith("token", StringComparison.Ordinal)
            || norm.EndsWith("secret", StringComparison.Ordinal)
            || norm.EndsWith("password", StringComparison.Ordinal)
            || norm.EndsWith("signature", StringComparison.Ordinal)
            || norm.EndsWith("authkey", StringComparison.Ordinal);
    }

    private static string SafeUnescape(string raw)
    {
        try { return Uri.UnescapeDataString(raw.Replace('+', ' ')); }
        catch { return raw; }
    }

    private static bool HasSensitiveTextMarker(string value)
    {
        var lower = value.ToLowerInvariant();
        if (lower.Contains("bearer ", StringComparison.Ordinal)
            || lower.Contains("basic ", StringComparison.Ordinal)
            || lower.Contains("ticket=", StringComparison.Ordinal)
            || lower.Contains("cookie=", StringComparison.Ordinal)
            || lower.Contains("access_token=", StringComparison.Ordinal)
            || lower.Contains("refresh_token=", StringComparison.Ordinal)
            || lower.Contains("authorization=", StringComparison.Ordinal)
            || lower.Contains("x-amz-signature=", StringComparison.Ordinal)
            || lower.Contains("x-goog-signature=", StringComparison.Ordinal)
            || lower.Contains("ossaccesskeyid=", StringComparison.Ordinal)
            || lower.Contains("wssecret=", StringComparison.Ordinal)
            || lower.Contains("hdnts=", StringComparison.Ordinal)
            || lower.Contains("hdnea=", StringComparison.Ordinal)
            || lower.Contains("vkey=", StringComparison.Ordinal)
            || lower.Contains("auth_key=", StringComparison.Ordinal)
            || lower.Contains("/api/proxy/", StringComparison.Ordinal))
            return true;
        return JwtRegex.IsMatch(value);
    }

    private static bool HasSensitiveParams(string raw)
    {
        var stripped = raw.TrimStart('?', '#');
        if (string.IsNullOrEmpty(stripped)) return false;
        foreach (var part in stripped.Split('&'))
        {
            if (string.IsNullOrEmpty(part)) continue;
            var eq = part.IndexOf('=');
            var rk = eq >= 0 ? part[..eq] : part;
            var rv = eq >= 0 ? part[(eq + 1)..] : string.Empty;
            if (IsSensitiveQueryKey(SafeUnescape(rk)) || HasSensitiveTextMarker(SafeUnescape(rv)))
                return true;
        }
        return false;
    }

    private static bool LooksLikeLocalPath(string value)
    {
        var trimmed = value.Trim();
        if (string.IsNullOrEmpty(trimmed)) return false;
        var lower = trimmed.ToLowerInvariant();
        if (lower.StartsWith("file://", StringComparison.Ordinal)
            || lower.StartsWith("content://", StringComparison.Ordinal)
            || lower.StartsWith("blob:", StringComparison.Ordinal)
            || lower.StartsWith("data:audio/", StringComparison.Ordinal)
            || lower.StartsWith("data:application/", StringComparison.Ordinal))
            return true;
        return WinDriveRegex.IsMatch(trimmed)
            || trimmed.StartsWith(@"\\", StringComparison.Ordinal)
            || trimmed.StartsWith("~/", StringComparison.Ordinal)
            || trimmed.Contains("../", StringComparison.Ordinal)
            || trimmed.Contains(@"..\", StringComparison.Ordinal)
            || UnixAbsRegex.IsMatch(trimmed);
    }

    public static string CleanText(string? raw, int maxChars)
    {
        if (string.IsNullOrEmpty(raw)) return string.Empty;
        var sb = new StringBuilder(Math.Min(raw.Length, maxChars));
        foreach (var ch in raw)
        {
            if (sb.Length >= maxChars) break;
            if (!char.IsControl(ch)) sb.Append(ch);
        }
        return sb.ToString().Trim();
    }

    public static string? SanitizeCoverUrl(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw)) return null;
        var trimmed = raw.Trim();
        if (trimmed.Length > 2048 || trimmed.Contains('\\') || trimmed.Any(char.IsControl)) return null;
        if (!trimmed.StartsWith("https://", StringComparison.OrdinalIgnoreCase)
            && !trimmed.StartsWith("http://", StringComparison.OrdinalIgnoreCase))
            return null;
        var afterScheme = trimmed[(trimmed.IndexOf("://", StringComparison.Ordinal) + 3)..];
        var authEnd = afterScheme.IndexOfAny(new[] { '/', '?', '#' });
        var authority = authEnd >= 0 ? afterScheme[..authEnd] : afterScheme;
        if (string.IsNullOrEmpty(authority) || authority.Contains('@')
            || authority.Contains("%40", StringComparison.OrdinalIgnoreCase))
            return null;
        if (!Uri.TryCreate(trimmed, UriKind.Absolute, out var uri)) return null;
        if (uri.Scheme is not ("http" or "https") || string.IsNullOrEmpty(uri.Host) || !string.IsNullOrEmpty(uri.UserInfo))
            return null;
        var decodedPath = SafeUnescape(uri.AbsolutePath);
        var pathLower = decodedPath.ToLowerInvariant();
        if (pathLower.Contains("/api/proxy/", StringComparison.Ordinal)
            || pathLower.Contains(";jsessionid=", StringComparison.Ordinal)
            || pathLower.Contains(";token=", StringComparison.Ordinal)
            || pathLower.Contains("/sig/", StringComparison.Ordinal)
            || pathLower.Contains("/signature/", StringComparison.Ordinal)
            || pathLower.Contains("/token/", StringComparison.Ordinal)
            || pathLower.Contains("/ticket/", StringComparison.Ordinal)
            || HasSensitiveTextMarker(decodedPath))
            return null;
        if (HasSensitiveParams(uri.Query) || HasSensitiveParams(uri.Fragment) || HasSensitiveTextMarker(trimmed))
            return null;
        return trimmed;
    }

    private static bool IsSensitiveStringValue(string value)
    {
        var trimmed = value.Trim();
        if (string.IsNullOrEmpty(trimmed)) return false;
        if (LooksLikeLocalPath(trimmed) || HasSensitiveTextMarker(trimmed)) return true;
        if (trimmed.StartsWith("http://", StringComparison.OrdinalIgnoreCase)
            || trimmed.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
        {
            if (AudioExtRegex.IsMatch(trimmed) || SanitizeCoverUrl(trimmed) is null) return true;
        }
        return false;
    }

    public static JsonNode? SanitizeNode(JsonNode? node, int depth)
    {
        if (node is null || depth > 12) return null;
        if (node is JsonValue val)
        {
            if (val.TryGetValue<string>(out var s))
                return s.Length <= 4096 && !IsSensitiveStringValue(s) ? JsonValue.Create(s) : null;
            return val.DeepClone();
        }
        if (node is JsonArray arr)
        {
            var next = new JsonArray();
            foreach (var item in arr)
            {
                var cleaned = SanitizeNode(item, depth + 1);
                if (cleaned is not null) next.Add(cleaned);
            }
            return next.Count > 0 ? next : null;
        }
        if (node is JsonObject obj)
        {
            var next = new JsonObject();
            foreach (var (k, v) in obj)
            {
                if (IsSensitiveKey(k)) continue;
                var cleaned = SanitizeNode(v, depth + 1);
                if (cleaned is not null) next[k] = cleaned;
            }
            return next.Count > 0 ? next : null;
        }
        return null;
    }

    public static string QuoteLargeIntegerIdFields(string raw)
    {
        var sb = new StringBuilder(raw.Length + 32);
        var i = 0;
        var len = raw.Length;
        while (i < len)
        {
            if (raw[i] != '"')
            {
                sb.Append(raw[i++]);
                continue;
            }
            var start = i++;
            var escaped = false;
            while (i < len)
            {
                var c = raw[i++];
                if (escaped) escaped = false;
                else if (c == '\\') escaped = true;
                else if (c == '"') break;
            }
            var token = raw[start..i];
            sb.Append(token);
            var key = token.Length >= 2 ? token[1..^1] : string.Empty;
            if (!key.Equals("id", StringComparison.OrdinalIgnoreCase)
                && !key.Equals("albumId", StringComparison.OrdinalIgnoreCase)
                && !key.Equals("artistId", StringComparison.OrdinalIgnoreCase))
                continue;
            var j = i;
            while (j < len && char.IsWhiteSpace(raw[j])) j++;
            if (j >= len || raw[j] != ':') continue;
            j++;
            while (j < len && char.IsWhiteSpace(raw[j])) j++;
            var numStart = j;
            if (j < len && raw[j] == '-') j++;
            var digitStart = j;
            while (j < len && raw[j] is >= '0' and <= '9') j++;
            if (j > digitStart && (j >= len || raw[j] is not ('.' or 'e' or 'E')))
            {
                sb.Append(raw, i, numStart - i);
                sb.Append('"');
                sb.Append(raw, numStart, j - numStart);
                sb.Append('"');
                i = j;
            }
        }
        return sb.ToString();
    }

    public static string CheckRawLimits(string raw)
    {
        if (StrictUtf8.GetByteCount(raw) > MaxBytes)
            throw new InvalidDataException("歌单 JSON 文件超过 16 MB 限制");
        var stripped = raw.Length > 0 && raw[0] == '\uFEFF' ? raw[1..] : raw;
        var depth = 0;
        var quoted = false;
        var escaped = false;
        foreach (var ch in stripped)
        {
            if (escaped) { escaped = false; continue; }
            if (quoted && ch == '\\') { escaped = true; continue; }
            if (ch == '"') { quoted = !quoted; continue; }
            if (quoted) continue;
            if (ch is '{' or '[')
            {
                if (++depth > MaxDepth) throw new InvalidDataException("JSON 嵌套深度超过安全上限");
            }
            else if (ch is '}' or ']')
            {
                if (--depth < 0) throw new InvalidDataException("JSON 括号不匹配");
            }
        }
        if (depth != 0 || quoted) throw new InvalidDataException("JSON 结构不完整");
        return stripped;
    }

    /// 严格 UTF-8 读取（不自动切换 UTF-16/UTF-32 BOM），非法字节序列立即抛出 DecoderFallbackException。
    public static string ReadAllTextStrictUtf8(string path, int? maxBytes = null)
    {
        var info = new FileInfo(path);
        if (!info.Exists) throw new FileNotFoundException("未找到文件", path);
        if (maxBytes.HasValue && info.Length > maxBytes.Value)
            throw new InvalidDataException("歌单 JSON 文件超过 16 MB 限制");
        var bytes = File.ReadAllBytes(path);
        if (maxBytes.HasValue && bytes.Length > maxBytes.Value)
            throw new InvalidDataException("歌单 JSON 文件超过 16 MB 限制");
        return StrictUtf8.GetString(bytes);
    }

    /// 严格 UTF-8 落盘：同目录临时文件 + Flush(true) + 原子替换，失败清理临时文件并保留原件。
    public static void WriteAllTextAtomic(string path, string content)
    {
        var fullPath = Path.GetFullPath(path);
        var dir = Path.GetDirectoryName(fullPath)
            ?? throw new InvalidDataException("目标文件路径无效");
        Directory.CreateDirectory(dir);
        var tmpPath = Path.Combine(dir, $".{Path.GetFileName(fullPath)}.{Environment.ProcessId}.{Guid.NewGuid():N}.tmp");
        var bytes = StrictUtf8.GetBytes(content);
        try
        {
            using (var fs = new FileStream(tmpPath, FileMode.CreateNew, FileAccess.Write, FileShare.None, 65536, FileOptions.WriteThrough))
            {
                fs.Write(bytes, 0, bytes.Length);
                fs.Flush(flushToDisk: true);
            }
            if (File.Exists(fullPath))
            {
                File.Replace(tmpPath, fullPath, destinationBackupFileName: null, ignoreMetadataErrors: true);
            }
            else
            {
                File.Move(tmpPath, fullPath);
            }
        }
        catch
        {
            try { if (File.Exists(tmpPath)) File.Delete(tmpPath); } catch { }
            throw;
        }
    }
}
