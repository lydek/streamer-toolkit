// 每種事件: how long each alert shows, as in the old file. `null` is 跟音效一樣長.
import type { Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'

const seconds: Record<string, components['schemas']['AlertSeconds']> = Object.fromEntries(
  Object.entries({
    follow: 6, subscribe: 6, resubscribe: 9, gift: 6, cheer: 9, raid: null, hypetrain: 6, shared: 6, charity: 6,
  }).map(([kind, s]) => [kind, { seconds: s, default_seconds: s ?? 9 }]),
)

export default {
  '/api/admin/alerts/seconds': { get: () => seconds },
  '/api/admin/alerts/seconds/{kind}': {
    put: (kind, body) => void (seconds[kind] = { ...seconds[kind]!, seconds: body.seconds ?? null }),
  },
} satisfies Handlers
