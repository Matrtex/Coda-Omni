// 曲目评论读取与单次在线发表，写入只能使用当前来源的已登录会话。
import type http from 'node:http';
import type { URL } from 'node:url';
import type { PostCommentRequest, Song } from '@coda-omni/core';
import { readJson, sendJson } from '../http/requestUtils.js';
import type { PluginHostManager } from '../runtime/pluginHost.js';
import type { NodeAuthSessionStore } from './authRoutes.js';

async function handleCommentsResolve(
  pluginManager: PluginHostManager,
  song: Song,
  sort = 'hot',
  limit = 20,
  offset = 0
): Promise<{ items: Record<string, unknown>[]; total?: number; hasMore?: boolean }> {
  const rt = pluginManager.getSourceRuntime(song.sourceId);
  if (!rt) return { items: [], total: 0, hasMore: false };

  let page:
    | {
        items?: Record<string, unknown>[];
        comments?: Record<string, unknown>[];
        hotComments?: Record<string, unknown>[];
        total?: number;
        hasMore?: boolean;
      }
    | undefined;
  if (rt.capabilities['coda.comments@1']) {
    page = (await pluginManager.invokeCapability(song.sourceId, 'coda.comments@1', 'getComments', [
      song,
      sort,
      offset,
      limit,
    ])) as typeof page;
  } else if (rt.capabilities['comments@1']) {
    page = (await pluginManager.invokeCapability(song.sourceId, 'comments@1', 'getSongComments', [
      song,
      limit,
      offset,
    ])) as typeof page;
  } else {
    return { items: [], total: 0, hasMore: false };
  }

  return {
    items: page?.items ?? page?.comments ?? page?.hotComments ?? [],
    total: page?.total,
    hasMore: page?.hasMore,
  };
}

async function postComment(
  req: http.IncomingMessage,
  res: http.ServerResponse,
  manager: PluginHostManager,
  store: NodeAuthSessionStore,
  source: string,
  trackId: string
) {
  const fail = (status: number, code: string, error: string) => sendJson(res, status, { ok: false, code, error });
  const login = () => fail(401, 'login_required', '请先登录该平台账号后再发表评论');
  const unsupported = () => fail(501, 'comment_unsupported', '当前来源暂不支持发表评论');
  const failed = () => fail(502, 'comment_failed', '未确认发表结果，请刷新评论');
  if (req.headers['content-type']?.split(';')[0]?.trim().toLowerCase() !== 'application/json') {
    return fail(400, 'invalid_comment', '请提交 JSON 格式的评论');
  }
  const body = await readJson(req).catch(() => null);
  const content = typeof body?.content === 'string' ? body.content.trim() : '';
  const reply = body?.replyToCommentId;
  if (
    !source.trim() || !trackId.trim() || !content || [...content].length > 2000 ||
    (reply !== undefined && (typeof reply !== 'string' || !reply.trim() || [...reply.trim()].length > 256))
  ) {
    return fail(400, 'invalid_comment', '评论参数无效');
  }
  const capability = manager.commentWriter(source);
  if (!capability) return unsupported();
  const session = store.get(source);
  if (!session || !Object.keys(session.credentials).length) return login();
  const input: PostCommentRequest = { trackId, content };
  if (typeof reply === 'string') input.replyToCommentId = reply.trim();
  try {
    const item = (await manager.invokeCapability(source, capability, 'postComment', [input], 10000)) as Record<string, unknown>;
    if (store.get(source)?.credentials !== session.credentials) {
      return fail(409, 'account_changed', '账号已变化，请刷新评论');
    }
    if (item?.code === 'login_required' || item?.reason === 'login_required') return login();
    if (item?.supported === false || item?.code === 'comment_unsupported') return unsupported();
    if (
      item?.ok === false || item?.error != null || typeof item?.id !== 'string' || !item.id.trim() ||
      typeof item.content !== 'string' || !item.content.trim()
    ) return failed();
    sendJson(res, 200, { ok: true, comment: item });
  } catch (e) {
    if ((e as { code?: string })?.code === 'login_required') return login();
    failed();
  }
}

export async function tryCommentRoutes(
  method: string,
  url: URL,
  req: http.IncomingMessage,
  res: http.ServerResponse,
  manager: PluginHostManager,
  store: NodeAuthSessionStore
): Promise<boolean> {
  const match = /^\/api\/tracks\/([^/]+)\/([^/]+)\/comments$/.exec(url.pathname);
  let body: { song: Song; sort?: string; limit?: number; offset?: number; countOnly?: boolean };
  if (match && (method === 'GET' || method === 'POST')) {
    let sourceId: string;
    let id: string;
    try {
      sourceId = decodeURIComponent(match[1]!);
      id = decodeURIComponent(match[2]!);
    } catch {
      sendJson(res, 400, { ok: false, code: 'invalid_comment', error: '评论路径无效' });
      return true;
    }
    if (method === 'POST') {
      await postComment(req, res, manager, store, sourceId, id);
      return true;
    }
    const q = url.searchParams;
    body = {
      song: { sourceId, id, title: q.get('title') ?? '', artists: [{ name: q.get('artist') ?? '' }] } as Song,
      sort: q.get('sort') ?? 'hot',
      limit: Number(q.get('limit') ?? 20),
      offset: Number(q.get('offset') ?? 0),
      countOnly: ['true', '1'].includes(q.get('countOnly') ?? ''),
    };
  } else if (method === 'POST' && url.pathname === '/api/comments') {
    body = await readJson<typeof body>(req);
  } else return false;
  const { song, sort, countOnly = false } = body;
  const rt = manager.getSourceRuntime(song.sourceId);
  const supported = Boolean(rt?.capabilities['coda.comments@1'] || rt?.capabilities['comments@1']);
  const page = await handleCommentsResolve(manager, song, sort, countOnly ? 1 : body.limit, countOnly ? 0 : body.offset);
  sendJson(res, 200, {
    ...page, sourceId: song.sourceId, trackId: song.id, supported, countOnly,
    canPostComment: Boolean(manager.commentWriter(song.sourceId)),
    items: countOnly ? [] : page.items,
  });
  return true;
}
