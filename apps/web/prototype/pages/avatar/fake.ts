// The old prototype's VTuber Plus demo: connected, the happy face, 72 HP and four interactions.
import type { components } from '../../../src/api/schema'
import type { Handlers } from '../../contract'
import { publish } from '../../world'
import { grow, name } from '../../many'

type Schemas = components['schemas']
type Interaction = Schemas['InteractionBody']

let status: Schemas['AvatarStatus'] = {
  address: 'localhost:4430',
  connected: true,
  expression: 'joy',
  install_dir: 'D:\\SteamLibrary\\steamapps\\common\\VTuber Plus',
  running: null,
}
const set = (change: Partial<Schemas['AvatarStatus']>) => {
  status = { ...status, ...change }
  publish('avatar.status', status satisfies Schemas['AvatarStatus'])
  return status
}

const drop = (item: number, damage = 0): Schemas['AvatarStep'] => ({ kind: 'drop', item, amount: { mode: 'once', count: 1 }, damage })
let interactions: Interaction[] = [
  { id: '1', name: '砸鐵砧', steps: [drop(3, 30)], triggers: [{ kind: 'checkin' }] },
  { id: '2', name: '水果雨', steps: [{ kind: 'food', item: -1, amount: { mode: 'for_seconds', seconds: 10, per_second: 2 }, damage: 1 }], triggers: [{ kind: 'song_request' }] },
  { id: '3', name: '三連擊', steps: [drop(1), drop(3), drop(0)], triggers: [{ kind: 'reward', reward_id: 'r-pillow', title: '丟枕頭' }] },
  { id: '4', name: '倒地', steps: [{ kind: 'expression', face: 'sorrow' }, { kind: 'action', action: 'confetti' }], triggers: [{ kind: 'health_zero' }] },
]

interactions.push(...grow<Interaction>([], Infinity, (i) => ({ id: `many${i}`, name: name(i), steps: [drop(i % 4)], triggers: [{ kind: 'reward', reward_id: `r-many${i}`, title: name(i) }] })))

export function snapshot() {
  return {
    'avatar.status': [{ payload: status }],
    'avatar.health': [{ payload: { hp: 72 } satisfies Schemas['AvatarHealth'] }],
  }
}

let seconds: ReturnType<typeof setTimeout> | undefined
export default {
  '/api/admin/vtuber-plus': {
    get: () => status,
    put: (_, body) => set({ address: body.address }),
  },
  '/api/admin/vtuber-plus/install-dir': { put: (_, body) => set({ install_dir: body.install_dir }) },
  '/api/admin/vtuber-plus/expression': { put: (_, body) => set({ expression: body.expression }) },
  '/api/admin/avatar/interactions': {
    get: () => interactions,
    post: (_, body) => {
      const added = { ...body, triggers: body.triggers ?? [], id: crypto.randomUUID() }
      interactions = [...interactions, added]
      return added
    },
  },
  '/api/admin/avatar/interactions/{id}': {
    put: (id, body) => {
      const changed = { ...body, triggers: body.triggers ?? [], id }
      interactions = interactions.map((i) => (i.id === id ? changed : i))
      return changed
    },
    delete: (id) => void (interactions = interactions.filter((i) => i.id !== id)),
  },
  '/api/admin/avatar/interactions/test': {
    post: (_, body) => {
      const lasts = body.steps.reduce((n, s) => n + ('amount' in s && s.amount.mode === 'for_seconds' ? s.amount.seconds : 0), 0)
      if (!lasts) return
      clearTimeout(seconds)
      set({ running: body.id ?? null })
      seconds = setTimeout(() => set({ running: null }), lasts * 1000)
    },
  },
  '/api/admin/avatar/interactions/stop': {
    post: () => {
      clearTimeout(seconds)
      set({ running: null })
    },
  },
} satisfies Handlers
