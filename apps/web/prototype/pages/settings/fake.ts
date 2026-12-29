// The settings sections' demo data, as the single-file prototype shows it: the console and its paired devices, the
// connection checks, performance and log, record retention and backup sizes.
import type { Schemas } from '../../../src/admin/api'
import type { Handlers } from '../../contract'
import { publish } from '../../world'
import { at as pick, before, grow, line, name } from '../../many'

const DAY = 24 * 60 * 60 * 1000
const at = (date: string, time: string) => new Date(`${date}T${time}`).toISOString()
const today = (time: string) => {
  const [h, m, s] = time.split(':').map(Number)
  return new Date(new Date().setHours(h!, m, s)).toISOString()
}

let console_: Schemas['ConsoleView'] = { enabled: true, port: 47820, devices_unread: false, revocation_unsaved: false, status: { state: 'listening', port: 47820 } }
const FIRST: Schemas['Device'][] = [
  { id: 'dock', name: 'OBS Dock', createdAt: at('2026-11-29', '20:14:00'), lastUsedAt: new Date().toISOString() },
  { id: 'laptop', name: '筆電', createdAt: at('2026-11-20', '18:02:00'), lastUsedAt: new Date(Date.now() - 3 * DAY).toISOString() },
]
let devices = grow(FIRST, 10, (i) => ({ ...FIRST[0]!, id: `many-${i}`, name: name(i + 3) }))
// The list reaches the page over the admin socket only.
const setDevices = (next: Schemas['Device'][]) => {
  devices = next
  publish('console.devices', { devices })
}
/** What the console section's demo switches change. */
export const demo = {
  expired: false,
  busy(on: boolean) {
    const { port } = console_
    console_ = { ...console_, status: on ? { state: 'failed', port, code: 'console.port_in_use' } : { state: 'listening', port } }
  },
  devices(kind: 'two' | 'none' | 'full') {
    const full = Array.from({ length: 10 }, (_, i) => ({ ...FIRST[i % 2]!, id: `demo-${i}`, name: `裝置 ${i + 1}` }))
    setDevices(kind === 'none' ? [] : kind === 'full' ? full : FIRST)
  },
}
export function snapshot() {
  return { 'console.devices': [{ payload: { devices } }] }
}

const connections: Schemas['Connections'] = { twitch_signed_in: true, twitch_latency_ms: 120, eventsub_connected: true, eventsub_subscriptions: 9, eventsub_missing: ['channel.poll.begin', 'channel.prediction.begin'], obs_connected: false }
const LOG: Schemas['LogLine'][] = [
  { at: today('21:40:12'), level: 'WARN', target: 'integrations::obs', code: 'obs.unreachable', message: '連不到 OBS，5 秒後重試' },
  { at: today('21:05:33'), level: 'ERROR', target: 'host::outbox', code: 'outbox.dead_letter', message: '打卡事件重試 5 次失敗，移到無法處理' },
  { at: today('20:58:01'), level: 'INFO', target: 'integrations::twitch::eventsub', code: 'eventsub.connected', message: 'EventSub 已連線' },
]
LOG.push(...grow<Schemas['LogLine']>([], Infinity, (i) => ({ at: before(i + 1, 2), level: pick(['WARN', 'ERROR', 'INFO'], i), target: 'host', code: pick(['obs.unreachable', 'outbox.dead_letter', 'eventsub.connected', 'twitch.rate_limited'], i), message: line(i) })))
const RANK: Record<string, number> = { error: 0, warn: 1, info: 2 }
let retention: Schemas['RecordRetention'] = { days: 30 }
const EXPIRED = 12480
const shorter = (next: Schemas['RecordRetention']) => next !== 'forever' && (retention === 'forever' || next.days < retention.days)

export default {
  '/api/admin/console': {
    get: () => console_,
    put: (_, body) => (console_ = { ...body, devices_unread: false, revocation_unsaved: false, status: body.enabled ? { state: 'listening', port: body.port } : { state: 'off' } }),
  },
  '/api/admin/console/devices': { get: () => devices, delete: () => setDevices([]) },
  '/api/admin/console/devices/{id}': { delete: (id) => setDevices(devices.filter((d) => d.id !== id)) },
  '/api/admin/console/pairing': {
    post: () => ({ code: '48291736', expiresAt: new Date(Date.now() + (demo.expired ? 0 : 5 * 60_000)).toISOString() }),
    delete: () => {},
  },
  '/api/admin/diagnostics/connections': { get: () => connections },
  '/api/admin/diagnostics/logs': {
    get: (_, __, query) => LOG.filter((l) => RANK[l.level.toLowerCase()]! <= RANK[query?.get('level') ?? 'warn']!),
  },
  '/api/admin/performance': {
    get: () => ({
      cpu_percent: 38,
      memory_used_mb: 9421,
      memory_total_mb: 16384,
      app_cpu_percent: 2,
      app_memory_mb: 210,
      obs: { cpu_percent: 12, dropped_percent: 0.3, bitrate_kbps: 6000 },
      warning: false,
    }),
  },
  '/api/admin/records/retention': {
    get: () => retention,
    put: (_, body) => {
      const deleted = shorter(body) ? EXPIRED : 0
      retention = body
      return { deleted }
    },
  },
  '/api/admin/records/expired': { get: (_, __, query) => ({ count: shorter({ days: Number(query.get('days')) }) ? EXPIRED : 0 }) },
  // shortcut: the contract has no JSON schema for the file, so the demo "backup" is a few bytes of JSON, not an archive.
  '/api/admin/backup': { get: () => ({ demo: true }) as never },
  '/api/admin/backup/sizes': { get: () => ({ data: Math.round(86.4 * 1024 ** 2), media: Math.round(1.3 * 1024 ** 3) }) },
  // Restoring any chosen file shows the same demo media backup.
  '/api/admin/backup/restore/upload': { post: () => ({ id: 'demo' }) },
  '/api/admin/backup/restore/upload/{id}': { put: (_, __, query) => ({ received: Number(query.get('offset')) }), delete: () => {} },
  '/api/admin/backup/restore/upload/{id}/check': {
    post: () => ({
      app_version: '0.1.0',
      checkins: 0,
      contents: ['media'],
      created_at: '2026-11-17T15:10:00Z',
      media: 2,
      music: 23,
      redemptions: 0,
      sounds: 5,
      templates: 3,
      staging_id: 'demo',
    }),
  },
  '/api/admin/update/check-now': { post: () => ({ result: 'up_to_date', skipped: false }) },
  '/api/admin/update/check': { put: () => {} },
} satisfies Handlers
