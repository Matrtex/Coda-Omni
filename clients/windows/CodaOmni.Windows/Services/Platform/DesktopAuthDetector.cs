// Windows 本机桌面端登录环境与系统代理安全检测器：仅读取标准进程名与 Windows Internet Settings 注册表，严禁触碰加密隐私文件。

using System.Diagnostics;
using Microsoft.Win32;

namespace CodaOmni.Windows.Services;

public sealed record DesktopAppsStatus(
    bool QqRunning,
    string QqAppLabel,
    bool WeChatRunning,
    string WeChatAppLabel,
    string SummaryText);

public static class DesktopAuthDetector
{
    /// 安全检测本机是否正在运行桌面版 QQ / TIM 与微信客户端。
    public static DesktopAppsStatus DetectRunningApps()
    {
        var qq = FindRunningApp(new[] { ("QQ", "桌面版 QQ"), ("TIM", "TIM 桌面端") });
        var wx = FindRunningApp(new[] { ("WeChat", "微信桌面端"), ("Weixin", "微信 4.0 桌面端") });

        var parts = new List<string>();
        if (qq.Running) parts.Add($"{qq.Label} 运行中");
        if (wx.Running) parts.Add($"{wx.Label} 运行中");
        var summary = parts.Count > 0
            ? $"已检测到本机 {string.Join(" · ", parts)}"
            : "未检测到运行中的桌面 QQ 或微信客户端（仍可直接扫码或网页登录）";

        return new DesktopAppsStatus(qq.Running, qq.Label, wx.Running, wx.Label, summary);
    }

    private static (bool Running, string Label) FindRunningApp(IEnumerable<(string ProcessName, string Display)> candidates)
    {
        foreach (var (procName, label) in candidates)
        {
            try
            {
                var procs = Process.GetProcessesByName(procName);
                try
                {
                    if (procs.Length > 0)
                    {
                        return (true, label);
                    }
                }
                finally
                {
                    foreach (var p in procs) p.Dispose();
                }
            }
            catch
            {
                // 忽略单进程枚举权限限制
            }
        }
        return (false, string.Empty);
    }

    /// 安全读取当前 Windows 用户的系统代理地址（与 Rust Bridge 系统代理逻辑对齐）。
    public static string? DetectSystemProxyAddress()
    {
        foreach (var key in new[] { "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy" })
        {
            var env = Environment.GetEnvironmentVariable(key)?.Trim();
            if (!string.IsNullOrWhiteSpace(env)) return env;
        }
        try
        {
            using var reg = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
            if (reg is null) return null;
            var enabled = Convert.ToInt32(reg.GetValue("ProxyEnable", 0));
            if (enabled == 0) return null;
            var raw = reg.GetValue("ProxyServer")?.ToString()?.Trim();
            if (string.IsNullOrWhiteSpace(raw)) return null;
            if (!raw.Contains('='))
            {
                return raw.Contains("://") ? raw : $"http://{raw}";
            }
            foreach (var seg in raw.Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
            {
                var eq = seg.IndexOf('=');
                if (eq <= 0) continue;
                var scheme = seg[..eq].Trim().ToLowerInvariant();
                var addr = seg[(eq + 1)..].Trim();
                if (scheme is "https" or "http" && !string.IsNullOrWhiteSpace(addr))
                {
                    return addr.Contains("://") ? addr : $"http://{addr}";
                }
                if (scheme == "socks" && !string.IsNullOrWhiteSpace(addr))
                {
                    return addr.Contains("://") ? addr : $"socks5h://{addr}";
                }
            }
        }
        catch
        {
            // 忽略注册表不可读异常
        }
        return null;
    }
}
