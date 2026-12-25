// Windows 通用分页结果模型：统一承载喜欢的音乐、歌单、专辑与歌手歌曲/专辑的增量分页载荷。

namespace CodaOmni.Windows.Models;

public sealed record PagedSongsPayload(
    List<SongItem> Items,
    int Total,
    int NextOffset,
    bool HasMore,
    string SourceId = "");

public sealed record PagedAlbumsPayload(
    List<AlbumItem> Items,
    int Total,
    int NextOffset,
    bool HasMore,
    string SourceId = "");
