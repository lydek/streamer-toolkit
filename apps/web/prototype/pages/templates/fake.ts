// The overlays' built-in template choice. The streamer's own templates live in the prototype only (template-editor/store.ts).
import type { Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'

type S = components['schemas']
let chat: S['ChatTemplate'] = 'default'
let alerts: S['AlertTemplate'] = 'default'

export default {
  '/api/admin/templates/chat': {
    get: () => ({ selected: chat, error: null }),
    put: (_id, body) => void (chat = body.selected),
  },
  '/api/admin/templates/alerts': {
    get: () => ({ selected: alerts }),
    put: (_id, body) => void (alerts = body.selected),
  },
} satisfies Handlers
