// 本地 Bridge 插件桥接服务 CLI 启动入口。

import { createBridgeServer } from './server.js';

const port = Number(process.env.CODA_BRIDGE_PORT || 4318);
const host = process.env.CODA_BRIDGE_HOST || '127.0.0.1';
const dataDir = process.env.CODA_DATA_DIR || undefined;

const bridge = await createBridgeServer({ port, host, dataDir });
const info = await bridge.start();
console.log(`[Coda-Omni Bridge] 已启动：http://${info.host}:${info.port}`);
