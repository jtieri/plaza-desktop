import { AxiosError, type AxiosAdapter, type AxiosResponse } from 'axios';
import { invoke } from '@tauri-apps/api/core';

// Mirrors `ApiRequest`, `ApiResponse` and `BridgeError` in src-tauri/src/api.rs

type BridgeMethod = 'GET' | 'POST' | 'PUT' | 'DELETE';

interface BridgeRequest {
  method: BridgeMethod;
  path: string;
  query: [string, string][];
  body: unknown;
}

interface BridgeResponse {
  status: number;
  body: unknown;
}

interface BridgeError {
  kind: 'invalid_path' | 'timeout' | 'network';
  message?: string;
}

const METHODS: readonly string[] = ['GET', 'POST', 'PUT', 'DELETE'];

function isBridgeError(value: unknown): value is BridgeError {
  return typeof value === 'object' && value !== null && 'kind' in value;
}

/**
 * Flattens axios `params` into the pairs the native side expects.
 * Empty values are dropped, the way axios drops them when it builds a query string
 */
export function toQuery(params: unknown): [string, string][] {
  if (typeof params !== 'object' || params === null) {
    return [];
  }

  const query: [string, string][] = [];
  for (const [key, value] of Object.entries(params)) {
    if (value === null || value === undefined) {
      continue;
    }
    if (Array.isArray(value)) {
      for (const item of value) {
        query.push([`${key}[]`, String(item)]);
      }
    } else {
      query.push([key, String(value)]);
    }
  }
  return query;
}

/**
 * Recovers the JSON body. By the time an adapter runs, axios has already serialized
 * plain objects to a string
 */
export function toBody(data: unknown): unknown {
  if (data === undefined || data === null || data === '') {
    return null;
  }
  if (typeof data !== 'string') {
    return data;
  }
  try {
    return JSON.parse(data);
  } catch {
    return data;
  }
}

/**
 * Axios adapter that performs requests through the native API bridge instead of
 * the webview's network stack, which the API's CORS policy shuts out.
 * Statuses and bodies come back untouched, so upstream's error handling works as is
 */
export const bridgeAdapter: AxiosAdapter = async config => {
  const method = (config.method ?? 'get').toUpperCase();
  if (!METHODS.includes(method)) {
    throw new AxiosError(`Unsupported method ${method}`, AxiosError.ERR_BAD_REQUEST, config);
  }

  const request: BridgeRequest = {
    method: method as BridgeMethod,
    path: config.url ?? '',
    query: toQuery(config.params),
    body: toBody(config.data),
  };

  let result: BridgeResponse;
  try {
    result = await invoke<BridgeResponse>('api_request', { request });
  } catch (e) {
    const timedOut = isBridgeError(e) && e.kind === 'timeout';
    const invalid = isBridgeError(e) && e.kind === 'invalid_path';
    const message = isBridgeError(e) ? (e.message ?? e.kind) : String(e);
    const code = timedOut
      ? AxiosError.ETIMEDOUT
      : invalid
        ? AxiosError.ERR_BAD_REQUEST
        : AxiosError.ERR_NETWORK;
    throw new AxiosError(message, code, config);
  }

  const response: AxiosResponse = {
    data: result.body,
    status: result.status,
    statusText: '',
    headers: {},
    config,
  };

  const validateStatus = config.validateStatus;
  if (!validateStatus || validateStatus(response.status)) {
    return response;
  }

  throw new AxiosError(
    `Request failed with status code ${response.status}`,
    response.status >= 500 ? AxiosError.ERR_BAD_RESPONSE : AxiosError.ERR_BAD_REQUEST,
    config,
    null,
    response,
  );
};
