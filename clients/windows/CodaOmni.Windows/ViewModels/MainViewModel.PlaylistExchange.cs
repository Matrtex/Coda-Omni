// Windows WPF 主视图模型歌单 JSON 交换扩展：支持严格 UTF-8 读取、原子落盘导出与先落盘后更新的冲突合并导入。

using System.IO;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    public Visibility IsLocalPlaylistHeaderVisibility =>
        ActivePlaylist is { IsCloud: false } ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasLocalPlaylistCoverVisibility =>
        ActivePlaylist is { IsCloud: false, CoverImage: not null } ? Visibility.Visible : Visibility.Collapsed;

    public string LocalPlaylistCoverButtonLabel =>
        ActivePlaylist is { IsCloud: false, CoverImage: not null } ? "更换封面" : "自选封面";

    public void SetLocalPlaylistCover(UserPlaylistItem playlist, PlaylistCoverImage? coverImage)
    {
        if (playlist.IsCloud) return;
        var cleanCover = coverImage is not null ? PlaylistCoverService.Validate(coverImage).Cover : null;
        var prev = playlist.CoverImage;
        playlist.CoverImage = cleanCover;
        try
        {
            if (!SuppressSettingsSave) _library.SaveLocalPlaylists(_localPlaylists);
        }
        catch
        {
            playlist.CoverImage = prev;
            throw;
        }
        RebuildUserPlaylists();
        NotifyLibraryViewChanged();
        StatusMessage = cleanCover is not null ? "已更新歌单封面（仅离线保存）" : "已移除自选封面，恢复默认封面";
    }

    public string ExportSingleLocalPlaylistJson(UserPlaylistItem playlist) =>
        PlaylistExchangeService.EncodeSingle(playlist);

    public string ExportAllLocalPlaylistsJson() =>
        PlaylistExchangeService.EncodeAll(_localPlaylists);

    public PlaylistImportResult ImportLocalPlaylistsJson(string rawJson)
    {
        var incoming = PlaylistExchangeService.Decode(rawJson);
        if (incoming.Count == 0)
        {
            StatusMessage = "文件中没有可导入的本地歌单";
            return new PlaylistImportResult(_localPlaylists.ToList(), 0, 0, 0);
        }
        var merged = PlaylistExchangeService.Merge(_localPlaylists, incoming);
        if (merged.AddedPlaylists == 0 && merged.MergedPlaylists == 0)
        {
            StatusMessage = "歌单内容已全部存在，没有新增项";
            return merged;
        }
        if (!SuppressSettingsSave)
        {
            _library.SaveLocalPlaylists(merged.Playlists);
        }
        _localPlaylists.Clear();
        _localPlaylists.AddRange(merged.Playlists);
        RebuildUserPlaylists();
        StatusMessage = $"已导入歌单：新增 {merged.AddedPlaylists} 个、合并 {merged.MergedPlaylists} 个、新增 {merged.AddedSongs} 首曲目";
        return merged;
    }

    public PlaylistImportResult ImportLocalPlaylistsFromFile(string path)
    {
        var raw = PlaylistSanitizeHelper.ReadAllTextStrictUtf8(path, PlaylistExchangeService.MaxBytes);
        return ImportLocalPlaylistsJson(raw);
    }

    public void ExportLocalPlaylistsToFile(string path, UserPlaylistItem? singlePlaylist = null)
    {
        var json = singlePlaylist is not null
            ? ExportSingleLocalPlaylistJson(singlePlaylist)
            : ExportAllLocalPlaylistsJson();
        PlaylistSanitizeHelper.WriteAllTextAtomic(path, json);
        StatusMessage = singlePlaylist is not null
            ? $"已导出歌单「{singlePlaylist.Name}」JSON"
            : $"已导出全部 {_localPlaylists.Count} 个歌单 JSON";
    }
}
