// The shared half of the fake Host: the admin socket, its events and the dispatch to the handlers that keep state. What
// one page needs lives in pages/<name>/fake.ts. Memory only, so a reload resets everything.
import spec from '../src/api/openapi.json'
import type { components } from '../src/api/schema'
import { Fail, type Handlers } from './contract'

type Schemas = components['schemas']
type Channel = keyof Schemas['SnapshotPayload']

export interface PageFake {
  default?: Handlers
  /** Seeds for the lists the admin socket's first message carries. */
  snapshot?: () => Partial<Record<Channel, unknown>>
  /** What comes in while data flows (`startFlow`): the `i`th arrival, once every `every` beats. It changes what the page's
   *  requests answer, then publishes the events the Host would. */
  flow?: { every: number; arrive: (i: number) => void }
}

export interface FakeAdminSocket {
  deliver(message: unknown): void
  drop(): void
}

export const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })

/** A contract path as a pattern: each `{param}` matches one segment. */
export const pattern = (path: string) => new RegExp(`^${path.replace(/\{[^}]+\}/g, '([^/]+)')}$`)

type Handler = (id: string, body: unknown, query: URLSearchParams, path: string[]) => unknown
let handlers = new Map<string, Record<string, Handler>>()
let seeds: NonNullable<PageFake['snapshot']>[] = []
let flows: NonNullable<PageFake['flow']>[] = []

let beats = 0
let timer: ReturnType<typeof setInterval> | undefined

export function register(fakes: Record<string, PageFake>) {
  startFlow(0)
  beats = 0
  handlers = new Map()
  seeds = []
  flows = Object.values(fakes).flatMap((fake) => fake.flow ?? [])
  const seeded = new Map<string, string>()
  for (const [file, fake] of Object.entries(fakes)) {
    for (const [path, methods] of Object.entries(fake.default ?? {})) {
      const merged = handlers.get(path) ?? {}
      for (const [method, handler] of Object.entries(methods as Record<string, Handler>)) {
        // Two pages faking one operation would make the answer depend on folder names.
        if (method in merged) throw new Error(`prototype: ${file} fakes ${method} ${path} a second time`)
        merged[method] = handler
      }
      handlers.set(path, merged)
    }
    if (fake.snapshot) {
      // Two pages seeding one list would make the first message depend on folder names.
      for (const channel of Object.keys(fake.snapshot())) {
        const other = seeded.get(channel)
        if (other) throw new Error(`prototype: ${file} and ${other} both seed ${channel}`)
        seeded.set(channel, file)
      }
      seeds.push(fake.snapshot)
    }
  }
}

const sockets = new Set<FakeAdminSocket>()
/** One-shot failures: `METHOD /path` prefixes the next matching request answers with 500. */
const failing: string[] = []
let seq = 1

const snapshot = () => ({
  type: 'snapshot',
  version: 1,
  seq,
  payload: Object.assign(
    {
      'chat.message': [],
      'chat.removed': [],
      'obs.status': [{ payload: { state: 'connected', reason: null } satisfies Schemas['ObsStatusPayload'] }],
      'obs.state': [],
      'presentation.queue': [],
      'stream.status': [],
      'bgm.player': [],
      'counter.values': [],
      'counter.marathon': [],
      'screen.break': [],
      'screen.warnings': [],
      'screen.appearance': [],
      'leaderboard.update': [],
      'clip.state': [],
      'twitch.contest': [],
      'songs.queue': [],
      // A mapped type, so the contract's optional lists stay optional.
    } satisfies { [K in keyof Schemas['SnapshotPayload']]: unknown },
    ...seeds.map((seed) => seed()),
  ),
})

/**
 * Sends an event to every open admin socket; any event type of the contract, not only the lists of the snapshot. Pass
 * `payload` with `satisfies` its schema type. Returns the event's id. `id` and `seq` are for a caller that must match
 * what it stored (a sent chat message) or what the Host fixes (`obs.meters` always has seq 0).
 * shortcut: `type` is any string, since the contract lists no event names: a mistyped one reaches no listener, so check a new
 * one against what the app subscribes to before relying on it.
 */
export function publish(type: string, payload: unknown, options: { id?: string; seq?: number } = {}) {
  const next = options.seq ?? ++seq
  const id = options.id ?? `e${next}`
  const event = { id, type, version: 1, seq: next, occurredAt: new Date().toISOString(), source: 'system', payload }
  for (const socket of sockets) socket.deliver(event)
  return id
}

export const connect = (socket: FakeAdminSocket) => {
  sockets.add(socket)
  socket.deliver(snapshot())
}
export const disconnect = (socket: FakeAdminSocket) => void sockets.delete(socket)

/** One beat of the flow: whatever is due arrives. */
export function beat() {
  beats++
  for (const { every, arrive } of flows) if (beats % every === 0) arrive(beats / every)
}
/** Lets data come in `perSecond` beats a second, until called again; 0 stops it. */
export function startFlow(perSecond: number) {
  clearInterval(timer)
  if (!Number.isFinite(perSecond)) throw new Error(`prototype: ${perSecond} is no rate`)
  // A timer cannot fire much faster than every 4 ms: past 100 a second, several beats share one tick.
  const each = Math.ceil(perSecond / 100)
  timer = perSecond > 0 ? setInterval(() => { for (let i = 0; i < each; i++) beat() }, (1000 * each) / perSecond) : undefined
}

/** What a test or a design session can do to the fake from the console (`window.__fake`). */
export const controls = {
  fail: (prefix: string) => void failing.push(prefix),
  publish,
  flow: startFlow,
  beats: () => beats,
  drop: () => {
    for (const socket of [...sockets]) socket.drop()
    sockets.clear()
  },
  sockets: () => sockets.size,
}

/** Answers the operations a page fakes; `undefined` leaves the request to the generated answers. */
export async function handle(method: string, path: string, request: Request): Promise<Response | undefined> {
  const failure = failing.findIndex((prefix) => `${method} ${path}`.startsWith(prefix))
  if (failure >= 0) {
    failing.splice(failure, 1)
    return json({ code: 'prototype.forced_failure' }, 500)
  }
  // A path the contract spells out is never someone else's `{id}`: `/counters/viewers` is not a counter.
  const key = path in spec.paths ? path : [...handlers.keys()].find((p) => pattern(p).test(path))
  const handler = key ? handlers.get(key)?.[method.toLowerCase()] : undefined
  if (!key || !handler) return
  const file = request.headers.get('content-type') === 'application/octet-stream'
  const body = ['POST', 'PUT', 'PATCH', 'DELETE'].includes(method) ? await (file ? request.clone().blob() : request.clone().json().catch(() => ({}))) : undefined
  // The client encodes a path parameter (a file name with non-ASCII letters), the handlers compare plain text.
  const params = (pattern(key).exec(path)?.slice(1) ?? []).map(decodeURIComponent)
  const answer = handler(params[0] ?? '', body, new URL(request.url).searchParams, params)
  // A download is a file, not JSON.
  if (answer instanceof Blob) return new Response(answer)
  if (answer instanceof Fail) return json({ code: answer.code }, answer.status)
  return answer === undefined ? new Response(null, { status: 204 }) : json(answer)
}
