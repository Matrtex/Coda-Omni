// Windows 原生无边框圆角窗口支持：兼容 Win10/Win11 的最大化工区裁剪、八方向无边框拖拽缩放与 DWM 属性适配。

using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;

namespace CodaOmni.Windows.Services;

public static class DwmGlassHelper
{
    private const int DwmwaUseImmersiveDarkMode = 20;
    private const int DwmwaWindowCornerPreference = 33;
    private const int WmGetMinMaxInfo = 0x0024;
    private const int WmNcHitTest = 0x0084;
    private const uint MonitorDefaultToNearest = 0x00000002;

    private const int HtLeft = 10;
    private const int HtRight = 11;
    private const int HtTop = 12;
    private const int HtTopLeft = 13;
    private const int HtTopRight = 14;
    private const int HtBottom = 15;
    private const int HtBottomLeft = 16;
    private const int HtBottomRight = 17;

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int attrValue, int attrSize);

    [DllImport("user32.dll")]
    private static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint dwFlags);

    [DllImport("user32.dll", CharSet = CharSet.Auto)]
    private static extern bool GetMonitorInfo(IntPtr hMonitor, ref MonitorInfo lpmi);

    [StructLayout(LayoutKind.Sequential)]
    private struct PointStruct
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MinMaxInfo
    {
        public PointStruct PtReserved;
        public PointStruct PtMaxSize;
        public PointStruct PtMaxPosition;
        public PointStruct PtMinTrackSize;
        public PointStruct PtMaxTrackSize;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct RectStruct
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Auto)]
    private struct MonitorInfo
    {
        public int CbSize;
        public RectStruct RcMonitor;
        public RectStruct RcWork;
        public uint DwFlags;
    }

    /// <summary>同步 DWM 深浅外观属性（用于系统任务栏预览与 Win11 辅助提示）。</summary>
    public static void ApplyNativeBackdrop(Window window, bool darkMode)
    {
        var handle = new WindowInteropHelper(window).Handle;
        if (handle == IntPtr.Zero) return;

        var darkVal = darkMode ? 1 : 0;
        _ = DwmSetWindowAttribute(handle, DwmwaUseImmersiveDarkMode, ref darkVal, sizeof(int));

        if (!window.AllowsTransparency)
        {
            var cornerVal = 2; // DWMWCP_ROUND（仅非透明窗口由 Win11 DWM 接管圆角）
            _ = DwmSetWindowAttribute(handle, DwmwaWindowCornerPreference, ref cornerVal, sizeof(int));
        }
    }

    /// <summary>挂载无边框圆角窗口消息钩子：防止最大化遮挡任务栏，并支持八方向平滑边缘缩放。</summary>
    public static void AttachFramelessWindowHook(Window window, Func<FrameworkElement?> getVisualFrame, double resizeGripDip = 7.0)
    {
        var handle = new WindowInteropHelper(window).Handle;
        if (handle == IntPtr.Zero) return;
        var source = HwndSource.FromHwnd(handle);
        if (source is null) return;

        source.AddHook((IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam, ref bool handled) =>
        {
            if (msg == WmGetMinMaxInfo)
            {
                HandleGetMinMaxInfo(hwnd, lParam, window);
                handled = true;
                return IntPtr.Zero;
            }

            if (msg == WmNcHitTest && window.WindowState == WindowState.Normal && window.ResizeMode != ResizeMode.NoResize)
            {
                var hit = HitTestResizeBorder(window, getVisualFrame(), lParam, resizeGripDip);
                if (hit != 0)
                {
                    handled = true;
                    return new IntPtr(hit);
                }
            }

            return IntPtr.Zero;
        });
    }

    private static void HandleGetMinMaxInfo(IntPtr hwnd, IntPtr lParam, Window window)
    {
        var mmi = Marshal.PtrToStructure<MinMaxInfo>(lParam);
        var monitor = MonitorFromWindow(hwnd, MonitorDefaultToNearest);
        if (monitor != IntPtr.Zero)
        {
            var info = new MonitorInfo { CbSize = Marshal.SizeOf<MonitorInfo>() };
            if (GetMonitorInfo(monitor, ref info))
            {
                var work = info.RcWork;
                var mon = info.RcMonitor;
                mmi.PtMaxPosition.X = Math.Abs(work.Left - mon.Left);
                mmi.PtMaxPosition.Y = Math.Abs(work.Top - mon.Top);
                mmi.PtMaxSize.X = Math.Abs(work.Right - work.Left);
                mmi.PtMaxSize.Y = Math.Abs(work.Bottom - work.Top);
            }
        }

        var dpi = VisualTreeHelper.GetDpi(window);
        if (window.MinWidth > 0)
        {
            mmi.PtMinTrackSize.X = (int)Math.Ceiling(window.MinWidth * dpi.DpiScaleX);
        }
        if (window.MinHeight > 0)
        {
            mmi.PtMinTrackSize.Y = (int)Math.Ceiling(window.MinHeight * dpi.DpiScaleY);
        }

        Marshal.StructureToPtr(mmi, lParam, true);
    }

    private static int HitTestResizeBorder(Window window, FrameworkElement? frame, IntPtr lParam, double gripDip)
    {
        if (frame is null || frame.ActualWidth <= 1 || frame.ActualHeight <= 1) return 0;

        var screenX = (short)(lParam.ToInt64() & 0xFFFF);
        var screenY = (short)((lParam.ToInt64() >> 16) & 0xFFFF);
        Point local;
        try
        {
            local = frame.PointFromScreen(new Point(screenX, screenY));
        }
        catch
        {
            return 0;
        }

        var w = frame.ActualWidth;
        var h = frame.ActualHeight;
        // 允许在可见圆角边框外扩 4px 至内缩 gripDip 范围内触发缩放
        const double outerSlack = 4.0;
        if (local.X < -outerSlack || local.Y < -outerSlack || local.X > w + outerSlack || local.Y > h + outerSlack)
        {
            return 0;
        }

        var left = local.X <= gripDip;
        var right = local.X >= w - gripDip;
        var top = local.Y <= gripDip;
        var bottom = local.Y >= h - gripDip;

        if (top && left) return HtTopLeft;
        if (top && right) return HtTopRight;
        if (bottom && left) return HtBottomLeft;
        if (bottom && right) return HtBottomRight;
        if (left) return HtLeft;
        if (right) return HtRight;
        if (top) return HtTop;
        if (bottom) return HtBottom;
        return 0;
    }
}
