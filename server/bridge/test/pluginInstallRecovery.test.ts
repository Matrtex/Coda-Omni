// Node 安装回滚与真实进程退出后的目录、注册表、宿主恢复回归。

import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createZipBuffer } from '../src/installer/zip.js';
import { PluginHostManager } from '../src/runtime/pluginHost.js';

function zip(version: string, fail = false): Buffer {
  const manifest = {
    coda: 1, id: 'resume', name: '恢复', version, main: 'main.js', permissions: [],
    sources: [{ id: 'resume', name: '恢复', requires: ['recommendations@1'] }],
  };
  return createZipBuffer([
    { name: 'plugin.json', data: Buffer.from(JSON.stringify(manifest)) },
    { name: 'main.js', data: Buffer.from(`module.exports.activate = coda => {
      coda.sources.register({ id: 'resume', capabilities: { 'recommendations@1': {} } });
      ${fail ? "throw new Error('bad activation')" : ''}
    };`) },
  ]);
}

function checkRestored(host: PluginHostManager, root: string): void {
  const record = host.listPlugins()[0]!;
  assert.equal(record.manifest.version, '1.0.0');
  assert.equal(record.active, true);
  assert.equal(host.listSources()[0]?.id, 'resume');
  assert.equal(JSON.parse(fs.readFileSync(path.join(root, 'plugins-registry.json'), 'utf8')).plugins[0].sha256, record.sha256);
  assert.equal(JSON.parse(fs.readFileSync(path.join(root, 'plugins/resume/plugin.json'), 'utf8')).version, '1.0.0');
  assert.deepEqual(fs.readdirSync(path.join(root, 'plugins')), ['resume']);
}

test('写入失败或激活失败立即恢复旧宿主，重启后仍一致', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-rollback-'));
  try {
    const host = new PluginHostManager(root);
    await host.installFromZip(zip('1.0.0'));
    const hooks = host as unknown as { saveRegistry(): void };
    const save = hooks.saveRegistry.bind(host);
    hooks.saveRegistry = () => { hooks.saveRegistry = save; throw new Error('disk full'); };
    await assert.rejects(host.installFromZip(zip('2.0.0')), /disk full/);
    checkRestored(host, root);
    await assert.rejects(host.installFromZip(zip('2.0.0', true)), /bad activation/);
    checkRestored(host, root);
    const restarted = new PluginHostManager(root);
    await restarted.initialize();
    checkRestored(restarted, root);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('子进程写表后直接退出，父进程恢复旧版本再启动', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-restart-'));
  try {
    await new PluginHostManager(root).installFromZip(zip('1.0.0'));
    const child = spawnSync(process.execPath, ['--input-type=module', '-e', `
      import { PluginHostManager } from '${new URL('../src/runtime/pluginHost.js', import.meta.url).href}';
      const host = new PluginHostManager(process.argv[1]);
      await host.initialize();
      const save = host.saveRegistry.bind(host);
      host.saveRegistry = () => { save(); process.exit(77); };
      await host.installFromZip(Buffer.from('${zip('2.0.0').toString('base64')}', 'base64'));
    `, root], { timeout: 15000, encoding: 'utf8' });
    assert.equal(child.status, 77, child.stderr);
    const host = new PluginHostManager(root);
    await host.initialize();
    checkRestored(host, root);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('提交和回滚均写盘失败时不重试镜像，隔离后可重启恢复', async (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-journal-'));
  try {
    const host = new PluginHostManager(root);
    await host.installFromZip(zip('1.0.0'));
    const next = zip('2.0.0');
    const download = t.mock.method(globalThis, 'fetch', async () => new Response(new Uint8Array(next)));
    const hooks = host as unknown as { saveRegistry(): void };
    hooks.saveRegistry = () => { throw new Error('disk full'); };
    await assert.rejects(host.installFromUrl(
      'https://raw.githubusercontent.com/test/fixtures/main/package.codaplugin',
      createHash('sha256').update(next).digest('hex'),
    ), /回滚失败/);
    assert.equal(download.mock.callCount(), 1);
    assert.equal(host.listSources().length, 0);
    await assert.rejects(host.installFromZip(next), /待恢复/);
    const restarted = new PluginHostManager(root);
    await restarted.initialize();
    checkRestored(restarted, root);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
