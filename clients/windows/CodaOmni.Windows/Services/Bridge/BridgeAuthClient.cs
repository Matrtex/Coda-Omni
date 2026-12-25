// 平台账号登录与资料库同步客户端（共享 BridgeHttpTransport，对接 /api/auth/* 与 /api/sources/*/library）。

using System.Net;
using System.Net.Http;
using System.Net.Http.Json;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class BridgeAuthClient
{
    private readonly BridgeHttpTransport _transport;
    // 账号来源和凭据提交均固定在同一 Bridge，拒绝将请求体重定向到别处。
    private static readonly HttpClient AuthorizationHttp = new(new SocketsHttpHandler
    {
        AllowAutoRedirect = false,
        UseCookies = false,
        AutomaticDecompression = DecompressionMethods.All,
        PooledConnectionLifetime = TimeSpan.FromMinutes(5)
    }) { Timeout = TimeSpan.FromSeconds(15) };

    public string BaseUrl
    {
        get => _transport.BaseUrl;
        set => _transport.BaseUrl = value;
    }

    public BridgeAuthClient(BridgeHttpTransport? transport = null)
    {
        _transport = transport ?? new BridgeHttpTransport();
    }

    public async Task<List<PlatformAccountItem>> GetAuthSummaryAsync() =>
        (await FetchAccountSnapshotAsync()).Accounts;

    internal async Task<(List<PlatformAccountItem> Accounts, Dictionary<string, string> Owners)> FetchAccountSnapshotAsync(
        CancellationToken cancellationToken = default)
    {
        var result = new List<PlatformAccountItem>();
        var owners = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        try
        {
            var bridge = BaseUrl;
            using var response = await AuthorizationHttp.GetAsync($"{bridge}/api/auth/summary", cancellationToken);
            response.EnsureSuccessStatusCode();
            using var doc = JsonDocument.Parse(await response.Content.ReadAsStringAsync(cancellationToken));
            if (bridge != BaseUrl || !doc.RootElement.TryGetProperty("platforms", out var list))
                throw new JsonException("缺少平台账号列表");
            foreach (var item in list.EnumerateArray())
            {
                var src = item.GetProperty("source");
                var sourceId = src.GetProperty("id").GetString() ?? string.Empty;
                var auth = item.GetProperty("auth");
                var channels = new List<QrChannelItem>();
                if (auth.TryGetProperty("qrChannels", out var chArr) && chArr.ValueKind == JsonValueKind.Array)
                {
                    foreach (var ch in chArr.EnumerateArray())
                    {
                        var id = ch.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty;
                        var lbl = ch.TryGetProperty("label", out var lEl) ? lEl.GetString()
                            : (ch.TryGetProperty("name", out var nEl) ? nEl.GetString() : id);
                        if (!string.IsNullOrWhiteSpace(id))
                        {
                            channels.Add(new QrChannelItem { Id = id, Label = lbl ?? id });
                        }
                    }
                }
                var nickname = string.Empty;
                string? avatarUrl = null;
                if (auth.TryGetProperty("profile", out var prof) && prof.ValueKind == JsonValueKind.Object)
                {
                    if (prof.TryGetProperty("id", out var userId) && userId.ValueKind is JsonValueKind.String or JsonValueKind.Number
                        && userId.ToString() is not ("" or "0"))
                        owners[sourceId] = "id:" + userId;
                    if (prof.TryGetProperty("nickname", out var nk)) nickname = nk.GetString() ?? string.Empty;
                    if (prof.TryGetProperty("avatarUrl", out var av) && av.ValueKind == JsonValueKind.String)
                    {
                        avatarUrl = av.GetString();
                    }
                    else if (prof.TryGetProperty("avatar", out var av2) && av2.ValueKind == JsonValueKind.String)
                    {
                        avatarUrl = av2.GetString();
                    }
                    if (!string.IsNullOrWhiteSpace(avatarUrl) && avatarUrl.StartsWith("http://", StringComparison.OrdinalIgnoreCase))
                    {
                        avatarUrl = "https://" + avatarUrl[7..];
                    }
                }
                if (auth.TryGetProperty("updatedAt", out var updated) && updated.ValueKind == JsonValueKind.Number)
                    owners[sourceId] = owners.GetValueOrDefault(sourceId) + "|session:" + updated;
                var memberLabel = string.Empty;
                if (auth.TryGetProperty("membership", out var mem) && mem.ValueKind == JsonValueKind.Object)
                {
                    if (mem.TryGetProperty("label", out var ml)) memberLabel = ml.GetString() ?? string.Empty;
                }
                var brandColor = auth.TryGetProperty("brandColor", out var bc) && bc.ValueKind == JsonValueKind.String
                    ? bc.GetString() ?? "#5E9EFF"
                    : "#5E9EFF";
                var description = auth.TryGetProperty("description", out var desc) && desc.ValueKind == JsonValueKind.String
                    ? desc.GetString() ?? string.Empty
                    : string.Empty;
                var builtIn = auth.TryGetProperty("builtIn", out var bi) && bi.GetBoolean();
                var enabled = !auth.TryGetProperty("enabled", out var en) || en.GetBoolean();
                var glyph = src.TryGetProperty("glyph", out var gl) && gl.ValueKind == JsonValueKind.String
                    ? gl.GetString() ?? "♪"
                    : "♪";
                var pluginId = src.TryGetProperty("pluginId", out var pidEl) && pidEl.ValueKind == JsonValueKind.String
                    ? pidEl.GetString() ?? string.Empty
                    : string.Empty;
                var iconUrl = src.TryGetProperty("iconUrl", out var icEl) && icEl.ValueKind == JsonValueKind.String
                    ? icEl.GetString()
                    : (auth.TryGetProperty("iconUrl", out var aicEl) && aicEl.ValueKind == JsonValueKind.String
                        ? aicEl.GetString()
                        : null);
                var order = src.TryGetProperty("order", out var ordEl) && ordEl.ValueKind == JsonValueKind.Number
                    ? ordEl.GetInt32()
                    : 100;
                result.Add(new PlatformAccountItem
                {
                    SourceId = sourceId,
                    PluginId = pluginId,
                    Name = src.GetProperty("name").GetString() ?? string.Empty,
                    ShortName = src.TryGetProperty("shortName", out var sn) ? sn.GetString() ?? string.Empty : string.Empty,
                    Description = description,
                    BrandColor = brandColor,
                    Glyph = glyph,
                    IconUrl = string.IsNullOrWhiteSpace(iconUrl) ? null : iconUrl,
                    Order = order,
                    BuiltIn = builtIn,
                    Enabled = enabled,
                    Supported = auth.TryGetProperty("supported", out var sup) && sup.GetBoolean(),
                    LoggedIn = auth.TryGetProperty("loggedIn", out var li) && li.GetBoolean(),
                    SupportsQr = auth.TryGetProperty("qr", out var qr) && qr.GetBoolean(),
                    SupportsSms = auth.TryGetProperty("sms", out var sms) && sms.GetBoolean(),
                    SupportsPassword = auth.TryGetProperty("password", out var pwd) && pwd.GetBoolean(),
                    SupportsLocalQuick = auth.TryGetProperty("localQuick", out var lq) && lq.GetBoolean(),
                    SupportsCookie = auth.TryGetProperty("cookie", out var ck) && ck.GetBoolean(),
                    AuthorizationBridgeUrl = bridge,
                    SupportsWebLogin = auth.TryGetProperty("webLogin", out var wl) && wl.ValueKind == JsonValueKind.True ||
                        auth.TryGetProperty("webLoginAuthorizeUrl", out var direct) && direct.ValueKind == JsonValueKind.String &&
                        !string.IsNullOrWhiteSpace(direct.GetString()),
                    WebLoginAuthorizeUrl = auth.TryGetProperty("webLoginAuthorizeUrl", out var authorizeUrl)
                        && authorizeUrl.ValueKind == JsonValueKind.String ? authorizeUrl.GetString() : null,
                    WebLoginUrl = auth.TryGetProperty("webLoginUrl", out var wlu) && wlu.ValueKind == JsonValueKind.String
                        ? wlu.GetString()
                        : null,
                    WebLoginTitle = auth.TryGetProperty("webLoginTitle", out var wlt) && wlt.ValueKind == JsonValueKind.String
                        ? wlt.GetString()
                        : null,
                    WebLoginHint = auth.TryGetProperty("webLoginHint", out var wlh) && wlh.ValueKind == JsonValueKind.String
                        ? wlh.GetString()
                        : null,
                    WebLoginExtractScript = auth.TryGetProperty("webLoginExtractScript", out var wls) && wls.ValueKind == JsonValueKind.String
                        ? wls.GetString()
                        : null,
                    WebLoginTokenLabel = auth.TryGetProperty("webLoginTokenLabel", out var wll) && wll.ValueKind == JsonValueKind.String
                        ? wll.GetString()
                        : null,
                    CustomLoginButtonLabel = auth.TryGetProperty("loginButtonLabel", out var lblEl) && lblEl.ValueKind == JsonValueKind.String
                        ? lblEl.GetString()
                        : null,
                    HasLibrary = auth.TryGetProperty("hasLibrary", out var hl) && hl.GetBoolean(),
                    Nickname = nickname,
                    AvatarUrl = string.IsNullOrWhiteSpace(avatarUrl) ? null : avatarUrl,
                    MembershipLabel = memberLabel,
                    QrChannels = channels,
                });
            }
        }
        catch (Exception ex)
        {
            throw new InvalidOperationException("暂时无法刷新平台账号", ex);
        }
        return (result, owners);
    }

    public async Task<QrSessionPayload> CreateQrAsync(string sourceId, string? channel = null)
    {
        object body = string.IsNullOrWhiteSpace(channel) ? new { } : new { channel };
        var text = await _transport.PostJsonStrictAsync($"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/qr/create", body);
        using var doc = JsonDocument.Parse(text);
        var root = doc.RootElement;
        return new QrSessionPayload(
            root.TryGetProperty("key", out var k) ? k.GetString() ?? string.Empty : string.Empty,
            root.TryGetProperty("url", out var u) ? u.GetString() : null,
            root.TryGetProperty("imageBase64", out var b) ? b.GetString() : null,
            root.TryGetProperty("prompt", out var p) ? p.GetString() : null
        );
    }

    public async Task<QrPollPayload> PollQrAsync(string sourceId, string key)
    {
        var text = await _transport.PostJsonStrictAsync($"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/qr/poll", new { key });
        using var doc = JsonDocument.Parse(text);
        var root = doc.RootElement;
        string? nick = root.TryGetProperty("nickname", out var n) ? n.GetString() : null;
        if (string.IsNullOrWhiteSpace(nick) && root.TryGetProperty("profile", out var p) && p.ValueKind == JsonValueKind.Object)
        {
            if (p.TryGetProperty("nickname", out var pn)) nick = pn.GetString();
        }
        return new QrPollPayload(
            root.TryGetProperty("status", out var s) ? s.GetString() ?? "waiting" : "waiting",
            nick,
            root.TryGetProperty("message", out var m) ? m.GetString() : null
        );
    }

    public async Task CancelQrAsync(string sourceId, string key)
    {
        try
        {
            await _transport.PostJsonAsync($"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/qr/cancel", new { key });
        }
        catch
        {
            // 忽略取消异常
        }
    }

    public async Task SendSmsCodeAsync(string sourceId, string phone, string countryCode)
    {
        await _transport.PostJsonStrictAsync($"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/sms/send", new { phone, countryCode });
    }

    public async Task<string?> SmsLoginAsync(string sourceId, string phone, string code, string countryCode)
    {
        var text = await _transport.PostJsonStrictAsync($"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/sms/login", new { phone, code, countryCode });
        return ExtractProfileNickname(text);
    }

    public async Task<string?> PasswordLoginAsync(string sourceId, string phone, string password, string countryCode)
    {
        var text = await _transport.PostJsonStrictAsync(
            $"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/password",
            new { phone, password, countryCode }
        );
        return ExtractProfileNickname(text);
    }

    public async Task<LocalQqDetectPayload> DetectLocalAccountsAsync(string sourceId)
    {
        var accounts = new List<LocalQqAccountItem>();
        try
        {
            using var doc = await _transport.GetJsonAsync($"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/local-accounts");
            if (doc is null) return new LocalQqDetectPayload(false, false, string.Empty, string.Empty, accounts);
            var root = doc.RootElement;
            if (root.TryGetProperty("accounts", out var arr) && arr.ValueKind == JsonValueKind.Array)
            {
                foreach (var el in arr.EnumerateArray())
                {
                    var uin = el.TryGetProperty("uin", out var u) ? u.GetString() ?? string.Empty : string.Empty;
                    if (string.IsNullOrWhiteSpace(uin)) continue;
                    accounts.Add(new LocalQqAccountItem
                    {
                        Uin = uin,
                        Nickname = el.TryGetProperty("nickname", out var n) ? n.GetString() ?? uin : uin,
                        AvatarUrl = el.TryGetProperty("avatarUrl", out var a) ? a.GetString() ?? string.Empty : string.Empty,
                    });
                }
            }
            return new LocalQqDetectPayload(
                root.TryGetProperty("supported", out var s) && s.GetBoolean(),
                root.TryGetProperty("protocolAvailable", out var pa) && pa.GetBoolean(),
                root.TryGetProperty("sessionToken", out var st) ? st.GetString() ?? string.Empty : string.Empty,
                root.TryGetProperty("hint", out var h) ? h.GetString() ?? string.Empty : string.Empty,
                accounts
            );
        }
        catch
        {
            return new LocalQqDetectPayload(false, false, string.Empty, string.Empty, accounts);
        }
    }

    public async Task<string?> LocalQuickLoginAsync(string sourceId, string uin, string sessionToken)
    {
        var text = await _transport.PostJsonStrictAsync(
            $"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/local-quick",
            new { uin, sessionToken }
        );
        return ExtractProfileNickname(text);
    }

    public async Task<string?> BindAuthorizationAsync(PlatformAccountItem platform, string credential,
        CancellationToken cancellationToken = default)
    {
        if (platform.AuthorizationBridgeUrl is not { } bridge || bridge != BaseUrl || !platform.Enabled ||
            !platform.Supported || PluginAuthorization.Https(platform.WebLoginAuthorizeUrl) is null)
            throw new InvalidOperationException("授权配置已变更");
        var (accounts, _) = await FetchAccountSnapshotAsync(cancellationToken);
        var current = accounts.SingleOrDefault(a => a.SourceId == platform.SourceId);
        if (current is not { Enabled: true, Supported: true, SupportsWebLogin: true } ||
            current.AuthorizationBridgeUrl != bridge || current.PluginId != platform.PluginId ||
            current.WebLoginAuthorizeUrl != platform.WebLoginAuthorizeUrl)
            throw new InvalidOperationException("平台配置已变更");
        return await CookieLoginAsync(platform.SourceId, credential, bridge, cancellationToken);
    }

    public async Task<string?> CookieLoginAsync(string sourceId, string cookie, string? expectedBridge = null,
        CancellationToken cancellationToken = default)
    {
        var bridge = expectedBridge ?? BaseUrl;
        if (bridge != BaseUrl || sourceId is "" or "." or ".." || string.IsNullOrWhiteSpace(cookie))
            throw new InvalidOperationException("平台或凭据无效");
        using var response = await AuthorizationHttp.PostAsJsonAsync(
            $"{bridge}/api/sources/{Uri.EscapeDataString(sourceId)}/auth/cookie", new { cookie }, cancellationToken);
        if (!response.IsSuccessStatusCode) throw new InvalidOperationException("平台未能验证凭据，请检查账号和网络");
        var text = await response.Content.ReadAsStringAsync(cancellationToken);
        using var doc = JsonDocument.Parse(text);
        if (!doc.RootElement.TryGetProperty("ok", out var ok) || ok.ValueKind != JsonValueKind.True ||
            !doc.RootElement.TryGetProperty("loggedIn", out var loggedIn) || loggedIn.ValueKind != JsonValueKind.True)
            throw new InvalidOperationException("平台未确认登录");
        return ExtractProfileNickname(text);
    }

    public async Task<bool> TogglePlatformAsync(string sourceId, bool enabled)
    {
        using var doc = await _transport.PatchJsonAsync(
            $"/api/platforms/{Uri.EscapeDataString(sourceId)}/toggle",
            new { enabled }
        );
        return doc is not null;
    }

    public async Task<bool> LogoutAsync(string sourceId)
    {
        using var doc = await _transport.PostJsonAsync($"/api/sources/{Uri.EscapeDataString(sourceId)}/auth/logout", new { });
        return doc is not null
            && (!doc.RootElement.TryGetProperty("error", out var errEl) || errEl.ValueKind == JsonValueKind.Null
                || (errEl.ValueKind == JsonValueKind.String && string.IsNullOrWhiteSpace(errEl.GetString())))
            && (!doc.RootElement.TryGetProperty("ok", out var ok) || ok.ValueKind == JsonValueKind.True)
            && (!doc.RootElement.TryGetProperty("loggedIn", out var logged) || logged.ValueKind == JsonValueKind.False);
    }

    public async Task<(List<UserPlaylistItem> Playlists, List<SongItem> LikedSongs)> FetchLibraryAsync(
        string sourceId, bool summary = false, CancellationToken cancellationToken = default, bool requireLikes = false)
    {
        var playlists = new List<UserPlaylistItem>();
        var songs = new List<SongItem>();
        var path = $"/api/sources/{Uri.EscapeDataString(sourceId)}/library" + (summary ? "?summary=true" : "");
        using var response = await _transport.Http.GetAsync(_transport.BuildUrl(path), cancellationToken)
            .ConfigureAwait(false);
        response.EnsureSuccessStatusCode();
        using var stream = await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false);
        using var doc = await JsonDocument.ParseAsync(stream, cancellationToken: cancellationToken).ConfigureAwait(false);
        if (doc.RootElement.TryGetProperty("error", out var error) && error.ValueKind == JsonValueKind.String
            && !string.IsNullOrWhiteSpace(error.GetString()))
            throw new JsonException("资料库请求失败");

        if (doc.RootElement.TryGetProperty("playlists", out var plArr) && plArr.ValueKind == JsonValueKind.Array)
        {
            foreach (var el in plArr.EnumerateArray())
            {
                var id = el.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty;
                var name = el.TryGetProperty("name", out var nEl) ? nEl.GetString() ?? string.Empty : string.Empty;
                if (string.IsNullOrWhiteSpace(id) || string.IsNullOrWhiteSpace(name)) continue;
                var cover = el.TryGetProperty("coverUrl", out var cEl) ? cEl.GetString() : null;
                var srcName = el.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? sourceId : sourceId;
                var count = el.TryGetProperty("trackCount", out var tcEl) && tcEl.ValueKind == JsonValueKind.Number
                    ? tcEl.GetInt32()
                    : 0;
                var groupId = el.TryGetProperty("groupId", out var giEl) && giEl.ValueKind == JsonValueKind.String
                    ? giEl.GetString() ?? string.Empty
                    : string.Empty;
                var groupName = el.TryGetProperty("groupName", out var gnEl) && gnEl.ValueKind == JsonValueKind.String
                    ? gnEl.GetString() ?? string.Empty
                    : string.Empty;
                var groupOrder = el.TryGetProperty("groupOrder", out var goEl) && goEl.ValueKind == JsonValueKind.Number
                    ? goEl.GetInt32()
                    : 0;
                var isSubscribed = el.TryGetProperty("isSubscribed", out var subEl) && subEl.ValueKind == JsonValueKind.True;
                var creatorName = el.TryGetProperty("creatorName", out var cnEl) && cnEl.ValueKind == JsonValueKind.String
                    ? cnEl.GetString() ?? string.Empty
                    : string.Empty;
                playlists.Add(new UserPlaylistItem
                {
                    Id = id,
                    SourceId = sourceId,
                    SourceName = srcName,
                    Name = name,
                    CoverUrl = string.IsNullOrWhiteSpace(cover) ? null : cover,
                    TrackCount = count,
                    IsCloud = true,
                    GroupId = groupId,
                    GroupName = groupName,
                    GroupOrder = groupOrder,
                    IsSubscribed = isSubscribed,
                    CreatorName = creatorName,
                });
            }
            if (plArr.GetArrayLength() != 0 && playlists.Count == 0)
                throw new JsonException("歌单摘要内容无效");
        }
        else if (summary)
        {
            throw new JsonException("歌单摘要缺少列表");
        }

        // 兼容尚未识别 summary 参数的旧版引擎，避免为侧栏构建整份红心曲目。
        if (!summary && doc.RootElement.TryGetProperty("likedSongs", out var arr) && arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var el in arr.EnumerateArray())
            {
                cancellationToken.ThrowIfCancellationRequested();
                var song = BridgeHttpTransport.ParseSongElement(el, sourceId);
                if (!string.IsNullOrWhiteSpace(song.Id) && !string.IsNullOrWhiteSpace(song.Title))
                {
                    songs.Add(song);
                }
            }
            if (requireLikes && arr.GetArrayLength() > 0 && songs.Count == 0)
                throw new JsonException("喜欢曲目列表无效");
        }
        else if (requireLikes) throw new JsonException("资料库缺少喜欢曲目列表");
        return (playlists, songs);
    }

    public async Task<List<SongItem>> FetchLibraryLikedSongsAsync(string sourceId)
    {
        var (_, liked) = await FetchLibraryAsync(sourceId);
        return liked;
    }

    public async Task<PagedSongsPayload> FetchLikedSongsPageAsync(
        string sourceId,
        int offset = 0,
        int limit = 50,
        bool refresh = false,
        CancellationToken cancellationToken = default)
    {
        var safeOffset = Math.Max(0, offset);
        var safeLimit = Math.Clamp(limit, 1, 200);
        var path = $"/api/sources/{Uri.EscapeDataString(sourceId)}/liked-songs?offset={safeOffset}&limit={safeLimit}"
            + (refresh ? "&refresh=true" : string.Empty);
        using var response = await _transport.Http.GetAsync(_transport.BuildUrl(path), cancellationToken)
            .ConfigureAwait(false);
        if (response.StatusCode == System.Net.HttpStatusCode.NotFound && safeOffset == 0)
        {
            // 兼容尚未升级分页接口的旧版 Bridge 服务。
            var (_, liked) = await FetchLibraryAsync(sourceId, summary: false, cancellationToken, requireLikes: true)
                .ConfigureAwait(false);
            return new PagedSongsPayload(liked, liked.Count, liked.Count, false, sourceId);
        }
        response.EnsureSuccessStatusCode();
        using var stream = await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false);
        using var doc = await JsonDocument.ParseAsync(stream, cancellationToken: cancellationToken).ConfigureAwait(false);
        var root = doc.RootElement;
        if (root.TryGetProperty("error", out var error) && error.ValueKind == JsonValueKind.String
            && !string.IsNullOrWhiteSpace(error.GetString()))
            throw new JsonException("喜欢的歌曲请求失败");

        var items = new List<SongItem>();
        if (root.TryGetProperty("items", out var arr) && arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var el in arr.EnumerateArray())
            {
                var song = BridgeHttpTransport.ParseSongElement(el, sourceId);
                if (!string.IsNullOrWhiteSpace(song.Id) && !string.IsNullOrWhiteSpace(song.Title))
                    items.Add(song);
            }
        }
        var nextOffset = root.TryGetProperty("nextOffset", out var noEl) && noEl.ValueKind == JsonValueKind.Number
            ? noEl.GetInt32()
            : safeOffset + items.Count;
        var total = root.TryGetProperty("total", out var totEl) && totEl.ValueKind == JsonValueKind.Number
            ? Math.Max(totEl.GetInt32(), nextOffset)
            : nextOffset;
        var hasMore = root.TryGetProperty("hasMore", out var hmEl)
            ? hmEl.ValueKind == JsonValueKind.True
            : items.Count > 0 && nextOffset < total;
        return new PagedSongsPayload(items, total, nextOffset, hasMore, sourceId);
    }

    public async Task<List<SongItem>> FetchPlaylistTracksAsync(string sourceId, string playlistId)
    {
        var songs = new List<SongItem>();
        using var doc = await _transport.PostJsonAsync("/api/detail", new
        {
            sourceId,
            kind = "playlist",
            id = playlistId,
        });
        if (doc is null || !doc.RootElement.TryGetProperty("detail", out var detail) || detail.ValueKind != JsonValueKind.Object)
        {
            return songs;
        }
        detail.TryGetProperty("tracks", out var arr);
        if (detail.TryGetProperty("songs", out var alternate) && alternate.ValueKind == JsonValueKind.Array
            && (arr.ValueKind != JsonValueKind.Array || alternate.GetArrayLength() > arr.GetArrayLength()))
            arr = alternate;
        if (arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var el in arr.EnumerateArray())
            {
                var song = BridgeHttpTransport.ParseSongElement(el, sourceId);
                if (!string.IsNullOrWhiteSpace(song.Id) && !string.IsNullOrWhiteSpace(song.Title))
                {
                    songs.Add(song);
                }
            }
        }
        return songs;
    }

    private static string? ExtractProfileNickname(string json)
    {
        using var doc = JsonDocument.Parse(json);
        return doc.RootElement.TryGetProperty("profile", out var p) && p.ValueKind == JsonValueKind.Object
            && p.TryGetProperty("nickname", out var n) ? n.GetString() : null;
    }
}
