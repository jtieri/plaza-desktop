import { afterEach, describe, expect, it } from 'vitest';
import axios, { AxiosError } from 'axios';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { bridgeAdapter, toBody, toQuery } from '@desktop/bridge/api.ts';

type Handler = (request: Record<string, unknown>) => unknown;

function mockBridge(handler: Handler): Record<string, unknown>[] {
  const seen: Record<string, unknown>[] = [];
  mockIPC((command, payload) => {
    expect(command).toBe('api_request');
    const request = (payload as { request: Record<string, unknown> }).request;
    seen.push(request);
    return handler(request);
  });
  return seen;
}

// The same shape upstream's API module builds, with our adapter in place
const client = axios.create({ baseURL: 'https://api.plaza.one', adapter: bridgeAdapter });

afterEach(() => clearMocks());

describe('toQuery', () => {
  it('stringifies values and drops empty ones', () => {
    expect(toQuery({ page: 2, q: 'a b', on: true, none: null, missing: undefined })).toEqual([
      ['page', '2'],
      ['q', 'a b'],
      ['on', 'true'],
    ]);
  });

  it('expands arrays the way axios does', () => {
    expect(toQuery({ ids: [1, 2] })).toEqual([
      ['ids[]', '1'],
      ['ids[]', '2'],
    ]);
  });

  it('tolerates a missing params object', () => {
    expect(toQuery(undefined)).toEqual([]);
    expect(toQuery(null)).toEqual([]);
    expect(toQuery('page=2')).toEqual([]);
  });
});

describe('toBody', () => {
  it('parses the JSON axios serialized', () => {
    expect(toBody('{"song_id":"abc"}')).toEqual({ song_id: 'abc' });
  });

  it('maps an absent body to null', () => {
    expect(toBody(undefined)).toBeNull();
    expect(toBody(null)).toBeNull();
    expect(toBody('')).toBeNull();
  });

  it('passes through what it cannot parse', () => {
    expect(toBody('not json')).toBe('not json');
    expect(toBody({ already: 'an object' })).toEqual({ already: 'an object' });
  });
});

describe('bridgeAdapter', () => {
  it('describes the request to the native side', async () => {
    const seen = mockBridge(() => ({ status: 200, body: { data: [] } }));

    const response = await client.get('v2/history', { params: { page: 3 } });

    expect(seen).toEqual([{ method: 'GET', path: 'v2/history', query: [['page', '3']], body: null }]);
    expect(response.status).toBe(200);
    expect(response.data).toEqual({ data: [] });
  });

  it('sends the body as JSON, not as the string axios made of it', async () => {
    const seen = mockBridge(() => ({ status: 201, body: null }));

    await client.post('/v2/users/me/favorites', { song_id: 'abc' });

    expect(seen[0]).toMatchObject({
      method: 'POST',
      path: '/v2/users/me/favorites',
      body: { song_id: 'abc' },
    });
  });

  it('sends a delete body, which upstream uses for bulk removal', async () => {
    const seen = mockBridge(() => ({ status: 200, body: null }));

    await client.delete('v2/users/me/favorites', { data: { ids: [1, 2] } });

    expect(seen[0]).toMatchObject({ method: 'DELETE', body: { ids: [1, 2] } });
  });

  it('rejects error statuses with the response attached', async () => {
    mockBridge(() => ({ status: 422, body: { key: 'errors.fields.password_required' } }));

    const error = await client.post('v2/auth/token', {}).catch(e => e);

    expect(error).toBeInstanceOf(AxiosError);
    expect(error.code).toBe(AxiosError.ERR_BAD_REQUEST);
    expect(error.response.status).toBe(422);
    expect(error.response.data).toEqual({ key: 'errors.fields.password_required' });
  });

  it('marks server failures as bad responses', async () => {
    mockBridge(() => ({ status: 500, body: null }));

    const error = await client.get('v2/news').catch(e => e);

    expect(error.code).toBe(AxiosError.ERR_BAD_RESPONSE);
    expect(error.response.status).toBe(500);
  });

  it('turns a bridge failure into a network error with no response', async () => {
    mockBridge(() => {
      throw { kind: 'network', message: 'connection refused' };
    });

    const error = await client.get('v2/news').catch(e => e);

    expect(error).toBeInstanceOf(AxiosError);
    expect(error.code).toBe(AxiosError.ERR_NETWORK);
    expect(error.message).toBe('connection refused');
    expect(error.response).toBeUndefined();
  });

  it('reports timeouts as timeouts', async () => {
    mockBridge(() => {
      throw { kind: 'timeout' };
    });

    const error = await client.get('v2/news').catch(e => e);

    expect(error.code).toBe(AxiosError.ETIMEDOUT);
  });

  it('refuses methods the bridge does not speak without calling it', async () => {
    const seen = mockBridge(() => ({ status: 200, body: null }));

    const error = await client.patch('v2/users/me', {}).catch(e => e);

    expect(error).toBeInstanceOf(AxiosError);
    expect(seen).toEqual([]);
  });
});
