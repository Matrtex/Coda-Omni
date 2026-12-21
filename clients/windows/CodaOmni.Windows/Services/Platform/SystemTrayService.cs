// Windows 原生系统托盘后台常驻服务：基于 Win32 Shell_NotifyIconW 零依赖实现托盘图标、气泡提示、左键还原与右键播控菜单。

using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;

namespace CodaOmni.Windows.Services;

public sealed class SystemTrayService : IDisposable
{
    private const int WmUserCallback = 0x8000 + 0x42;
    private const int WmLButtonUp = 0x0202;
    private const int WmLButtonDblClk = 0x0203;
    private const int WmRButtonUp = 0x0205;
    private const int WmContextMenu = 0x007B;

    private const uint NimAdd = 0x00000000;
    private const uint NimModify = 0x00000001;
    private const uint NimDelete = 0x00000002;

    private const uint NifMessage = 0x00000001;
    private const uint NifIcon = 0x00000002;
    private const uint NifTip = 0x00000004;
    private const uint NifInfo = 0x00000010;
    private const uint NiifInfo = 0x00000001;

    private const uint MfString = 0x00000000;
    private const uint MfSeparator = 0x00000800;
    private const uint TpmRightButton = 0x0002;
    private const uint TpmReturnCmd = 0x0100;

    private const uint CmdRestore = 1001;
    private const uint CmdTogglePlay = 1002;
    private const uint CmdPrev = 1003;
    private const uint CmdNext = 1004;
    private const uint CmdExit = 1005;

    private HwndSource? _hwndSource;
    private nint _hwnd;
    private nint _hIcon;
    private bool _iconAdded;
    private bool _balloonShown;
    private bool _disposed;
    private string _tooltip = "Coda-Omni · 正在运行";
    private Func<bool>? _isPlayingProvider;

    public event EventHandler? RestoreRequested;
    public event EventHandler<(int ScreenX, int ScreenY)>? ContextMenuRequested;
    public event EventHandler? TogglePlayRequested;
    public event EventHandler? PrevTrackRequested;
    public event EventHandler? NextTrackRequested;
    public event EventHandler? ExitRequested;

    public bool IsAttached => _iconAdded && !_disposed;

    public void Attach(Window owner, Func<bool>? isPlayingProvider = null)
    {
        if (_disposed || _iconAdded) return;
        _isPlayingProvider = isPlayingProvider;
        var helper = new WindowInteropHelper(owner);
        _hwnd = helper.EnsureHandle();
        _hwndSource = HwndSource.FromHwnd(_hwnd);
        _hwndSource?.AddHook(WndProc);
        _hIcon = LoadAppSmallIcon();

        var data = CreateBaseNotifyData();
        data.uFlags = NifMessage | NifIcon | NifTip;
        data.szTip = Truncate(_tooltip, 127);
        _iconAdded = Shell_NotifyIconW(NimAdd, ref data);
    }

    public void UpdateTooltip(string text)
    {
        _tooltip = string.IsNullOrWhiteSpace(text) ? "Coda-Omni" : text.Trim();
        if (!_iconAdded || _disposed) return;
        var data = CreateBaseNotifyData();
        data.uFlags = NifTip;
        data.szTip = Truncate(_tooltip, 127);
        Shell_NotifyIconW(NimModify, ref data);
    }

    public void ShowMinimizedBalloonOnce()
    {
        if (!_iconAdded || _disposed || _balloonShown) return;
        _balloonShown = true;
        var data = CreateBaseNotifyData();
        data.uFlags = NifInfo;
        data.szInfoTitle = "Coda-Omni 已最小化到系统托盘";
        data.szInfo = "音乐将继续在后台运行，点击托盘图标即可随时还原主窗口。";
        data.dwInfoFlags = NiifInfo;
        Shell_NotifyIconW(NimModify, ref data);
    }

    private nint WndProc(nint hwnd, int msg, nint wParam, nint lParam, ref bool handled)
    {
        if (msg != WmUserCallback || _disposed) return nint.Zero;
        var mouseMsg = (int)(lParam.ToInt64() & 0xFFFF);
        switch (mouseMsg)
        {
            case WmLButtonUp:
            case WmLButtonDblClk:
                RestoreRequested?.Invoke(this, EventArgs.Empty);
                handled = true;
                break;
            case WmRButtonUp:
            case WmContextMenu:
                if (ContextMenuRequested is not null)
                {
                    GetCursorPos(out var pt);
                    ContextMenuRequested.Invoke(this, (pt.X, pt.Y));
                }
                else
                {
                    ShowNativeContextMenu();
                }
                handled = true;
                break;
        }
        return nint.Zero;
    }

