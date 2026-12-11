// 桌面置頂聊天室: the old prototype's settings.
import type { components } from '../../../src/api/schema'
import type { Handlers } from '../../contract'

let look: components['schemas']['ChatWindowLook'] = {
  style: 'obs',
  opacity: 70,
  zoom: 100,
  clickThrough: true,
  show: { time: true, badges: true, firstChat: true, redemptions: true, support: false },
}

export default {
  '/api/admin/chat-window': {
    get: () => look,
    put: (_, body) => {
      look = body
    },
  },
} satisfies Handlers
