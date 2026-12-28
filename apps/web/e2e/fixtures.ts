import { readdirSync, readFileSync } from 'node:fs'
import type { Locator, Page, Route, WebSocketRoute } from '@playwright/test'
import type { components } from '../src/api/schema'
import { ERROR_LIMITS } from '../src/errorLimits'

type Schemas = components['schemas']

/** UI strings, so tests find controls by the text users see. */
const zhDir = new URL('../src/locales/zh-TW/', import.meta.url)
export const zh = Object.assign({}, ...readdirSync(zhDir).filter((f) => f.endsWith('.json')).map((f) => JSON.parse(readFileSync(new URL(f, zhDir), 'utf8'))))

/** The message of an error code as the pages show it, with its limits and `params` filled in. */
export function zhError(code: string, params: Record<string, string | number> = {}): string {
  const [area = '', name = ''] = code.split('.')
  const values = { ...ERROR_LIMITS[code], ...params }
  return (zh.errors[area][name] as string).replace(/\{(\w+)\}/g, (_, key: string) => String(values[key]))
}

/** What the mocked admin API answers; tests change it to change later answers. */
export interface AdminState {
  /** `eventsub_connected` defaults to whether Twitch is signed in, `irc_connected` to false, `scopes` to none. */
  overview: Omit<Schemas['Overview'], 'eventsub_connected' | 'irc_connected' | 'scopes'> & Partial<Pick<Schemas['Overview'], 'eventsub_connected' | 'irc_connected' | 'scopes'>>
  modules: Schemas['ModuleState'][]
  template: Schemas['TemplateStatus']
  alertTemplate: Schemas['AlertTemplateChoice']
  general: Schemas['GeneralSettings']
  obs: Schemas['ObsOverview']
  /** Saved home tile order; `null` = the defaults. PUT stores it. */
  homeTiles: string[] | null
  /** PUT stores it and answers it back. */
  checkin: Schemas['CheckinSettingsBody']
  /** The new-version notice: none by default. */
  update: Schemas['UpdateState']
  /** This stream's numbers; `null` = no stream yet. */
  streamSummary: Schemas['StreamSummary'] | null
  /** Settling redemptions by what they played; PUT stores it. */
  autoSettle: boolean
}

export interface Invoke {
  cmd: string
  args: Record<string, unknown>
}

declare global {
  interface Window {
    __e2eInvokes: Invoke[]
    __e2eEmit: (event: string, payload: unknown) => void
  }
}

/**
 * Fakes the Tauri IPC the admin window uses: records every `invoke`, answers `get_admin_token` with a dummy, and
 * lets `emit` deliver events to `listen` handlers (the parts of @tauri-apps/api/mocks this needs, as page script).
 */
export async function mockIpc(page: Page) {
  await page.addInitScript(() => {
    const callbacks = new Map<number, (payload: unknown) => void>()
    const listeners: Record<string, number[]> = {}
    let nextId = 1
    window.__e2eInvokes = []
    window.__e2eEmit = (event, payload) => {
      for (const id of listeners[event] ?? []) callbacks.get(id)?.({ event, id, payload })
    }
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback(callback: (payload: unknown) => void, once = false) {
          const id = nextId++
          callbacks.set(id, (payload) => {
            if (once) callbacks.delete(id)
            callback(payload)
          })
          return id
        },
        unregisterCallback: (id: number) => callbacks.delete(id),
        async invoke(cmd: string, args: Record<string, unknown> = {}) {
          window.__e2eInvokes.push({ cmd, args })
          if (cmd === 'plugin:event|listen') {
            ;(listeners[args.event as string] ??= []).push(args.handler as number)
            return args.handler
          }
          // Not a secret: the mocked API below accepts anything.
          if (cmd === 'get_admin_token') return 'e2e-dummy-token'
          return null
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
    })
  })
}

/** The IPC calls made so far, optionally only those of one command. */
export const invokes = (page: Page, cmd?: string) =>
  page.evaluate((cmd) => window.__e2eInvokes.filter((i) => !cmd || i.cmd === cmd), cmd)

/** Delivers a Tauri event (as Rust's `emit` would) to the page's listeners. */
export const emit = (page: Page, event: string, payload: unknown) =>
  page.evaluate(([event, payload]) => window.__e2eEmit(event as string, payload), [event, payload])

const hostPath = (url: URL) => /^\/(api|ws|templates|sounds|music)(\/|$)/.test(url.pathname)

