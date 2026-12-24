// 插件目录更新提示与安装前校验共用的版本比较。

export function isNewerSemver(remote: string, local: string): boolean {
  const parse = (v: string) =>
    v
      .trim()
      .replace(/^[vV]/, '')
      .split(/[-+]/)[0]!
      .split('.')
      .map((s) => Number.parseInt(s.trim(), 10) || 0);
  const r = parse(remote);
  const l = parse(local);
  const maxLen = Math.max(r.length, l.length);
  for (let i = 0; i < maxLen; i += 1) {
    const rv = r[i] ?? 0;
    const lv = l[i] ?? 0;
    if (rv !== lv) return rv > lv;
  }
  return false;
}
