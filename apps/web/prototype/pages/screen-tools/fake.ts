// 休息卡片、警語、Overlay 外觀.
import type { components } from '../../../src/api/schema'
import type { Handlers } from '../../contract'
import { publish } from '../../world'

type Schemas = components['schemas']

let card: Schemas['BreakPayload'] = { shown: false, mode: 'minutes', minutes: 10, untilTime: '21:30', text: '休息一下，馬上回來', endText: '馬上回來' }
const cardChanged = (next: Partial<Schemas['BreakPayload']>) => {
  card = { ...card, ...next }
  publish('screen.break', card)
  return card
}

let warnings: Schemas['WarningsPayload'] = {
  chatOverlay: true, chatOverlayDown: false, mic: true, micInput: '麥克風（USB Audio）', micMissing: false, micSeconds: 30, twitch: false, twitchDown: false,
}
let appearance: Schemas['AppearancePayload'] = { theme: 'dark', textSize: 100 }

export const snapshot = () => ({
  'screen.break': [{ payload: card }],
  'screen.warnings': [{ payload: warnings }],
  'screen.appearance': [{ payload: appearance }],
})

export default {
  '/api/admin/screen-tools/break': {
    get: () => card,
    put: (_id, body) => cardChanged({ text: body.text, endText: body.end_text, mode: body.mode, minutes: body.minutes, untilTime: body.until_time }),
  },
  '/api/admin/screen-tools/break/show': {
    post: (_id, body) => {
      const until = new Date()
      const [h, m] = (body.until ?? '').split(':').map(Number)
      if (body.until) until.setHours(h, m, 0, 0)
      else until.setMinutes(until.getMinutes() + (body.minutes ?? card.minutes))
      return cardChanged({ shown: true, endsAt: until.toISOString() })
    },
  },
  '/api/admin/screen-tools/break/hide': { post: () => cardChanged({ shown: false, endsAt: null }) },
  '/api/admin/screen-tools/warnings': {
    get: () => warnings,
    put: (_id, body) => {
      warnings = {
        ...warnings, chatOverlay: body.chat_overlay, mic: body.mic, micInput: body.mic_input, micSeconds: body.mic_seconds, twitch: body.twitch,
      }
      publish('screen.warnings', warnings)
      return warnings
    },
  },
  '/api/admin/screen-tools/appearance': {
    get: () => appearance,
    put: (_id, body) => {
      appearance = body
      publish('screen.appearance', appearance)
      return appearance
    },
  },
} satisfies Handlers