    private void ShowNativeContextMenu()
    {
        var menu = CreatePopupMenu();
        if (menu == nint.Zero) return;
        try
        {
            var isPlaying = _isPlayingProvider?.Invoke() == true;
            AppendMenuW(menu, MfString, CmdRestore, "显示 Coda-Omni 主窗口");
            SetMenuDefaultItem(menu, CmdRestore, 0);
            AppendMenuW(menu, MfSeparator, 0, string.Empty);
            AppendMenuW(menu, MfString, CmdTogglePlay, isPlaying ? "暂停播放" : "继续播放");
            AppendMenuW(menu, MfString, CmdPrev, "上一首");
            AppendMenuW(menu, MfString, CmdNext, "下一首");
            AppendMenuW(menu, MfSeparator, 0, string.Empty);
            AppendMenuW(menu, MfString, CmdExit, "退出 Coda-Omni");

            GetCursorPos(out var pt);
            SetForegroundWindow(_hwnd);
            var cmd = TrackPopupMenuEx(menu, TpmRightButton | TpmReturnCmd, pt.X, pt.Y, _hwnd, nint.Zero);
            PostMessageW(_hwnd, 0, nint.Zero, nint.Zero);

            switch (cmd)
            {
                case CmdRestore:
                    RestoreRequested?.Invoke(this, EventArgs.Empty);
                    break;
                case CmdTogglePlay:
                    TogglePlayRequested?.Invoke(this, EventArgs.Empty);
                    break;
                case CmdPrev:
                    PrevTrackRequested?.Invoke(this, EventArgs.Empty);
                    break;
                case CmdNext:
                    NextTrackRequested?.Invoke(this, EventArgs.Empty);
                    break;
                case CmdExit:
                    ExitRequested?.Invoke(this, EventArgs.Empty);
                    break;
            }
        }
        finally
        {
            DestroyMenu(menu);
        }
    }

    private NotifyIconData CreateBaseNotifyData() => new()
    {
        cbSize = (uint)Marshal.SizeOf<NotifyIconData>(),
        hWnd = _hwnd,
        uID = 1,
        uCallbackMessage = WmUserCallback,
        hIcon = _hIcon,
        szTip = string.Empty,
        szInfo = string.Empty,
        szInfoTitle = string.Empty
    };

    private static nint LoadAppSmallIcon()
    {
        var exePath = Environment.ProcessPath;
        if (!string.IsNullOrWhiteSpace(exePath))
        {
            var smallIcons = new nint[1];
            if (ExtractIconExW(exePath, 0, null, smallIcons, 1) > 0 && smallIcons[0] != nint.Zero)
            {
                return smallIcons[0];
            }
        }
        return LoadIconW(nint.Zero, new nint(32512));
    }

    private static string Truncate(string value, int maxLen) =>
        value.Length <= maxLen ? value : value[..maxLen];

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        if (_iconAdded)
        {
            var data = CreateBaseNotifyData();
            Shell_NotifyIconW(NimDelete, ref data);
            _iconAdded = false;
        }
        if (_hwndSource is not null)
        {
            _hwndSource.RemoveHook(WndProc);
            _hwndSource = null;
        }
        if (_hIcon != nint.Zero)
        {
            DestroyIcon(_hIcon);
            _hIcon = nint.Zero;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativePoint
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct NotifyIconData
    {
        public uint cbSize;
        public nint hWnd;
        public uint uID;
        public uint uFlags;
        public uint uCallbackMessage;
        public nint hIcon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
        public string szTip;
        public uint dwState;
        public uint dwStateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)]
        public string szInfo;
        public uint uTimeoutOrVersion;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)]
        public string szInfoTitle;
        public uint dwInfoFlags;
        public Guid guidItem;
        public nint hBalloonIcon;
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool Shell_NotifyIconW(uint dwMessage, ref NotifyIconData lpData);

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern uint ExtractIconExW(string lpszFile, int nIconIndex, nint[]? phiconLarge, nint[]? phiconSmall, uint nIcons);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern nint LoadIconW(nint hInstance, nint lpIconName);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DestroyIcon(nint hIcon);

    [DllImport("user32.dll")]
    private static extern nint CreatePopupMenu();

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool AppendMenuW(nint hMenu, uint uFlags, nuint uIDNewItem, string lpNewItem);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetMenuDefaultItem(nint hMenu, uint uItem, uint fByPos);

    [DllImport("user32.dll")]
    private static extern uint TrackPopupMenuEx(nint hMenu, uint uFlags, int x, int y, nint hWnd, nint lptpm);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DestroyMenu(nint hMenu);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetCursorPos(out NativePoint lpPoint);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetForegroundWindow(nint hWnd);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool PostMessageW(nint hWnd, uint msg, nint wParam, nint lParam);
}
