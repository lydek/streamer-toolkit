// 兌換時播放: what each reward plays, and the auto-settle switch.
import type { Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'

type Rule = components['schemas']['MediaRuleBody']
let rules: Rule[] = [
  { reward_id: 'r-pillow', media_id: 'jumpscare', position: 'full', volume: 80 },
  { reward_id: 'r-cat', media_id: 'cat-dance', position: 'bottom_right', volume: null },
]
let autoSettle = true

export default {
  '/api/admin/screen-tools/media-rules': { get: () => rules },
  '/api/admin/screen-tools/media-rules/{reward_id}': {
    put: (reward_id, body) => {
      const rule: Rule = { reward_id, media_id: body.media_id, position: body.position, volume: body.volume ?? null }
      rules = [...rules.filter((r) => r.reward_id !== reward_id), rule]
      return rule
    },
    delete: (reward_id) => void (rules = rules.filter((r) => r.reward_id !== reward_id)),
  },
  '/api/admin/screen-tools/media-rules/{reward_id}/test': { post: () => {} },
  // The contract types this GET as text, which Handlers cannot express; the app reads it as JSON.
  '/api/admin/redemptions/auto-settle': {
    get: (() => autoSettle) as never,
    put: (_id, body) => void (autoSettle = body as unknown as boolean),
  },
} satisfies Handlers