/**
 * Mocks the IPC, the admin API and `/ws/admin` for the admin UI on the Vite dev server. Requests to Host paths
 * that no test mocks get a 404 instead of reaching the dev proxy (and a Host that may be running). Later
 * `page.route` calls take precedence, so a test adds or overrides endpoints after this.
 */
export async function mockAdmin(page: Page, state: Partial<AdminState> = {}): Promise<AdminState> {
  const s: AdminState = {
    overview: { client_id: '', status: { state: 'signed_out' } },
    modules: [{ id: 'chat', enabled: true, closed: false }],
    template: { selected: 'default', error: null },
    alertTemplate: { selected: 'default' },
    general: { ask_before_close: true },
    obs: { host: '127.0.0.1', port: 4455, password_set: false, status: { state: 'reconnecting', reason: null } },
    homeTiles: null,
    checkin: { command: '打卡', allowed: 'everyone', time_zone: 'Asia/Taipei', reset_hour: 0, card_slots: 10, reward_id: null },
    update: { current: '0.1.0', available: null, check: true, can_check: true },
    streamSummary: null,
    autoSettle: true,
    ...state,
  }
  await mockIpc(page)
  await page.route(hostPath, (r) => r.fulfill({ status: 404, json: { code: 'e2e.unmocked' } }))
  const get = (pick: () => unknown) => (r: Route) =>
    r.request().method() === 'GET' ? r.fulfill({ json: pick() }) : r.fallback()
  await page.route(
    '**/api/admin/twitch',
    get(() => ({ eventsub_connected: s.overview.status.state === 'signed_in', irc_connected: false, scopes: [], ...s.overview })),
  )
  await page.route('**/api/admin/modules', get(() => s.modules))
  await page.route('**/api/admin/templates/chat', (r) => {
    if (r.request().method() !== 'PUT') return r.fulfill({ json: s.template })
    s.template = { ...s.template, ...r.request().postDataJSON() }
    return r.fulfill({ status: 204 })
  })
  await page.route('**/api/admin/templates/alerts', (r) => {
    if (r.request().method() !== 'PUT') return r.fulfill({ json: s.alertTemplate })
    s.alertTemplate = r.request().postDataJSON()
    return r.fulfill({ status: 204 })
  })
  await page.route('**/api/admin/general', get(() => s.general))
  await page.route('**/api/admin/obs', get(() => s.obs))
  await page.route('**/api/admin/update', get(() => s.update))
  await page.route('**/api/admin/stream/summary', get(() => s.streamSummary))
  await page.route('**/api/admin/alerts/recent', get(() => []))
  await page.route('**/api/admin/alerts/seconds', get(() => ({})))
  await page.route('**/api/admin/chat/messages', get(() => []))
  await page.route('**/api/admin/chat/gaps', get(() => []))
  await page.route('**/api/admin/chat-display', (r) => (r.request().method() === 'GET' ? r.fulfill({ json: null }) : r.fulfill({ status: 204 })))
  await page.route('**/api/admin/chat/badges', get(() => []))
  await page.route('**/api/admin/viewers/avatars**', get(() => ({})))
  // Every stage's order (`?stage=`) is served from the one `homeTiles` here.
  await page.route('**/api/admin/home-tiles**', (r) => {
    if (r.request().method() !== 'PUT') return r.fulfill({ json: s.homeTiles })
    s.homeTiles = r.request().postDataJSON()
    return r.fulfill({ status: 204 })
  })
  await page.route('**/api/admin/checkin/rewards', get(() => []))
  await page.route('**/api/admin/redemptions/auto-settle', (r) => {
    if (r.request().method() !== 'PUT') return r.fulfill({ json: s.autoSettle })
    s.autoSettle = r.request().postDataJSON()
    return r.fulfill({ status: 204 })
  })
  await page.route('**/api/admin/sounds', get(() => ({ sounds: [], slots: {} })))
  await page.route('**/api/admin/screen-tools/media', get(() => []))
  await page.route('**/api/admin/screen-tools/media-rules', get(() => []))
  await page.route('**/api/admin/checkin/outbox', get(() => ({ pending: 0, oldest_pending_at: null, dead_letters: [] })))
  await page.route('**/api/admin/checkin/settings', (r) => {
    if (r.request().method() === 'PUT') s.checkin = r.request().postDataJSON()
    return r.fulfill({ json: s.checkin })
  })
  const snapshot: Schemas['Snapshot'] = {
    type: 'snapshot',
    version: 1,
    seq: 0,
    payload: { 'chat.message': [], 'chat.removed': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] },
  }
  // The Twitch status is pushed (`twitch.status`), taken from `s.overview` as each socket connects.
  const sockets: WebSocketRoute[] = []
  adminSockets.set(page, sockets)
  await page.routeWebSocket(hostPath, (ws) => {
    sockets.push(ws)
    ws.send(JSON.stringify({ ...snapshot, payload: { ...snapshot.payload, 'twitch.status': [twitchStatus(s.overview)] } }))
  })
  return s
}

