// Windows 端「我的歌单」平台与分类分组数据模型：供侧边栏折叠分组与全屏「我的歌单」大屏共享。

using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Windows;

namespace CodaOmni.Windows.Models;

public sealed class PlaylistGroupItem : INotifyPropertyChanged
{
    private bool _isExpanded = true;

    public event PropertyChangedEventHandler? PropertyChanged;

    public string GroupKey { get; init; } = string.Empty;
    public string SourceId { get; init; } = "local";
    public string? IconUrl { get; init; }
    public string PlatformTitle { get; init; } = string.Empty;
    public string CategoryTitle { get; init; } = string.Empty;
    public string DisplayTitle { get; init; } = string.Empty;
    public int SortOrder { get; init; }
    public ObservableCollection<UserPlaylistItem> Playlists { get; } = new();

    public int Count => Playlists.Count;
    public string CountLabel => Playlists.Count.ToString();
    public string FullCountLabel => $"{Playlists.Count} 个歌单";

    public bool IsExpanded
    {
        get => _isExpanded;
        set
        {
            if (_isExpanded == value) return;
            _isExpanded = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IsExpanded)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(ItemsVisibility)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(ChevronGlyph)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(ChevronAngle)));
        }
    }

    public Visibility ItemsVisibility => _isExpanded ? Visibility.Visible : Visibility.Collapsed;
    public string ChevronGlyph => _isExpanded ? "▾" : "▸";
    public double ChevronAngle => _isExpanded ? 90.0 : 0.0;

    public Visibility HasPlatformLogoVisibility =>
        !string.IsNullOrWhiteSpace(IconUrl) ? Visibility.Visible : Visibility.Collapsed;

    public Visibility LocalIconVisibility =>
        string.IsNullOrWhiteSpace(IconUrl) ? Visibility.Visible : Visibility.Collapsed;
}

public sealed class PlaylistGroupFilterChip : INotifyPropertyChanged
{
    private bool _isSelected;

    public event PropertyChangedEventHandler? PropertyChanged;

    public string GroupKey { get; init; } = "all";
    public string Label { get; init; } = "全部";
    public int Count { get; init; }

    public string PillText => $"{Label} ({Count})";

    public bool IsSelected
    {
        get => _isSelected;
        set
        {
            if (_isSelected == value) return;
            _isSelected = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IsSelected)));
        }
    }
}
