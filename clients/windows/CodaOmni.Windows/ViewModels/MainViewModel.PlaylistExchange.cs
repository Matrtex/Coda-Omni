// Windows WPF 主视图模型歌单 JSON 交换扩展：支持单/全量导出与冲突合并导入。

using System.IO;
using System.Text;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    public Visibility IsLocalPlaylistHeaderVisibility =>
        ActivePlaylist is { IsCloud: false } ? Visibility.Visible : Visibility.Collapsed;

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
        _localPlaylists.Clear();
        _localPlaylists.AddRange(merged.Playlists);
        if (!SuppressSettingsSave) _library.SaveLocalPlaylists(_localPlaylists);
        RebuildUserPlaylists();
        StatusMessage = $"已导入歌单：新增 {merged.AddedPlaylists} 个、合并 {merged.MergedPlaylists} 个、新增 {merged.AddedSongs} 首曲目";
        return merged;
    }

    public PlaylistImportResult ImportLocalPlaylistsFromFile(string path)
    {
        var info = new FileInfo(path);
        if (!info.Exists) throw new FileNotFoundException("未找到所选歌单 JSON 文件", path);
        if (info.Length > PlaylistExchangeService.MaxBytes)
            throw new InvalidDataException("歌单 JSON 文件超过 16 MB 限制");
        var raw = File.ReadAllText(path, Encoding.UTF8);
        return ImportLocalPlaylistsJson(raw);
    }

    public void ExportLocalPlaylistsToFile(string path, UserPlaylistItem? singlePlaylist = null)
    {
        var json = singlePlaylist is not null
            ? ExportSingleLocalPlaylistJson(singlePlaylist)
            : ExportAllLocalPlaylistsJson();
        File.WriteAllText(path, json, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
        StatusMessage = singlePlaylist is not null
            ? $"已导出歌单「{singlePlaylist.Name}」JSON"
            : $"已导出全部 {_localPlaylists.Count} 个歌单 JSON";
    }
}
