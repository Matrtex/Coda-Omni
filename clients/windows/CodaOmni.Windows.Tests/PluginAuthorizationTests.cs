// 验证插件授权的来源、回调与时效以及 Bridge 的账号绑定边界，全程使用模拟数据。

using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Tests;

internal static class PluginAuthorizationTests
{
    private const string Entry = "https://auth.example.invalid/login?lang=zh";
    private const string Callback = "codaomni-auth://complete#";

    private sealed class Clock : TimeProvider
    {
        public long Ticks { get; set; }
        public override long GetTimestamp() => Ticks;
        public override long TimestampFrequency => TimeSpan.TicksPerSecond;
    }

    public static async Task<int> RunAsync()
    {
        var count = 0;
        void Check(bool success, string label)
        {
            if (!success) throw new Exception("插件授权测试失败 " + label);
            count++;
        }

        foreach (var invalid in new string?[]
        {
            null, "", "https:", "https:x", "https://", "https:///login", "http://example.invalid",
            "https://@example.invalid", "https://user@example.invalid/", "https://user:pass@example.invalid/",
            "https://host.invalid:0/", "https://host.invalid:/", "https://host.invalid:123456",
            "https://a\\@b.example.invalid", "https://auth.example.invalid/login#state=old",
            "https://auth.example.invalid/#", "file:///login", "javascript:void(0)", Entry + " "
        }) Check(PluginAuthorization.Https(invalid) == null, "无效登录地址");

        static PluginAuthorization Open() => new(new Uri(Entry));
        static string State(PluginAuthorization request) => new Uri(request.LaunchUrl).Fragment[1..].Split('&')[0];
        var session = Open();
        var state = State(session);
        Check(session.LaunchUrl == $"{Entry}#{state}&client=native" && state.Length == 38 &&
              state.StartsWith("state=", StringComparison.Ordinal) && state[6..].All(char.IsAsciiHexDigitLower), "随机挑战");
        Check(State(Open()) != state, "会话独立");
        Check(PluginAuthorization.Origin(session.Entry) == "https://auth.example.invalid", "地址栏不泄露查询参数");
        Check(PluginAuthorization.Origin(new Uri("https://示例.invalid:9443/a")) == "https://xn--fsq092h.invalid:9443", "国际化域名");
        Check(session.IsEntryOrigin("https://AUTH.example.invalid:443/grant#ok"), "同来源跳转");
        foreach (var address in new[]
        {
            "http://auth.example.invalid", "https://auth.example.invalid.evil.invalid/",
            "https://auth.example.invalid:444/", "https://@auth.example.invalid/", "about:blank"
        }) Check(!session.IsEntryOrigin(address), "拒绝不可信来源");

        var callback = Callback + state + "&credential=a%2Bb%3D%26c+d%23e";
        Check(session.TryComplete(session.LaunchUrl, callback, out var token) && token == "a+b=&c d#e", "准确解码");
        Check(!session.TryComplete(Entry, callback, out _), "防止回调重放");
        Check(!Open().TryComplete(Entry, callback, out _), "防止跨会话重放");
        var cancel = Open();
        Check(cancel.TryComplete(Entry, Callback + "error=cancelled&" + State(cancel), out var empty) && empty == null, "主动取消");
        var clock = new Clock();
        var timed = new PluginAuthorization(new Uri(Entry), clock);
        clock.Ticks += PluginAuthorization.Lifetime.Ticks;
        Check(!timed.TryComplete(Entry, Callback + State(timed) + "&credential=valid", out _), "五分钟超时");
        var spoof = Open();
        Check(!spoof.TryComplete("https://other.invalid", Callback + State(spoof) + "&credential=valid", out _), "拒绝子页来源");
        foreach (var invalid in new[]
        {
            "other://complete#STATE&credential=value", "codaomni-auth://complete/#STATE&credential=value",
            "codaomni-auth://complete?credential=value#STATE", Callback + "STATE&STATE",
            Callback + "STATE&credential=a&credential=b", Callback + "STATE&credential=a&error=cancelled",
            Callback + "STATE&error=unknown", Callback + "STATE&credential=", Callback + "STATE&credential=+",
            Callback + "STATE&credential=%ZZ", Callback + "STATE&credential=%", Callback + "STATE&credential=%ff",
            Callback + "STATE&credential=a%00b", Callback + "STATE&credential=a%0D%0Ab",
            Callback + "STATE&credential=a?b", Callback + "STATE&credential=" + new string('x', 8193)
        })
        {
            var attempt = Open();
            Check(!attempt.TryComplete(Entry, invalid.Replace("STATE", State(attempt)), out _), "拒绝异常回调");
        }
        var priorUrl = ArtworkImageHelper.BridgeBaseUrl;
        try { await VerifyBridgeAsync(Check); }
        finally { ArtworkImageHelper.BridgeBaseUrl = priorUrl; }
        return count;
    }

