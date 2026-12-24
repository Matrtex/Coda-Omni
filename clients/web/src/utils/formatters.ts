// Web 端评论数紧凑显示。

/** 将评论总数格式化为紧凑角标（999 / 999+ / 2.2万 / 10万+） */
export function formatCommentCountCompact(total?: number | null): string {
  if (!total || !Number.isFinite(total) || total <= 0) return '';
  if (total >= 100_000) return '10万+';
  if (total >= 10_000) {
    const val = Math.round((total / 10_000) * 10) / 10;
    return `${Number.isInteger(val) ? String(val) : val.toFixed(1)}万`;
  }
  if (total > 999) return '999+';
  return String(Math.floor(total));
}
