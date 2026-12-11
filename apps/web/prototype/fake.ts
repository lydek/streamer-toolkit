// Default deny: no request leaves the page. `fetch` answers from a page's fake, then the hand-written answers below,
// then a sample built from the OpenAPI schema; anything the contract does not have is a 404. The CSP
// (vite.config.ts) is the second barrier, for what does not go through `fetch` or `WebSocket`.
import spec from '../src/api/openapi.json'
import type { Answers } from './contract'
import * as world from './world'

interface Schema {
  $ref?: string
  const?: unknown
  enum?: unknown[]
  oneOf?: Schema[]
  anyOf?: Schema[]
  allOf?: Schema[]
  type?: string | string[]
  properties?: Record<string, Schema>
  items?: Schema
  minimum?: number
  format?: string
}
type Operation = { responses: Record<string, { content?: Record<string, { schema?: Schema }> }> }
const contract = spec as unknown as {
  components: { schemas: Record<string, Schema> }
  paths: Record<string, Record<string, Operation>>
}

let n = 0
function sample(s: Schema, name: string, depth: number): unknown {
  if (s.$ref) return sample(contract.components.schemas[s.$ref.split('/').pop()!], name, depth + 1)
  if (s.const !== undefined) return s.const
  if (s.enum) return s.enum[0]
  const alt = s.oneOf ?? s.anyOf
  // What may be null is null: those are mostly errors, warnings and the user's own overrides, and a made-up one shows.
  if (alt?.some((a) => a.type === 'null') || (Array.isArray(s.type) && s.type.includes('null'))) return null
  if (alt) return sample(alt[0], name, depth)
  if (s.allOf) return Object.assign({}, ...s.allOf.map((a) => sample(a, name, depth)))
  const type = Array.isArray(s.type) ? s.type[0] : s.type
  if (type === 'array') return depth > 6 ? [] : [sample(s.items ?? {}, name, depth + 1), sample(s.items ?? {}, name, depth + 1)]
  if (type === 'object' || s.properties) {
    return Object.fromEntries(Object.entries(s.properties ?? {}).map(([k, v]) => [k, sample(v, k, depth + 1)]))
  }
  if (type === 'integer' || type === 'number') return s.minimum ?? (++n % 50) + 1
  if (type === 'boolean') return true
  if (type === 'string') return s.format === 'date-time' || /(_at|At)$/.test(name) ? new Date().toISOString() : `${name}-${++n}`
  return null
}

const MODULES = 'alerts avatar bgm bot chat checkin clips counter marathon media mixer polls raids redemption rewards scene screen-tools singing-booth songs sound stream-info warnings'
// Flags, ids and states carry meaning a schema cannot give: a generated `true` raises a warning banner, a generated
// module id turns every feature off.
const HAND = {
  '/api/admin/modules': MODULES.split(' ').map((id) => ({ id, enabled: true, closed: false })),
  // follow the OS, so both color schemes can be looked at
  '/api/admin/theme': 'system',
  '/api/admin/general': { ask_before_close: true, settings_unreadable: false },
  '/api/admin/update': { current: '0.1.0', available: null, check: true, can_check: true },
  '/api/admin/obs': { host: '127.0.0.1', port: 4455, password_set: false, status: { state: 'connected', reason: null } },
  '/api/admin/twitch': {
    client_id: 'fake', eventsub_connected: true, irc_connected: true, scopes: [], chat_missed_writes: null, chat_write_delayed: null,
    status: { state: 'signed_in', user_id: '1', login: 'prototype' },
  },
} satisfies Answers as Record<string, unknown>

const TOKEN = 'prototype-dummy-token'

function generated(method: string, path: string): Response | undefined {
  const found = path in contract.paths ? path : Object.keys(contract.paths).find((p) => world.pattern(p).test(path))
  const responses = found ? contract.paths[found][method.toLowerCase()]?.responses : undefined
  const code = responses && Object.keys(responses).find((c) => c.startsWith('2'))
  if (!responses || !code) return
  const schema = responses[code].content?.['application/json']?.schema
  return schema ? world.json(sample(schema, 'item', 0), Number(code)) : new Response(null, { status: Number(code) })
}

export function installFakes() {
  /** What nothing answered; smoke.mjs prints it. */
  const unknown: string[] = []

  window.fetch = async (input, init) => {
    const request = input instanceof Request ? input : new Request(new URL(input, location.href), init)
    const { pathname } = new URL(request.url)
    const answer =
      (await world.handle(request.method, pathname, request)) ??
      (request.method === 'GET' && pathname in HAND ? world.json(HAND[pathname]) : generated(request.method, pathname))
    if (answer) return answer
    unknown.push(`${request.method} ${pathname}`)
    return world.json({ code: 'prototype.unmocked' }, 404)
  }

  // The only real socket is Vite's own hot reload, on the dev server, to this page's own host.
  const Real = window.WebSocket
  class FakeSocket extends EventTarget {
    static readonly CONNECTING = 0
    static readonly OPEN = 1
    static readonly CLOSING = 2
    static readonly CLOSED = 3
    readonly CONNECTING = 0
    readonly OPEN = 1
    readonly CLOSING = 2
    readonly CLOSED = 3
    readyState = 0
    onopen: ((e: Event) => void) | null = null
    onclose: ((e: Event) => void) | null = null
    onmessage: ((e: MessageEvent) => void) | null = null
    private admin = false
    private authorized = false
    constructor(url: string | URL, protocols?: string | string[]) {
      super()
      const target = new URL(url, location.href)
      const hmr = protocols === 'vite-hmr' || protocols === 'vite-ping'
      if (__DEV_SERVER__ && hmr && target.host === location.host) return new Real(url, protocols) as never
      this.admin = target.pathname === '/ws/admin'
      setTimeout(() => {
        if (this.readyState !== 0) return
        this.readyState = 1
        this.onopen?.(new Event('open'))
        this.dispatchEvent(new Event('open'))
      })
    }
    // As the Host: nothing is sent until the token arrives.
    send(data: string) {
      if (!this.admin || this.authorized || data !== TOKEN) return
      this.authorized = true
      setTimeout(() => this.readyState === 1 && world.connect(this))
    }
    deliver(message: unknown) {
      const data = JSON.stringify(message)
      setTimeout(() => this.readyState === 1 && this.onmessage?.(new MessageEvent('message', { data })))
    }
    /** The server going away: unlike close(), the page hears about it. */
    drop() {
      this.readyState = 3
      this.onclose?.(new Event('close'))
    }
    close() {
      this.readyState = 3
      world.disconnect(this)
    }
  }
  window.WebSocket = FakeSocket as unknown as typeof WebSocket

  let callback = 1
  Object.assign(window, {
    __fake: Object.assign({ unknown }, world.controls),
    __TAURI_INTERNALS__: {
      transformCallback: () => callback++,
      unregisterCallback() {},
      async invoke(cmd: string, args: { handler?: number } = {}) {
        if (cmd === 'get_admin_token') return TOKEN
        if (cmd === 'plugin:event|listen') return args.handler
        if (cmd === 'plugin:event|unlisten') return null
        unknown.push(`invoke ${cmd}`)
        throw new Error(`prototype: unknown command ${cmd}`)
      },
    },
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
  })
}
