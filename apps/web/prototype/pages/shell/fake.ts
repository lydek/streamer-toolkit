// 模式: the old file's three modes, on the fake scenes' names.
import type { Handlers } from '../../contract'
import { publish } from '../../world'
import { grow, line, name } from '../../many'
import type { components } from '../../../src/api/schema'

type S = components['schemas']
let modes: S['Mode'][] = [
  {
    id: 'sing',
    name: '唱歌',
    icon: 'microphone',
    scene: '唱歌',
    sources: [
      { group: null, name: '聊天室 Overlay', shown: true },
      { group: null, name: '警語 Overlay', shown: false },
    ],
    audio: [
      { input: '麥克風', volume_db: 0 },
      { input: '桌面音訊', volume_db: -12 },
    ],
    music: { action: 'stop' },
    break_card: null,
    chat: '開始唱歌囉！可以點歌了',
    clips: 'pause',
    rewards: null,
  },
  {
    id: 'chat',
    name: '聊天',
    icon: 'comments',
    scene: '聊天',
    // A source the scene no longer has, to show how it is flagged.
    sources: [{ group: null, name: '角色貼紙', shown: true }],
    audio: [],
    music: { action: 'play', playlist: 'lofi', name: '聊天時段' },
    break_card: { action: 'hide' },
    chat: null,
    clips: null,
    rewards: 'pause',
  },
  { id: 'break', name: '休息', icon: 'moon', scene: '休息中', sources: [], audio: [{ input: '麥克風', volume_db: null }], music: null, break_card: { action: 'show', minutes: 10 }, chat: '休息一下，馬上回來', clips: null, rewards: null },
]
// Eight already wraps the app bar; more would cover every other page's list.
modes = grow(modes, 8,(i) => ({ ...modes[2]!, id: `many-${i}`, name: name(i), chat: line(i) }))
let next = 0
let active: string | null = 'sing'
const answer = () => ({ modes, active })
const changed = () => publish('modes.changed', {})

export default {
  '/api/admin/modes': {
    get: answer,
    put: (_id, body) => {
      modes = body.map((m) => ({ ...m, id: m.id || `mode-${++next}` }))
      changed()
      return answer()
    },
  },
  '/api/admin/modes/{id}/apply': {
    post: (id) => {
      active = id
      changed()
      return { failed: id === 'chat' ? [{ step: 'source', name: '角色貼紙', code: 'obs.not_found' }] : [] }
    },
  },
} satisfies Handlers
