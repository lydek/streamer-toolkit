// 頻道點數獎勵: the old file's six rewards. Memory only.
import { Fail, type Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'
import { at, grow, line, name } from '../../many'

type Reward = components['schemas']['ChannelReward']
const reward = (id: string, title: string, cost: number, background_color: string, extra: Partial<Reward> = {}): Reward => ({
  id, title, cost, background_color, cooldown_seconds: null, is_enabled: true, is_paused: false, is_user_input_required: false,
  manageable: true, max_per_stream: null, max_per_user_per_stream: null, prompt: '', skip_queue: false, ...extra,
})

let rewards: Reward[] = [
  reward('r-checkin', '每日打卡', 100, '#9147ff'),
  reward('r-song', '點歌', 500, '#00a3a3', { cooldown_seconds: 300, is_paused: true, is_user_input_required: true, max_per_user_per_stream: 3 }),
  reward('r-water', '喝水提醒', 200, '#1f69ff', { cooldown_seconds: 600 }),
  reward('r-pillow', '丟枕頭', 300, '#e91916', { cooldown_seconds: 60, is_enabled: false }),
  reward('r-cat', '貓咪跳舞', 150, '#ffb000', { cooldown_seconds: 120 }),
  reward('r-hydrate', 'Hydrate!', 1000, '#f5a623', { manageable: false }),
]
rewards = grow(rewards, 50, (i) => reward(`r-many${i - 6}`, name(i - 6), 100 + i * 50, at(['#9147ff', '#00a3a3', '#1f69ff', '#e91916', '#ffb000'], i), { manageable: i % 7 !== 3, prompt: line(i), is_enabled: i % 5 !== 4 }))
let next = 1
const missing = () => new Fail('rewards.not_found', 404)
/** The fields a change sends; `null` and absent keep what is there. */
const patch = (body: object) => Object.fromEntries(Object.entries(body).filter(([, v]) => v !== null && v !== undefined))

export default {
  '/api/admin/rewards': {
    get: () => rewards,
    post: (_id, body) => {
      const id = `r-new${next++}`
      rewards = [...rewards, reward(id, body.title ?? '', body.cost ?? 100, body.background_color ?? '#9147ff', patch(body))]
      return { id }
    },
  },
  '/api/admin/rewards/{id}': {
    patch: (id, body) => {
      if (!rewards.some((r) => r.id === id)) return missing()
      rewards = rewards.map((r) => (r.id === id ? { ...r, ...patch(body) } : r))
    },
    delete: (id) => void (rewards = rewards.filter((r) => r.id !== id)),
  },
  '/api/admin/rewards/{id}/takeover': {
    post: (id, body) => {
      const from = rewards.find((r) => r.id === id)
      if (!from) return missing()
      const copy = { ...from, id: `r-new${next++}`, title: body.title, manageable: true }
      rewards = [...rewards, copy]
      return { id: copy.id, moved: [], not_moved: [], pause_failed: false }
    },
  },
} satisfies Handlers
