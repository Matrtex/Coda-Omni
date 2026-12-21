// Windows 正在播放与沉浸歌词页后台逻辑：处理播控、进度拖动、歌词偏移与双击歌词跳转。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class NowPlayingPageView : UserControl
{
    private MainViewModel? Vm => DataContext as MainViewModel;

    public NowPlayingPageView()
    {
        InitializeComponent();
    }

    private void OnTogglePlayClick(object sender, RoutedEventArgs e) => Vm?.TogglePlayPause();
    private async void OnPrevClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayPreviousAsync(); }
    private async void OnNextClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayNextAsync(true); }
    private void OnLikeClick(object sender, RoutedEventArgs e) => Vm?.ToggleLikeCurrent();
    private void OnCycleLoopClick(object sender, RoutedEventArgs e) => Vm?.CycleLoopMode();
    private void OnCycleSleepClick(object sender, RoutedEventArgs e) => Vm?.CycleSleepTimer();
    private void OnLyricOffsetMinus(object sender, RoutedEventArgs e) => Vm?.AdjustLyricOffset(-500);
    private void OnLyricOffsetPlus(object sender, RoutedEventArgs e) => Vm?.AdjustLyricOffset(500);

    private void OnProgressSeekCompleted(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is Slider slider)
        {
            Vm.SeekToMs((long)(slider.Value * 1000.0));
        }
    }

    private void OnLyricLineDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is ListBox { SelectedItem: LyricLineItem line })
        {
            Vm.SeekToMs(line.StartMs);
        }
    }
}
