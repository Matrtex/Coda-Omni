// 账号确认与云端资料库同步分阶段提示，避免首屏误显示登录引导。

using System.Windows;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private bool _waitingForAccounts = true;
    private int _accountLoads;
    private int _librarySyncs;

    public bool IsRefreshingLibrary => _waitingForAccounts || _accountLoads + _librarySyncs > 0;
    public Visibility LibraryProgressVisibility => IsRefreshingLibrary ? Visibility.Visible : Visibility.Collapsed;
    public string LibraryProgressLabel => _librarySyncs > 0 ? "正在同步歌单和喜欢…" : "正在加载账号…";

    private void NotifyLibraryProgress()
    {
        OnPropertyChanged(nameof(IsRefreshingLibrary));
        OnPropertyChanged(nameof(LibraryProgressVisibility));
        OnPropertyChanged(nameof(LibraryProgressLabel));
        OnPropertyChanged(nameof(ShowPlaylistSyncHintVisibility));
        OnPropertyChanged(nameof(PlaylistEmptyVisibility));
        OnPropertyChanged(nameof(LikedInitialLoadingVisibility));
        OnPropertyChanged(nameof(CollectionLoadingVisibility));
        OnPropertyChanged(nameof(CollectionEmptyVisibility));
        OnPropertyChanged(nameof(AccountPillLabel));
    }

    private LibraryRefresh BeginLibraryRefresh()
    {
        _waitingForAccounts = false;
        _accountLoads++;
        NotifyLibraryProgress();
        return new LibraryRefresh(this);
    }

    // 账号刷新和手动同步可能重叠，先完成的操作不得提前收起进度提示。
    private sealed class LibraryRefresh(MainViewModel owner) : IDisposable
    {
        private bool _syncing;

        public void Syncing()
        {
            if (_syncing) return;
            _syncing = true;
            owner._accountLoads--;
            owner._librarySyncs++;
            owner.NotifyLibraryProgress();
        }

        public void Dispose()
        {
            if (_syncing) owner._librarySyncs--;
            else owner._accountLoads--;
            owner.NotifyLibraryProgress();
        }
    }
}
