// Node 插件安装预写记录。每次只恢复当前插件，保留其他插件和订阅的并发变更。

import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import type { PluginEnableMode } from '@coda-omni/core';

export interface PluginMetadataFile {
  plugins: Array<{
    id: string;
    mode: PluginEnableMode;
    installedAt: number;
    sha256: string;
    directory: string;
    isDevFolder?: boolean;
  }>;
  repos: string[];
}

export function writeAtomic(file: string, value: unknown): void {
  const temp = file + '.' + crypto.randomUUID() + '.tmp';
  try {
    fs.writeFileSync(temp, JSON.stringify(value, null, 2), { flag: 'wx', flush: true });
    fs.renameSync(temp, file);
  } finally {
    fs.rmSync(temp, { force: true });
  }
}

interface Intent {
  id: string;
  previous?: PluginMetadataFile['plugins'][number];
  hadOld: boolean;
  nonce: string;
}

export class PluginInstallJournal {
  private readonly marker: string;
  private readonly backup: string;
  private readonly target: string;

  constructor(root: string, private id: string) {
    if (!/^[a-z0-9-]+$/.test(id)) throw new Error('安装记录标识非法');
    this.marker = path.join(root, '.install-' + id + '.json');
    this.target = path.join(root, id);
    this.backup = path.join(root, '.backup-' + id);
  }

  static pending(root: string): PluginInstallJournal[] {
    return fs.readdirSync(root).flatMap((name) => {
      const match = /^\.install-([a-z0-9-]+)\.json$/.exec(name);
      return match ? [new PluginInstallJournal(root, match[1]!)] : [];
    });
  }

  exists(): boolean { return fs.existsSync(this.marker); }

  swap(staging: string, previous?: Intent['previous']): void {
    if (this.exists()) throw new Error('插件尚待恢复');
    const hadOld = fs.existsSync(this.target);
    const nonce = crypto.randomUUID();
    writeAtomic(this.marker, { id: this.id, previous, hadOld, nonce });
    if (hadOld) fs.renameSync(this.target, this.backup + '-' + nonce);
    fs.renameSync(staging, this.target);
  }

  private read(): Intent {
    const data = JSON.parse(fs.readFileSync(this.marker, 'utf8')) as Intent;
    if (data.id !== this.id || (data.previous && data.previous.id !== this.id) ||
        typeof data.hadOld !== 'boolean' || !/^[a-f0-9-]{36}$/.test(data.nonce)) {
      throw new Error('安装恢复记录损坏');
    }
    return data;
  }

  restore(meta: PluginMetadataFile): void {
    const { id, previous, hadOld, nonce } = this.read();
    const backup = this.backup + '-' + nonce;
    if (!hadOld || fs.existsSync(backup)) {
      fs.rmSync(this.target, { recursive: true, force: true });
      if (hadOld) fs.renameSync(backup, this.target);
    } else if (!fs.existsSync(this.target)) {
      throw new Error('旧插件目录待恢复');
    }
    meta.plugins = meta.plugins.filter((p) => p.id !== id);
    if (previous) meta.plugins.push(previous);
  }

  finish(): void {
    const backup = this.backup + '-' + this.read().nonce;
    fs.unlinkSync(this.marker);
    // 删除意图是提交点。已提交后的孤立备份不再影响安装结果。
    try { fs.rmSync(backup, { recursive: true, force: true }); } catch { /* 文件仍被占用 */ }
  }
}
