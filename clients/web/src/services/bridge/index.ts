// Bridge API 聚合导出入口：组合引导、插件、媒体与账号子模块。

import { authApi } from './auth';
import { bootstrapApi } from './bootstrap';
import { type BridgeHealth, requestJson } from './http';
import { mediaApi } from './media';
import { pluginsApi } from './plugins';

export * from './auth';
export * from './bootstrap';
export * from './http';
export * from './media';
export * from './plugins';

export const bridgeApi = {
  getHealth: () => requestJson<BridgeHealth>('/api/health'),
  ...bootstrapApi,
  ...pluginsApi,
  ...mediaApi,
  ...authApi,
};
