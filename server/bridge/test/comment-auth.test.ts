// 验证在线发评的会话、参数及回执边界。
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createZipBuffer } from '../src/installer/zip.js';
import { createBridgeServer } from '../src/server.js';

test('在线发评仅向已登录的原音源提交一次，并保留回复目标', async () => {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-post-'));
  const bridge = await createBridgeServer({ port: 0, dataDir });
  const { port } = await bridge.start();
  const base = 'http://127.0.0.1:' + port;
  const url = base + '/api/tracks/writer/t%201/comments';
  const post = (body: unknown, endpoint = url) => fetch(endpoint, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body),
  });
  try {
    const manifest = {
      coda: 1, id: 'mock-comments', name: '测试评论', version: '1.0.0', main: 'index.js',
      sources: [
        { id: 'writer', name: '可写', requires: ['comments@1', 'auth@1'] },
        { id: 'reader', name: '只读', requires: ['comments@1'] },
      ],
    };
    const script = `
      module.exports.activate = coda => {
        let calls = 0;
        const getSongComments = () => ({ items: [], total: calls });
        coda.sources.register({ id: 'reader', capabilities: { 'comments@1': { getSongComments } } });
        coda.sources.register({ id: 'writer', capabilities: {
          'auth@1': { restoreSession() { return true; } },
          'comments@1': {
            getSongComments,
            postComment({trackId, content, replyToCommentId}) {
              if (content === '拒绝') return {ok:false};
              calls++;
              return {id:trackId + ':' + replyToCommentId, content, time:1, user:{nickname:'听友'}};
            }
          }
        }});
      };
    `;
    const zip = createZipBuffer([
      { name: 'plugin.json', data: JSON.stringify(manifest) },
      { name: 'index.js', data: script },
    ]);
    const install = await fetch(base + '/api/plugins/install-zip', { method: 'POST', body: new Uint8Array(zip) });
    assert.equal(install.status, 200, await install.text());
    const page = async () => (await (await fetch(url)).json()) as { canPostComment: boolean; total: number };
    assert.equal((await page()).canPostComment, true);
    const input = { content: ' 中文 ', replyToCommentId: 'r1', trackId: 'wrong' };
    assert.equal((await post(input, url.replace('writer', 'reader'))).status, 501);
    assert.equal((await post({ content: '  ' })).status, 400);
    assert.equal((await post({ ...input, replyToCommentId: 1 })).status, 400);
    assert.equal((await post(input)).status, 401);
    const raw = { capability: 'comments@1', method: 'postComment', args: [input] };
    assert.equal((await post(raw, base + '/api/sources/writer/invoke')).status, 403);
    assert.equal((await post({ cookie: 'mock' }, base + '/api/sources/writer/auth/cookie')).status, 200);
    assert.equal((await post({ content: '拒绝' })).status, 502);
    const posted = (await (await post(input)).json()) as { comment: { id: string; content: string } };
    assert.equal(posted.comment.id, 't 1:r1');
    assert.equal(posted.comment.content, '中文');
    assert.equal((await page()).total, 1);
    await post({}, base + '/api/sources/writer/auth/logout');
    assert.equal((await post(input)).status, 401);
  } finally {
    await bridge.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});
