// 在后台分批恢复、导入和搜索本地曲目，保留可供旧安装恢复的路径与原有歌曲标识。

using System.IO;
using System.Runtime.CompilerServices;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class LocalTrackIndex
{
    private const int BatchSize = 256;
    private readonly string _database;
    private readonly string _manifest;
    private readonly string _pending;
    private readonly SemaphoreSlim _writer = new(1, 1);
    private readonly Dictionary<string, SongItem> _fallback = new(StringComparer.OrdinalIgnoreCase);
    private volatile bool _managedOnly;

    private sealed record Entry(string Path, string? Id = null);

    internal LocalTrackIndex(string root)
    {
        _database = Path.Combine(root, "library.sqlite3");
        _manifest = Path.Combine(root, "library.paths.jsonl");
        _pending = Path.Combine(root, "library.pending.jsonl");
    }

    public bool IsUsingFallback => _managedOnly;

    public IAsyncEnumerable<LocalTrackBatch> LoadAsync(IEnumerable<SongItem>? legacy = null) =>
        RunBatches(Load(legacy ?? []));

    public IAsyncEnumerable<LocalTrackBatch> RefreshAsync() =>
        RunBatches(ReadPages("refresh"));

    public IAsyncEnumerable<LocalTrackBatch> ImportAsync(IEnumerable<string> paths) =>
        RunBatches(Import(Expand(paths).Select(path => new Entry(path))));

    public Task<List<SongItem>> SearchAsync(string keyword, CancellationToken token = default) =>
        Task.Run(() =>
        {
            var query = keyword.Trim();
            if (query.Length == 0) return new List<SongItem>();
            if (!_managedOnly)
            {
                if (!File.Exists(_database)) return new List<SongItem>();
                var result = NativeLibraryIndex.Call(new { db = _database, op = "search", query });
                if (result is not null) return result.Tracks;
            }
            lock (_fallback) return SearchSnapshot(_fallback.Values, query);
        }, token);

    internal static List<SongItem> SearchSnapshot(IEnumerable<SongItem> tracks, string query) =>
        tracks.Where(song =>
            song.Title.Contains(query, StringComparison.OrdinalIgnoreCase) ||
            song.ArtistText.Contains(query, StringComparison.OrdinalIgnoreCase) ||
            song.AlbumName.Contains(query, StringComparison.OrdinalIgnoreCase)).Take(200).ToList();

    private async IAsyncEnumerable<LocalTrackBatch> RunBatches(
        IEnumerable<LocalTrackBatch> batches, [EnumeratorCancellation] CancellationToken token = default)
    {
        // 每次只预取一个批次，枚举目录和跨语言 JSON 转换均在工作线程完成。
        using var iterator = batches.GetEnumerator();
        while (true)
        {
            await _writer.WaitAsync(token).ConfigureAwait(false);
            try
            {
                if (!await Task.Run(iterator.MoveNext, token).ConfigureAwait(false)) yield break;
            }
            finally
            {
                _writer.Release();
            }
            yield return iterator.Current;
        }
    }

    private IEnumerable<LocalTrackBatch> ReadPages(string op)
    {
        long? cursor = null;
        do
        {
            if (_managedOnly) yield break;
            LocalTrackBatch? page;
            try
            {
                page = NativeLibraryIndex.Call(new { db = _database, op, cursor });
            }
            catch (InvalidDataException) when (op == "page" && !cursor.HasValue)
            {
                // 保留无法打开的数据库，改由清单恢复，避免重建时覆盖更高版本的索引。
                page = null;
            }
            if (page is null)
            {
                _managedOnly = true;
                yield break;
            }
            cursor = page.Cursor;
            yield return page;
        }
        while (cursor.HasValue);
    }

    private IEnumerable<LocalTrackBatch> Load(IEnumerable<SongItem> legacy)
    {
        var hasTracks = false;
        foreach (var page in ReadPages("page"))
        {
            hasTracks |= page.Tracks.Count > 0;
            yield return page;
        }

        // 正常启动只读 SQLite。DLL 缺失或索引被移除时，按路径清单恢复原有 ID。
        if (!hasTracks)
        {
            foreach (var batch in Import(ReadEntries(_manifest), restoring: true)) yield return batch;
        }
        if (File.Exists(_pending))
        {
            var skipped = 0;
            foreach (var batch in Import(ReadEntries(_pending), restoring: _managedOnly))
            {
                skipped += batch.Skipped;
                yield return batch;
            }
            if (!_managedOnly && skipped == 0) File.Delete(_pending);
        }

        // 旧版仅在收藏、歌单与历史中保存本地歌曲。迁移时不自动访问同步数据中的网络路径。
        if (!hasTracks)
        {
            var candidates = legacy.Where(s => s.SourceId == "local" && s.Id.StartsWith("win-", StringComparison.Ordinal)
                    && s.LocalPath is { Length: > 2 } path && path[1] == ':' && Path.IsPathFullyQualified(path)
                    && LocalLibraryService.IsAudioPath(path))
                .DistinctBy(s => s.LocalPath, StringComparer.OrdinalIgnoreCase)
                .Select(s => new Entry(s.LocalPath!, s.Id));
            foreach (var batch in Import(candidates)) yield return batch;
        }
    }

    private IEnumerable<LocalTrackBatch> Import(IEnumerable<Entry> entries, bool restoring = false)
    {
        foreach (var files in entries.Chunk(BatchSize))
        {
            var batch = _managedOnly ? null : NativeLibraryIndex.Call(new { db = _database, op = "import", files });
            if (batch is null)
            {
                _managedOnly = true;
                batch = ImportManaged(files);
            }
            if (!restoring && batch.NewItems.Length > 0)
            {
                var path = _managedOnly ? _pending : _manifest;
                var additions = batch.NewItems.Select(index => batch.Tracks[index]);
                File.AppendAllLines(path, additions.Select(s => JsonSerializer.Serialize(new Entry(s.LocalPath!, s.Id))));
            }
            yield return batch;
        }
    }

    private LocalTrackBatch ImportManaged(Entry[] files)
    {
        var added = new List<SongItem>();
        var unchanged = 0;
        foreach (var file in files)
        {
            var track = LocalLibraryService.ImportAudioFile(file.Path, file.Id);
            if (track is null) continue;
            lock (_fallback)
            {
                if (_fallback.TryAdd(file.Path, track)) added.Add(track);
                else unchanged++;
            }
        }
        return new LocalTrackBatch
        {
            Tracks = added,
            NewItems = Enumerable.Range(0, added.Count).ToArray(),
            Unchanged = unchanged,
            Skipped = files.Length - added.Count - unchanged
        };
    }

    private static IEnumerable<Entry> ReadEntries(string file)
    {
        if (!File.Exists(file)) yield break;
        foreach (var line in File.ReadLines(file))
        {
            Entry? entry;
            try
            {
                entry = JsonSerializer.Deserialize<Entry>(line);
            }
            catch (JsonException)
            {
                // 文件写入期间若异常退出，忽略不完整的记录。
                continue;
            }
            if (entry?.Path is { Length: > 0 } && Path.IsPathFullyQualified(entry.Path)) yield return entry;
        }
    }

    private static IEnumerable<string> Expand(IEnumerable<string> paths)
    {
        var options = new EnumerationOptions
        {
            RecurseSubdirectories = true,
            IgnoreInaccessible = true,
            AttributesToSkip = FileAttributes.ReparsePoint | FileAttributes.System,
        };
        foreach (var path in paths)
        {
            if (string.IsNullOrWhiteSpace(path)) continue;
            var full = Path.GetFullPath(path);
            if (Directory.Exists(full))
            {
                foreach (var child in Directory.EnumerateFiles(full, "*", options))
                {
                    if (LocalLibraryService.IsAudioPath(child)) yield return child;
                }
            }
            else if (LocalLibraryService.IsAudioPath(full))
            {
                yield return full;
            }
        }
    }
}
