<template>
  <TemplatePicker
    ref="picker"
    overlay="chat"
    :ids="BUILT_IN"
    :label="(id) => t(`preview.templates.${id}`)"
    :start="start"
    :on-live="track"
  />
</template>

<script setup lang="ts">
import { useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import type { PreviewBadges } from '../../../src/overlay/chat/badges'
import { type ChatEvent, type ChatState, type Incoming, apply } from '../../../src/overlay/chat/chat'
import { type Schemas, api, client } from '../../../src/admin/api'
import TemplatePicker from '../../../src/admin/TemplatePicker.vue'

type BuiltIn = Exclude<Schemas['ChatTemplate'], 'custom'>

// Keys of a full record, so a template added to the Host's list fails the typecheck until it is listed here.
const BUILT_IN = Object.keys({ default: 0, compact: 0, bubble: 0 } satisfies Record<BuiltIn, 0>) as BuiltIn[]

const { t } = useI18n()
let chat: ChatState = { messages: [], lastSeq: 0 }
// The overlay text size the Host still announces (one release; always none after the upgrade merged it into the
// overlays' appearance); previews start from it too.
let sizeEvent: Schemas['ChatTextSizeEvent'] | undefined
// The overlays' appearance (theme and text size), so a preview looks as the overlay in OBS does.
type Snapshot = Extract<Incoming, { type: 'snapshot' }>
let appearance: Snapshot['payload']['screen.appearance'][number] | undefined
function track(msg: Incoming) {
  chat = apply(chat, msg)
  if (msg.type === 'snapshot') {
    sizeEvent = msg.payload['chat.text_size'].at(-1)
    appearance = msg.payload['screen.appearance']?.at(-1)
  }
  if (msg.type === 'chat.text_size') sizeEvent = msg
  if (msg.type === 'screen.appearance') appearance = msg
}

// The badge images, which the previews cannot read themselves; read once a preview first needs them.
const picker = useTemplateRef('picker')
let badges: PreviewBadges | undefined
let badgesAsked = false
function readBadges() {
  if (badgesAsked) return
  badgesAsked = true
  api(client.GET('/api/admin/chat/badges'))
    .then((list) => {
      // None while signed out.
      if (!list.length) return
      badges = { type: 'preview.badges', payload: list }
      picker.value?.repost()
    })
    // The previews just show no badges.
    .catch(() => {})
}

function sample(n: number, userName: string, color: string | null, text: string, badge?: string): ChatEvent {
  return {
    id: `sample-${n}`,
    type: 'chat.message',
    version: 1,
    seq: 0,
    occurredAt: new Date(0).toISOString(),
    source: 'simulation',
    payload: { userId: `sample-${n}`, userLogin: userName.toLowerCase(), userName, color, text, fragments: [], badges: [], twitchBadges: badge ? [{ setId: badge, id: '1', info: '' }] : [], highlighted: false },
  }
}

/** What a preview starts from: the recent chat, or sample messages while there is none. */
function start(): (Incoming | PreviewBadges)[] {
  readBadges()
  const messages = chat.messages.length
    ? chat.messages
    : [
        // The old file's three messages.
        sample(1, '小魚', '#7dd3fc', '可以點晴天嗎', 'moderator'),
        sample(2, '阿凱', null, '晚安～今天唱什麼'),
        sample(3, '莓莓', '#f9a8d4', '歡迎揪團的大家！', 'vip'),
      ]
  return [{ type: 'snapshot', version: 1, seq: chat.lastSeq, payload: { 'chat.removed': [], 'chat.message': messages, 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': appearance ? [appearance] : [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'chat.text_size': sizeEvent ? [sizeEvent] : [] } }, ...(badges ? [badges] : [])]
}
</script>
