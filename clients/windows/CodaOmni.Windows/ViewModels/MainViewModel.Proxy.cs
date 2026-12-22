// Windows 主视图模型网络与代理分部：管理跟随系统/自定义/直连代理、智能分流、热同步 Bridge 与三通道连通性实测。

using System.Collections.ObjectModel;
using System.Windows;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private string _proxyMode = "system";
    private string _proxyProtocol = "http";
    private string _proxyHost = "127.0.0.1";
    private string _proxyPortText = "7890";
    private string _proxyUsername = string.Empty;
    private string _proxyPassword = string.Empty;
    private string _proxyScope = "overseas";
    private string _detectedSystemProxy = string.Empty;
    private string _effectiveProxyDisplay = string.Empty;
    private string _proxyStatusHint = "默认跟随 Windows 系统代理，并仅对 GitHub 更新与海外音乐插件启用智能分流";
    private bool _isTestingProxy;
    private bool _isSavingProxy;

    public ObservableCollection<ProxyProbeResultItem> ProxyTestResults { get; } = new();

    public string ProxyMode
    {
        get => _proxyMode;
        set
        {
            var norm = NormalizeProxyMode(value);
            if (SetField(ref _proxyMode, norm))
            {
                OnPropertyChanged(nameof(ProxyCustomFieldsVisibility));
                OnPropertyChanged(nameof(ProxyScopeRowVisibility));
                OnPropertyChanged(nameof(ProxyModeSummaryText));
                SavePersistedSettings();
            }
        }
    }

    public string ProxyProtocol
    {
        get => _proxyProtocol;
        set
        {
            var norm = value?.Trim().ToLowerInvariant() switch
            {
                "https" => "https",
                "socks5" => "socks5",
                _ => "http"
            };
            if (SetField(ref _proxyProtocol, norm)) SavePersistedSettings();
        }
    }

    public string ProxyHost
    {
        get => _proxyHost;
        set
        {
            if (SetField(ref _proxyHost, value ?? string.Empty)) SavePersistedSettings();
        }
    }

    public string ProxyPortText
    {
        get => _proxyPortText;
        set
        {
            if (SetField(ref _proxyPortText, value ?? string.Empty)) SavePersistedSettings();
        }
    }

    public string ProxyUsername
    {
        get => _proxyUsername;
        set
        {
            if (SetField(ref _proxyUsername, value ?? string.Empty)) SavePersistedSettings();
        }
    }

    public string ProxyPassword
    {
        get => _proxyPassword;
        set
        {
            if (SetField(ref _proxyPassword, value ?? string.Empty)) SavePersistedSettings();
        }
    }

    public string ProxyScope
    {
        get => _proxyScope;
        set
        {
            var norm = string.Equals(value?.Trim(), "global", StringComparison.OrdinalIgnoreCase)
                ? "global"
                : "overseas";
            if (SetField(ref _proxyScope, norm))
            {
                OnPropertyChanged(nameof(ProxyScopeHintText));
                SavePersistedSettings();
            }
        }
    }

    public string DetectedSystemProxy
    {
        get => _detectedSystemProxy;
        private set
        {
            if (SetField(ref _detectedSystemProxy, value))
            {
                OnPropertyChanged(nameof(DetectedSystemProxyLabel));
            }
        }
    }

    public string EffectiveProxyDisplay
    {
        get => _effectiveProxyDisplay;
        private set
        {
            if (SetField(ref _effectiveProxyDisplay, value))
            {
                OnPropertyChanged(nameof(EffectiveProxyBadgeLabel));
            }
        }
    }

    public string ProxyStatusHint
    {
        get => _proxyStatusHint;
        private set => SetField(ref _proxyStatusHint, value);
    }

    public bool IsTestingProxy
    {
        get => _isTestingProxy;
        private set
        {
            if (SetField(ref _isTestingProxy, value))
            {
                OnPropertyChanged(nameof(TestProxyButtonLabel));
            }
        }
    }

    public bool IsSavingProxy
    {
        get => _isSavingProxy;
        private set => SetField(ref _isSavingProxy, value);
    }

    public Visibility ProxyCustomFieldsVisibility =>
        _proxyMode == "custom" ? Visibility.Visible : Visibility.Collapsed;

    public Visibility ProxyScopeRowVisibility =>
        _proxyMode == "direct" ? Visibility.Collapsed : Visibility.Visible;

    public Visibility HasProxyTestResultsVisibility =>
        ProxyTestResults.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public string TestProxyButtonLabel => IsTestingProxy ? "测试连通性中…" : "测试连通性";

    public string DetectedSystemProxyLabel => string.IsNullOrWhiteSpace(_detectedSystemProxy)
        ? "未检测到 Windows 系统代理（当前直连）"
        : $"已识别系统代理：{_detectedSystemProxy}";

    public string EffectiveProxyBadgeLabel => _proxyMode == "direct"
        ? "直连模式"
        : (string.IsNullOrWhiteSpace(_effectiveProxyDisplay)
            ? "未启用代理（直连）"
            : $"生效代理：{_effectiveProxyDisplay}");

    public string ProxyModeSummaryText => _proxyMode switch
    {
        "custom" => "使用下方手动填写的 HTTP / HTTPS / SOCKS5 代理服务器",
        "direct" => "所有在线音源与更新请求全部直连，忽略系统代理配置",
        _ => DetectedSystemProxyLabel
    };

    public string ProxyScopeHintText => _proxyScope == "global"
        ? "全部海外更新、海外音乐插件与国内曲库插件统一经由代理访问"
        : "推荐：仅 GitHub 热更新与海外音乐插件经由代理，国内曲库插件直连避免版权受限";

    private void LoadLocalProxyFields(WindowsAppSettings saved)
    {
        _proxyMode = NormalizeProxyMode(saved.ProxyMode);
        _proxyProtocol = saved.ProxyProtocol is "https" or "socks5" ? saved.ProxyProtocol : "http";
        _proxyHost = string.IsNullOrWhiteSpace(saved.ProxyHost) ? "127.0.0.1" : saved.ProxyHost.Trim();
        _proxyPortText = (saved.ProxyPort is > 0 and <= 65535 ? saved.ProxyPort : 7890).ToString();
        _proxyUsername = saved.ProxyUsername ?? string.Empty;
        _proxyPassword = saved.ProxyPassword ?? string.Empty;
        _proxyScope = string.Equals(saved.ProxyScope, "global", StringComparison.OrdinalIgnoreCase)
            ? "global"
            : "overseas";
        DetectedSystemProxy = DesktopAuthDetector.DetectSystemProxyAddress() ?? string.Empty;
        if (_proxyMode == "system")
        {
            EffectiveProxyDisplay = DetectedSystemProxy;
        }
    }

    private NetworkProxyConfigDto BuildProxyDto()
    {
        var port = int.TryParse(_proxyPortText.Trim(), out var parsed) && parsed is > 0 and <= 65535
            ? parsed
            : 7890;
        return new NetworkProxyConfigDto
        {
            Mode = _proxyMode,
            Protocol = _proxyProtocol,
            Host = _proxyHost.Trim(),
            Port = port,
            Username = _proxyUsername.Trim(),
            Password = _proxyPassword,
            Scope = _proxyScope,
        };
    }

    /// 从本地 Bridge 同步当前代理状态；若本地有保存过自定义偏好则自动对齐生效。
    public async Task LoadProxyConfigAsync()
    {
        DetectedSystemProxy = DesktopAuthDetector.DetectSystemProxyAddress() ?? string.Empty;
        try
        {
            var remote = await _bridge.Network.GetProxyStatusAsync();
            if (remote is null) return;
            if (!string.IsNullOrWhiteSpace(remote.DetectedSystemProxy))
            {
                DetectedSystemProxy = remote.DetectedSystemProxy;
            }
            _proxyMode = NormalizeProxyMode(remote.Config.Mode);
            _proxyProtocol = remote.Config.Protocol;
            if (!string.IsNullOrWhiteSpace(remote.Config.Host)) _proxyHost = remote.Config.Host;
            if (remote.Config.Port > 0) _proxyPortText = remote.Config.Port.ToString();
            _proxyUsername = remote.Config.Username;
            _proxyPassword = remote.Config.Password;
            _proxyScope = remote.Config.Scope == "global" ? "global" : "overseas";
            EffectiveProxyDisplay = remote.EffectiveProxy;
            ProxyStatusHint = remote.Active
                ? $"代理已生效（{remote.EffectiveProxy}），无需重启立即用于热更新与海外音源"
                : (_proxyMode == "direct"
                    ? "当前已切换为直连模式"
                    : "跟随系统模式：当前系统未开启全局代理，按直连访问");
            NotifyAllProxyProperties();
        }
        catch
        {
            // 忽略离线态
        }
    }

    public async Task SaveAndApplyProxyAsync()
    {
        if (IsSavingProxy) return;
        IsSavingProxy = true;
        try
        {
            var dto = BuildProxyDto();
            if (dto.Mode == "custom" && string.IsNullOrWhiteSpace(dto.Host))
            {
                ProxyStatusHint = "请填写有效的自定义代理服务器地址（如 127.0.0.1）";
                return;
            }
            var res = await _bridge.Network.SaveProxyConfigAsync(dto);
            if (!string.IsNullOrWhiteSpace(res.DetectedSystemProxy))
            {
                DetectedSystemProxy = res.DetectedSystemProxy;
            }
            EffectiveProxyDisplay = res.EffectiveProxy;
            SavePersistedSettings();
            ProxyStatusHint = res.Active
                ? $"已立即生效：{res.EffectiveProxy}（{(dto.Scope == "global" ? "全局代理" : "智能分流")}）"
                : (dto.Mode == "direct" ? "已切换为直连模式并立即生效" : "已保存为跟随系统模式（当前系统未开启代理）");
            StatusMessage = ProxyStatusHint;
            NotifyAllProxyProperties();
        }
        catch (Exception ex)
        {
            ProxyStatusHint = $"保存代理配置失败：{ex.Message}";
            StatusMessage = ProxyStatusHint;
        }
        finally
        {
            IsSavingProxy = false;
        }
    }

    public async Task TestProxyConnectivityAsync()
    {
        if (IsTestingProxy) return;
        IsTestingProxy = true;
        ProxyStatusHint = "正在并行检测 GitHub 更新通道、海外通道与国内通道连通性…";
        try
        {
            var (eff, probes) = await _bridge.Network.TestProxyAsync(BuildProxyDto());
            EffectiveProxyDisplay = eff;
            ProxyTestResults.Clear();
            foreach (var p in probes) ProxyTestResults.Add(p);
            OnPropertyChanged(nameof(HasProxyTestResultsVisibility));
            var okCount = probes.Count(p => p.Ok);
            ProxyStatusHint = okCount == probes.Count && probes.Count > 0
                ? $"全部 {probes.Count} 条网络通道测试通过（{(string.IsNullOrWhiteSpace(eff) ? "直连" : eff)}）"
                : $"通道检测完成：{okCount}/{probes.Count} 可达，可调整代理地址或分流模式后重试";
        }
        catch (Exception ex)
        {
            ProxyStatusHint = $"连通性测试失败：{ex.Message}";
        }
        finally
        {
            IsTestingProxy = false;
        }
    }

    private void NotifyAllProxyProperties()
    {
        OnPropertyChanged(nameof(ProxyMode));
        OnPropertyChanged(nameof(ProxyProtocol));
        OnPropertyChanged(nameof(ProxyHost));
        OnPropertyChanged(nameof(ProxyPortText));
        OnPropertyChanged(nameof(ProxyUsername));
        OnPropertyChanged(nameof(ProxyPassword));
        OnPropertyChanged(nameof(ProxyScope));
        OnPropertyChanged(nameof(ProxyCustomFieldsVisibility));
        OnPropertyChanged(nameof(ProxyScopeRowVisibility));
        OnPropertyChanged(nameof(ProxyModeSummaryText));
        OnPropertyChanged(nameof(ProxyScopeHintText));
        OnPropertyChanged(nameof(DetectedSystemProxyLabel));
        OnPropertyChanged(nameof(EffectiveProxyBadgeLabel));
    }

    private static string NormalizeProxyMode(string? mode) =>
        mode?.Trim().ToLowerInvariant() switch
        {
            "custom" => "custom",
            "direct" => "direct",
            _ => "system"
        };
}
