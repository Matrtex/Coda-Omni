// Web 端插件目录错误脱敏映射工具：屏蔽内网地址与底层堆栈，统一输出可操作的恢复引导。

export interface BootstrapErrorLike {
  discoveryMode?: 'community' | 'custom';
  repoUrl?: string | null;
  error?: string;
  errorCode?: string;
}

const LOCAL_OR_PRIVATE_HINT_RE =
  /SSRF|内网|本地|localhost|127\.\d+\.\d+\.\d+|10\.\d+\.\d+\.\d+|192\.168\.\d+\.\d+|169\.254\.\d+\.\d+|::1/i;

/** 对目录加载错误进行脱敏映射，绝不向界面直接透出内网地址或底层异常信息。 */
export function formatBootstrapError(payload: BootstrapErrorLike | null): string | null {
  if (!payload?.error) return null;
  if (
    payload.errorCode === 'local_repo_blocked' ||
    LOCAL_OR_PRIVATE_HINT_RE.test(payload.error) ||
    (payload.repoUrl ? LOCAL_OR_PRIVATE_HINT_RE.test(payload.repoUrl) : false)
  ) {
    return '当前插件源指向本地或内网地址并被安全规则拦截，请点击下方「恢复默认社区源」恢复自动发现。';
  }
  if (payload.discoveryMode === 'custom' || payload.errorCode === 'custom_repo_failed') {
    return '当前自定义插件源暂不可用，请检查网络或点击下方「恢复默认社区源」恢复自动发现。';
  }
  return '暂未拉取到社区扩展目录，请检查网络或代理设置后点击右上角「刷新目录」。';
}
