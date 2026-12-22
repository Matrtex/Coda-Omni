// Windows 第三方社区扩展首次确认液态玻璃弹窗后台逻辑：居中跟随主窗口、支持拖拽与 Enter/Esc 快捷键。

using System.Windows;
using System.Windows.Input;

namespace CodaOmni.Windows.Views;

public partial class CommunityDisclaimerDialog : Window
{
    public CommunityDisclaimerDialog()
    {
        InitializeComponent();
        PreviewKeyDown += OnDialogKeyDown;
    }

    private void OnHeaderMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton == MouseButton.Left)
        {
            try { DragMove(); } catch { }
        }
    }

    private void OnConfirmClick(object sender, RoutedEventArgs e)
    {
        DialogResult = true;
        Close();
    }

    private void OnCancelClick(object sender, RoutedEventArgs e)
    {
        DialogResult = false;
        Close();
    }

    private void OnDialogKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.A && (Keyboard.Modifiers & ModifierKeys.Control) == ModifierKeys.Control)
        {
            e.Handled = true;
            return;
        }
        if (e.Key == Key.Escape)
        {
            DialogResult = false;
            Close();
            e.Handled = true;
        }
        else if (e.Key == Key.Enter)
        {
            DialogResult = true;
            Close();
            e.Handled = true;
        }
    }
}
