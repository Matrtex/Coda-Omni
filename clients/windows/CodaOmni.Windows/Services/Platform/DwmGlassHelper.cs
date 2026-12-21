// Win11 原生 DWM 深色标题栏与 Mica/Acrylic 云母液态背景 Win32 P/Invoke 封装。

using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;

namespace CodaOmni.Windows.Services;

public static class DwmGlassHelper
{
    private const int DwmwaUseImmersiveDarkMode = 20;
    private const int DwmwaSystemBackdropType = 38;
    private const int DwmwaWindowCornerPreference = 33;

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int attrValue, int attrSize);

    /** 为 WPF 窗口开启 Win11 原生深浅标题栏、圆角与 Mica 云母材质（Win10 自动优雅降级）。 */
    public static void ApplyNativeBackdrop(Window window, bool darkMode)
    {
        var handle = new WindowInteropHelper(window).Handle;
        if (handle == IntPtr.Zero) return;

        var darkVal = darkMode ? 1 : 0;
        _ = DwmSetWindowAttribute(handle, DwmwaUseImmersiveDarkMode, ref darkVal, sizeof(int));

        var backdropVal = 3; // DWMSBT_TRANSIENTWINDOW (Win11 原生 Acrylic 液态亚克力折射材质)
        if (DwmSetWindowAttribute(handle, DwmwaSystemBackdropType, ref backdropVal, sizeof(int)) != 0)
        {
            backdropVal = 2; // 降级至 Mica 云母材质
            _ = DwmSetWindowAttribute(handle, DwmwaSystemBackdropType, ref backdropVal, sizeof(int));
        }

        var cornerVal = 2; // DWMWCP_ROUND
        _ = DwmSetWindowAttribute(handle, DwmwaWindowCornerPreference, ref cornerVal, sizeof(int));
    }
}
