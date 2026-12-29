// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

// The client sends page-relative paths; Node has no page, so resolve them against the Host.
class PageRequest extends Request {
  constructor(input: RequestInfo | URL, init?: RequestInit) {
    super(typeof input === 'string' ? new URL(input, 'http://127.0.0.1:47810') : input, init)
  }
}

let fetchMock: ReturnType<typeof vi.fn>

/** Loads a fresh copy of the module (no cached token) whose fetch answers with `responses` in order. */
async function load(...responses: Response[]) {
  vi.resetModules()
  fetchMock = vi.fn(async () => responses.shift())
  vi.stubGlobal('fetch', fetchMock)
  vi.stubGlobal('Request', PageRequest)
  return import('./api')
}

beforeEach(() => invoke.mockReset())
afterEach(() => vi.unstubAllGlobals())

describe('api', () => {
  it('fetches the token once and sends it as a bearer token', async () => {
    invoke.mockResolvedValue('secret')
    const overview = { client_id: '', status: { state: 'signed_out' } }
    const { api, client } = await load(Response.json(overview), new Response(null, { status: 204 }))

    expect(await api(client.GET('/api/admin/twitch'))).toEqual(overview)
    expect(await api(client.POST('/api/admin/twitch/logout'))).toBeUndefined()
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('get_admin_token')
    for (const [req] of fetchMock.mock.calls) expect((req as Request).headers.get('Authorization')).toBe('Bearer secret')
  })

  it('keeps the token out of localStorage and sessionStorage', async () => {
    invoke.mockResolvedValue('tok-4f9c2e')
    const { api, client } = await load(new Response(null, { status: 204 }))

    await api(client.POST('/api/admin/twitch/logout'))
    expect((fetchMock.mock.calls[0][0] as Request).headers.get('Authorization')).toBe('Bearer tok-4f9c2e')
    for (const storage of [localStorage, sessionStorage]) {
      for (let i = 0; i < storage.length; i++) {
        const key = storage.key(i)!
        expect(`${key}=${storage.getItem(key)}`).not.toContain('tok-4f9c2e')
      }
    }
  })

  it('asks for the token again after a failed fetch', async () => {
    invoke.mockRejectedValueOnce(new Error('ipc down')).mockResolvedValue('secret')
    const { api, client } = await load(new Response(null, { status: 204 }))

    await expect(api(client.POST('/api/admin/twitch/logout'))).rejects.toThrow('ipc down')
    await expect(api(client.POST('/api/admin/twitch/logout'))).resolves.toBeUndefined()
    expect(invoke).toHaveBeenCalledTimes(2)
  })

  it('names a Host that never answered by a code, not in the browser\'s words', async () => {
    invoke.mockResolvedValue('secret')
    const { ApiError, api, client } = await load()
    fetchMock.mockRejectedValueOnce(new TypeError('Failed to fetch')).mockRejectedValueOnce(new DOMException('aborted', 'AbortError'))
    const failure = () => api(client.POST('/api/admin/twitch/logout')).catch((e: unknown) => e)

    expect(await failure()).toEqual(new ApiError('host.unreachable'))
    // A cancelled call stays one.
    expect(await failure()).toMatchObject({ name: 'AbortError' })
  })

  it('throws the Host error code, or http.<status> without one', async () => {
    invoke.mockResolvedValue('secret')
    const { ApiError, api, client } = await load(
      Response.json({ code: 'simulate.invalid_text' }, { status: 400 }),
      new Response(null, { status: 401 }),
      new Response('Failed to parse the request body as JSON', { status: 400 }),
    )
    const code = () =>
      api(client.POST('/api/admin/simulate/chat', { body: { text: '' } })).then(
        () => 'resolved',
        (e) => (e instanceof ApiError ? e.code : e),
      )

    expect(await code()).toBe('simulate.invalid_text')
    expect(await code()).toBe('http.401')
    expect(await code()).toBe('http.400')
  })
})
