// The remote console page's own code (docs/design/pairing.md): no admin code, no Tauri IPC, no token. It reaches the
// Host only through the console listener: the session is an HttpOnly cookie, and every state-changing call carries
// `X-Toolkit-Console`.
import type { components } from '../api/schema'
// Raw: the i18n plugin compiles locale JSON for vue-i18n, which this page does not load.
import messagesJson from '../locales/zh-TW/console.json?raw'
import errorsJson from '../locales/zh-TW/errors.json?raw'
import { removes } from '../overlay/chat/chat'

type Schemas = components['schemas']
type Params = Record<string, string | number>

const messages = JSON.parse(messagesJson) as { remote: unknown }
const errors = JSON.parse(errorsJson) as { errors: unknown }

const fill = (text: string, params: Params = {}) => text.replace(/\{(\w+)\}/g, (_, k: string) => String(params[k] ?? ''))
const pick = (tree: unknown, key: string) => key.split('.').reduce<unknown>((node, k) => (node as Record<string, unknown> | undefined)?.[k], tree)

/** A string of the console page (`remote.*` in the locale). */
export function t(key: string, params?: Params): string {
  const text = pick(messages.remote, key)
  return typeof text === 'string' ? fill(text, params) : key
}

/** What an error code means, as the admin window says it. */
export function errorText(code: string): string {
  const text = pick(errors.errors, code)
  return typeof text === 'string' ? fill(text) : t('failed', { code })
}

export class ConsoleError extends Error {
  constructor(
    public code: string,
    public status: number,
  ) {
    super(code)
  }
}

/** A call to the console listener; its JSON answer (undefined when empty). */
export async function call<T = unknown>(method: 'GET' | 'POST' | 'PUT', path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = {}
  if (method !== 'GET') headers['X-Toolkit-Console'] = '1'
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  const res = await fetch(path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) })
  if (!res.ok) {
    const answer = (await res.json().catch(() => ({}))) as { code?: unknown }
    throw new ConsoleError(typeof answer.code === 'string' ? answer.code : `http.${res.status}`, res.status)
  }
  return (res.status === 204 ? undefined : await res.json().catch(() => undefined)) as T
}

/** What the page keeps from `/ws/console`. */
export interface Live {
  seq: number
  twitchOn?: boolean
  obsOn?: boolean
  stream?: Schemas['StreamStatusPayload']
  /** Each overlay's queue, the latest status of each. */
  queues?: Schemas['QueueStatus'][]
  obs?: Schemas['StreamingState']
  counters: Schemas['CounterValue'][]
  marathon?: { payload: Schemas['MarathonPayload']; occurredAt: string }
  bgm?: Schemas['BgmPlayerPayload']
  breakCard?: Schemas['BreakPayload']
  chat: Schemas['ChatMessageEvent'][]
}

export const CHAT_KEPT = 50

export const emptyLive = (): Live => ({ seq: 0, counters: [], chat: [] })

/** `twitch.status` as the console gets it: only whether Twitch is connected. */
interface TwitchState {
  status?: { state?: string }
  eventsub_connected?: boolean
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any -- the stream's events, checked by type below
type Message = { type: string; seq: number; occurredAt?: string; payload: any }

function applyEvent(live: Live, e: Message): Live {
  switch (e.type) {
    case 'twitch.status': {
      const p = e.payload as TwitchState
      return { ...live, twitchOn: p.status?.state === 'signed_in' && p.eventsub_connected === true }
    }
    case 'obs.status':
      return { ...live, obsOn: e.payload.state === 'connected' }
    case 'stream.status':
      return { ...live, stream: e.payload }
    case 'presentation.queue':
      return { ...live, queues: [...(live.queues ?? []).filter((q) => q.stage !== e.payload.stage), e.payload] }
    case 'obs.state':
      return { ...live, obs: e.payload }
    case 'counter.values':
      return { ...live, counters: e.payload.counters }
    case 'counter.marathon':
      return { ...live, marathon: { payload: e.payload, occurredAt: e.occurredAt ?? new Date().toISOString() } }
    case 'bgm.player':
      return { ...live, bgm: e.payload }
    case 'screen.break':
      return { ...live, breakCard: e.payload }
    case 'chat.message':
      return { ...live, chat: [...live.chat, e as Schemas['ChatMessageEvent']].slice(-CHAT_KEPT) }
    case 'chat.removed':
      return { ...live, chat: live.chat.filter((m) => !removes(e.payload, m)) }
    default:
      return live
  }
}

/** A snapshot replaces everything; later events apply once, in `seq` order. */
export function applyLive(live: Live, msg: Message): Live {
  if (msg.type === 'snapshot') {
    const lists = msg.payload as Record<string, Message[] | undefined>
    let next = { ...emptyLive(), seq: msg.seq }
    // In seq order, so removals apply to the messages before them.
    const events = Object.values(lists)
      .flatMap((list) => list ?? [])
      .sort((a, b) => a.seq - b.seq)
    for (const e of events) next = applyEvent(next, e)
    return { ...next, seq: msg.seq }
  }
  if (msg.seq <= live.seq) return live
  return { ...applyEvent(live, msg), seq: msg.seq }
}

/** What is playing, in a few words. */
export function playingText(subject: Schemas['Subject']): string {
  // Only an alert can have no viewer (an anonymous gift or cheer).
  return subject.viewer ? t(`queue.${subject.kind}`, { viewer: subject.viewer }) : t('queue.anonymous')
}

/** `h:mm:ss`, or `m:ss` under an hour; negative, NaN or infinite counts as 0. */
export function duration(ms: number): string {
  const total = Number.isFinite(ms) ? Math.max(0, Math.floor(ms / 1000)) : 0
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = String(total % 60).padStart(2, '0')
  return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`
}

/** The next time the clock shows `hh:mm` (today, or tomorrow once it has passed), as an ISO timestamp. */
export function nextAt(hhmm: string, now = new Date()): string | undefined {
  const match = /^(\d{1,2}):(\d{2})$/.exec(hhmm)
  if (!match) return undefined
  const at = new Date(now)
  at.setHours(Number(match[1]), Number(match[2]), 0, 0)
  if (at.getTime() <= now.getTime()) at.setDate(at.getDate() + 1)
  return at.toISOString()
}