const adminSockets = new WeakMap<Page, WebSocketRoute[]>()

/** Sends `event` on every socket `mockAdmin` served, as the Host pushes it; waits until one is open. */
export async function pushAdmin(page: Page, event: unknown) {
  for (let i = 0; i < 100 && !adminSockets.get(page)?.length; i++) await page.waitForTimeout(50)
  for (const ws of adminSockets.get(page) ?? []) {
    try {
      ws.send(JSON.stringify(event))
    } catch {
      // Closed (its page went away): the others still get it.
    }
  }
}

/** An `overlay.connections` event: open overlay sockets per kind, the rest 0. */
export const overlayConnections = (counts: Partial<Schemas['OverlayCounts']>, seq = 100): Schemas['OverlayConnectionsEvent'] => ({
  id: `overlays-${seq}`,
  type: 'overlay.connections',
  version: 1,
  seq,
  occurredAt: '2026-11-29T10:00:00.000Z',
  source: 'system',
  payload: { ...{ chat: 0, alerts: 0, checkin: 0, sound: 0, bgm: 0, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, songs: 0, 'mic-avatar': 0 }, ...counts },
})

/** A `twitch.status` event for `overview` (`eventsub_connected` defaults to whether it is signed in). */
export const twitchStatus = (overview: AdminState['overview'], seq = 0): Schemas['TwitchStatusEvent'] => ({
  id: `twitch-${seq}`,
  type: 'twitch.status',
  version: 1,
  seq,
  occurredAt: '2026-11-29T10:00:00.000Z',
  source: 'system',
  payload: { eventsub_connected: overview.status.state === 'signed_in', irc_connected: false, scopes: [], ...overview },
})

/** Opens the admin home with mocks in place and waits until its tiles have loaded. */
export async function openAdmin(page: Page, state: Partial<AdminState> = {}) {
  const s = await mockAdmin(page, state)
  await page.goto('/admin/')
  // A saved home is served for every stage, so it needs no stage picked.
  if (s.homeTiles) await page.locator('[data-drawer-tile], [data-expand], [data-drawer-arrange]').first().waitFor()
  else await toLiveHome(page)
  return s
}

/**
 * Home opens on the stage Twitch reports, 開播前 with no stream, whose blocks hold no drawer tiles. Picks the
 * 直播中 home (the only home when most specs were written) and waits until its tiles have loaded.
 */
export async function toLiveHome(page: Page) {
  await page.getByRole('main').getByRole('button', { name: zh.stage.live, exact: true }).click()
  await page.locator('[data-drawer-tile], [data-expand], [data-drawer-arrange]').first().waitFor()
}

/** The path bar's part `i` (0 the group, then the category, then the page), on a window that is no phone. */
export const pathPart = (page: Page, i: number) => page.getByRole('navigation', { name: zh.nav.label }).locator('button.seg').nth(i)
/** The open list of a part. */
export const pathList = (page: Page) => page.getByRole('navigation', { name: zh.nav.label }).locator('.drop')
/** Opens part `i` of the path bar and goes to `name` in its list. */
export async function pickPath(page: Page, i: number, name: string) {
  await pathPart(page, i).click()
  await pathList(page).getByRole('link', { name, exact: true }).click()
}

/**
 * True when the page, or the given element, scrolls sideways (WCAG 1.4.10 reflow). Check dialogs and drawers
 * themselves: content in the top layer never widens the page.
 */
export const scrollsSideways = (target: Page | Locator) =>
  'goto' in target
    ? target.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth)
    : target.evaluate((el) => el.scrollWidth > el.clientWidth)

const filterRule = { enabled: false, action: 'delete', timeout_seconds: 600 }
/** 聊天過濾 with every rule off and both lists empty. */
export const chatFilterSettings = {
  terms: filterRule,
  links: filterRule,
  repeats: { ...filterRule, action: 'timeout', timeout_seconds: 60, seconds: 30, times: 3 },
  emotes: { ...filterRule, count: 15 },
  caps: { ...filterRule, count: 10 },
  chars: { ...filterRule, action: 'timeout', timeout_seconds: 30, count: 12 },
  blocked_terms: [],
  allowed_urls: [],
  exempt: { vips: true, subscribers: true, groups: [] },
}
