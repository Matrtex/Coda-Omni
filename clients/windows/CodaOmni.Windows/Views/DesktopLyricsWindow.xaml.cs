// Windows 原生置顶透明桌面悬浮歌词窗口交互代码。

using System.Windows;
using System.Windows.Input;

namespace CodaOmni.Windows.Views;

public partial class DesktopLyricsWindow : Window
{
    public DesktopLyricsWindow()
    {
        InitializeComponent();
        var area = SystemParameters.WorkArea;
        Left = (area.Width - Width) / 2;
        Top = area.Height - Height - 42;
    }

    private void OnDragMove(object sender, MouseButtonEventArgs e)
    {
        if (e.LeftButton == MouseButtonState.Pressed) DragMove();
    }
}
