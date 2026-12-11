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
}

export interface FakeAdminSocket {
  deliver(message: unknown): void
  drop(): void
}

export const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })

/** A contract path as a pattern: each `{param}` matches one segment. */
export const pattern = (path: string) => new RegExp(`^${path.replace(/\{[^}]+\}/g, '([^/]+)')}$`)

type Handler = (id: string, body: unknown) => unknown
let handlers = new Map<string, Record<string, Handler>>()
let seeds: NonNullable<PageFake['snapshot']>[] = []

export function register(fakes: Record<string, PageFake>) {
  handlers = new Map()
  seeds = []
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
    if (fake.snapshot) seeds.push(fake.snapshot)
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
      'chat.text_size': [],
      'twitch.contest': [],
      'songs.queue': [],
      // A mapped type, so the contract's optional lists stay optional.
    } satisfies { [K in keyof Schemas['SnapshotPayload']]: unknown },
    ...seeds.map((seed) => seed()),
  ),
})

/** Sends an event to every open admin socket. Pass `payload` with `satisfies` its schema type. */
export function publish(type: Channel, payload: unknown) {
  const event = { id: `e${++seq}`, type, version: 1, seq, occurredAt: new Date().toISOString(), source: 'system', payload }
  for (const socket of sockets) socket.deliver(event)
}

export const connect = (socket: FakeAdminSocket) => {
  sockets.add(socket)
  socket.deliver(snapshot())
}
export const disconnect = (socket: FakeAdminSocket) => void sockets.delete(socket)

/** What a test or a design session can do to the fake from the console (`window.__fake`). */
export const controls = {
  fail: (prefix: string) => void failing.push(prefix),
  publish,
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
  const body = ['POST', 'PUT', 'PATCH'].includes(method) ? await request.clone().json().catch(() => ({})) : undefined
  const answer = handler(pattern(key).exec(path)?.[1] ?? '', body)
  if (answer instanceof Fail) return json({ code: answer.code }, answer.status)
  return answer === undefined ? new Response(null, { status: 204 }) : json(answer)
}