    private static async Task VerifyBridgeAsync(Action<bool, string> check)
    {
        using var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var origin = $"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}";
        probe.Stop();
        using var listener = new HttpListener();
        listener.Prefixes.Add(origin + "/");
        listener.Start();
        var client = new BridgeAuthClient(new BridgeHttpTransport(origin));
        Task<HttpListenerContext> Next() => listener.GetContextAsync().WaitAsync(TimeSpan.FromSeconds(4));
        static void Reply(HttpListenerContext context, object body)
        {
            context.Response.ContentType = "application/json";
            context.Response.Close(JsonSerializer.SerializeToUtf8Bytes(body), false);
        }
        async Task Summary(string pluginId = "demo", string entry = Entry, bool enabled = true)
        {
            var context = await Next();
            check(context.Request.Url?.AbsolutePath == "/api/auth/summary" && context.Request.HttpMethod == "GET", "复核账号");
            Reply(context, new
            {
                platforms = new[] { new
                {
                    source = new { id = "source", name = "模拟账号", pluginId },
                    auth = new { enabled, supported = true, webLoginAuthorizeUrl = entry }
                } }
            });
        }
        static async Task<bool> Rejected(Task<string?> task)
        {
            try { await task.WaitAsync(TimeSpan.FromSeconds(4)); return false; }
            catch (InvalidOperationException) { return true; }
        }
        var read = client.GetAuthSummaryAsync();
        await Summary();
        var account = (await read).Single();
        check(account.SupportsWebLogin && account.WebLoginAuthorizeUrl == Entry, "独立授权入口");
        Task<string?> Bind() => client.BindAuthorizationAsync(account, "demo-credential");
        client.BaseUrl = origin + "/other";
        check(await Rejected(Bind()), "登录弹窗期间切换 Bridge");
        client.BaseUrl = origin;
        var changed = Bind();
        await Summary(pluginId: "replacement");
        check(await Rejected(changed), "插件变更");
        var moved = Bind();
        await Summary(entry: Entry + "2");
        check(await Rejected(moved), "授权地址变更");
        var disabled = Bind();
        await Summary(enabled: false);
        check(await Rejected(disabled), "插件停用");
        var direct = Bind();
        await Summary();
        var request = await Next();
        check(request.Request.Url?.PathAndQuery == "/api/sources/source/auth/cookie" &&
              request.Request.HttpMethod == "POST", "仅通过请求体传输凭据");
        using var body = await JsonDocument.ParseAsync(request.Request.InputStream);
        check(body.RootElement.GetProperty("cookie").GetString() == "demo-credential", "提交授权结果");
        Reply(request, new { ok = true, loggedIn = true, profile = new { nickname = "模拟听友" } });
        check(await direct == "模拟听友", "验证并绑定");
        var refused = Bind();
        await Summary();
        Reply(await Next(), new { ok = true, loggedIn = false });
        check(await Rejected(refused), "不得误认登录成功");
        var redirect = Bind();
        await Summary();
        var destination = await Next();
        destination.Response.StatusCode = 307;
        destination.Response.RedirectLocation = origin + "/other";
        destination.Response.Close();
        check(await Rejected(redirect), "凭据禁止重定向");
    }
}
