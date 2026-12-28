// Web 端歌单 JSON 文件下载与文件名清洗工具。

export function buildPlaylistJsonFilename(rawTitle: string, fallback = 'coda-playlist'): string {
  const cleaned = rawTitle
    .trim()
    .replace(/[\\/:*?"<>|\u0000-\u001f]+/g, '_')
    .replace(/\s+/g, ' ')
    .slice(0, 64)
    .trim();
  return `${cleaned || fallback}.json`;
}

export function downloadPlaylistJsonFile(jsonText: string, filename: string): void {
  const blob = new Blob([jsonText], { type: 'application/json;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  URL.revokeObjectURL(url);
}
