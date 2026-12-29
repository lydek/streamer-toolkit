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

// Flags, ids and states carry meaning a schema cannot give: a generated `true` raises a warning banner. Only what no page
// answers is here: the modules, theme, update, OBS and Twitch state are the shell's (pages/_shell/fake.ts).
const HAND = {
  '/api/admin/general': { ask_before_close: true, settings_unreadable: false },
} satisfies Answers as Record<string, unknown>

const TOKEN = 'prototype-dummy-token'

// The app's Tauri commands (apps/desktop), by what the app does with the answer. A command not listed here is not
// answered: it throws, is listed in __fake.unknown and smoke.mjs prints it.
//   get_admin_token             the token the fake socket asks for
//   plugin:event|listen         the handler id; |unlisten nothing (the event plugin, below)
//   open_twitch_chat            nothing: the page only opens a browser window
//   open_twitch_page            nothing: same (a rejection would be shown as an API error)
//   open_twitch_activate        nothing: same
//   open_download_page          nothing: same
//   open_logs_folder            nothing: same
//   open_chat_window            nothing: the chat window is a window of its own
//   chat_window_hotkey_taken    false: the hotkey is free
//   pick_vtuber_plus_folder     a folder path (null would be a cancelled dialog)
//   pick_image_file             an image's path (same)
//   close_hint                  nothing: the hint's answer is only passed on to the Host
// Not answered: retry_with_port (the port page, which the prototype does not build).
const COMMANDS: Record<string, unknown> = {
  open_twitch_chat: null,
  open_twitch_page: null,
  open_twitch_activate: null,
  open_download_page: null,
  open_logs_folder: null,
  open_chat_window: null,
  open_twitch_automod: null,
  capture_hotkeys: null,
  chat_window_hotkey_taken: false,
  pick_vtuber_plus_folder: 'C:\\Program Files (x86)\\Steam\\steamapps\\common\\VTuber Plus',
  pick_image_file: 'C:\\Users\\streamer\\Pictures\\Starting Soon.png',
  close_hint: null,
}

function generated(method: string, path: string): Response | undefined {
  const found = path in contract.paths ? path : Object.keys(contract.paths).find((p) => world.pattern(p).test(path))
  const responses = found ? contract.paths[found][method.toLowerCase()]?.responses : undefined
  const code = responses && Object.keys(responses).find((c) => c.startsWith('2'))
  if (!responses || !code) return
  const schema = responses[code].content?.['application/json']?.schema
  return schema ? world.json(sample(schema, 'item', 0), Number(code)) : new Response(null, { status: Number(code) })
}

/** A second of silence (8 kHz, 8 bit, mono): what a sound or track preview plays, since the prototype has no files. */
function silentWav() {
  const samples = 8000
  const bytes = new Uint8Array(44 + samples).fill(0x80)
  const view = new DataView(bytes.buffer)
  const text = (at: number, s: string) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)))
  text(0, 'RIFF')
  view.setUint32(4, 36 + samples, true)
  text(8, 'WAVEfmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true)
  view.setUint16(22, 1, true)
  view.setUint32(24, 8000, true)
  view.setUint32(28, 8000, true)
  view.setUint16(32, 1, true)
  view.setUint16(34, 8, true)
  text(36, 'data')
  view.setUint32(40, samples, true)
  return URL.createObjectURL(new Blob([bytes], { type: 'audio/wav' }))
}

export function installFakes() {
  /** What nothing answered; smoke.mjs prints it. */
  const unknown: string[] = []
  const base = import.meta.env.BASE_URL

  // The Host serves sound and music files from the origin's root; asking a static host for them would leave the site's
  // path, so a preview plays silence instead.
  const Native = window.Audio
  let silence: string | undefined
  window.Audio = class extends Native {
    constructor(src?: string) {
      super(src && /^\/(sounds|music)\//.test(src) ? (silence ??= silentWav()) : src)
    }
  }

  const real = window.fetch.bind(window)
  window.fetch = async (input, init) => {
    const request = input instanceof Request ? input : new Request(new URL(input, location.href), init)
    const { pathname, origin } = new URL(request.url)
    // Static files of this server, not the Host's API (vite.config.ts). On a static host a template's HTML is stored as text.
    if (request.method === 'GET' && origin === location.origin && pathname.startsWith(`${base}templates/built-in/`)) {
      return real(base === '/' ? request : new Request(request.url.replace(/\/template\.html(?=$|\?)/, '/template.txt'), request))
    }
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
        if (Object.hasOwn(COMMANDS, cmd)) return COMMANDS[cmd]
        unknown.push(`invoke ${cmd}`)
        throw new Error(`prototype: unknown command ${cmd}`)
      },
    },
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
  })
}
