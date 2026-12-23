// 搜索中心「类别浏览」黑胶唱片封套视觉卡墙后台逻辑：将点击类别转发至搜索中心执行检索。

using System.Windows;
using System.Windows.Controls;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Views.Pages;

public partial class SearchCategoryGrid : UserControl
{
    public event EventHandler<SearchCategoryItem>? CategoryClicked;

    public SearchCategoryGrid()
    {
        InitializeComponent();
    }

    private void OnCategoryCardClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: SearchCategoryItem item })
        {
            CategoryClicked?.Invoke(this, item);
        }
    }
}
