// 模式: the old file's three modes, on the fake scenes' names.
import type { Handlers } from '../../contract'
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
  },
  { id: 'break', name: '休息', icon: 'moon', scene: '休息中', sources: [], audio: [{ input: '麥克風', volume_db: null }], music: null },
]
let next = 0

export default {
  '/api/admin/modes': {
    get: () => ({ modes }),
    put: (_id, body) => ({ modes: (modes = body.map((m) => ({ ...m, id: m.id || `mode-${++next}` }))) }),
  },
} satisfies Handlers
