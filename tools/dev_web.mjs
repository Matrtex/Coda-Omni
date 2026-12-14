// 一键并行启动本地 Bridge 插件桥接服务与原生 Web 前端开发服务器。

import { spawn } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const npmCmd = process.platform === 'win32' ? 'npm.cmd' : 'npm';

console.log('[Coda-Omni] 正在启动本地插件桥接服务（4318）与 Web 端（5173）...');

const bridge = spawn(npmCmd, ['--workspace=@coda-omni/bridge', 'run', 'dev'], {
  cwd: root,
  stdio: 'inherit',
  shell: process.platform === 'win32',
});

const web = spawn(npmCmd, ['--workspace=@coda-omni/web', 'run', 'dev'], {
  cwd: root,
  stdio: 'inherit',
  shell: process.platform === 'win32',
});

function shutdown() {
  bridge.kill();
  web.kill();
  process.exit(0);
}

process.on('SIGINT', shutdown);
process.on('SIGTERM', shutdown);
