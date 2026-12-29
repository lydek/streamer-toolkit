import { invoke } from '@tauri-apps/api/core'
import createClient from 'openapi-fetch'
import type { components, paths } from '../api/schema'

export type Schemas = components['schemas']

// Fetched once per page load over IPC and kept only in memory (never localStorage).
let token: Promise<string> | undefined

export class ApiError extends Error {
  /** `params`: the rest of the error body, e.g. who has a command name. */
  constructor(
    public code: string,
    public params: Record<string, unknown> = {},
  ) {
    super(code)
  }
}

/** This launch's admin token. A failed fetch is not cached, so the next call asks again. */
export function adminToken(): Promise<string> {
  token ??= invoke<string>('get_admin_token').catch((e) => {
    token = undefined
    throw e
  })
  return token
}

/** Typed admin API client; paths, bodies and responses come from the Host's OpenAPI document. */
export const client = createClient<paths>()

client.use({
  async onRequest({ request }) {
    request.headers.set('Authorization', `Bearer ${await adminToken()}`)
    return request
  },
})

/** Unwraps a client call: resolves to the response data, or throws ApiError with the Host's error code. */
export async function api<T>(call: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  let answer
  try {
    answer = await call
  } catch (e) {
    // `fetch` rejects with a TypeError, worded by the browser in English, when the Host never answered.
    throw e instanceof TypeError ? new ApiError('host.unreachable') : e
  }
  const { data, error, response } = answer
  if (!response.ok) {
    const { code, ...params } = (error ?? {}) as { code?: unknown }
    throw new ApiError(typeof code === 'string' ? code : `http.${response.status}`, params)
  }
  return data as T
}
