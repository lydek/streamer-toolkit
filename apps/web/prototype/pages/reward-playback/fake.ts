// 兌換時播放: what each reward plays, and the auto-settle switch.
import type { Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'
import { at, grow } from '../../many'

type Rule = components['schemas']['MediaRuleBody']
let rules: Rule[] = [
  { reward_id: 'r-pillow', media_id: 'jumpscare', position: 'full', volume: 80 },
  { reward_id: 'r-cat', media_id: 'cat-dance', position: 'bottom_right', volume: null },
]
// Only as many rules as the rewards there can be (Twitch's 50, six of them the demo's own).
const plain = rules.length
rules = grow(rules, plain + 44, (i) => ({ reward_id: `r-many${i - plain}`, media_id: `media-${i}`, position: at(['full', 'bottom_right'] as const, i), volume: 60 }))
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
