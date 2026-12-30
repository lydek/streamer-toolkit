<template>
  <!-- 桌面置頂聊天室: the desktop app's always-on-top window shows this page; read-only, like an overlay. -->
  <!--
    Unlocked, everything but the text moves the window. Tauri drags from a `data-tauri-drag-region` element only when
    it is the one hit, so each area carries it and the text inside stays selectable.
  -->
  <div :class="['win', `style-${look.style}`]" :style="{ '--bg-alpha': look.opacity / 100, zoom: look.zoom / 100 }" data-tauri-drag-region>
    <!-- Only inside the desktop window: elsewhere (a browser, OBS) there is no window to drag or close. -->
    <div v-if="inApp" class="bar" data-tauri-drag-region>
      <button type="button" class="close" :aria-label="t('overlay.chatWindow.close')" @click="close">×</button>
    </div>
    <ol class="lines" data-tauri-drag-region>
      <li v-for="line in lines" :key="line.event.id" :class="line.kind" :style="userColor(line)" data-tauri-drag-region>
        <time v-if="look.show.time" :datetime="line.event.occurredAt">{{ formatClock(line.event.occurredAt) }}</time>
        <template v-if="line.kind === 'chat'">
          <!-- Twitch's badge images; one that fails to load shows its name instead. -->
          <template v-if="look.show.badges">
            <template v-for="badge in badgesOf(line.event, badges)" :key="`${badge.setId}/${badge.id}`">
              <span v-if="failed.has(badge.url)" class="badge">{{ badge.title }}</span>
              <img v-else class="chat-badge-img" data-tauri-drag-region :src="badge.url" :alt="badge.title" :title="badge.title" @error="failed.add(badge.url)" />
            </template>
            <span v-for="role in line.event.payload.customRoles?.slice(0, ROLES_SHOWN)" :key="role.id" class="chat-role" data-tauri-drag-region :style="{ borderColor: role.color }">{{ role.name }}</span>
            <span v-if="(line.event.payload.customRoles?.length ?? 0) > ROLES_SHOWN" class="chat-role" data-tauri-drag-region>+{{ line.event.payload.customRoles!.length - ROLES_SHOWN }}</span>
          </template>
          <b :style="line.event.payload.color ? { color: line.event.payload.color } : undefined">{{ line.event.payload.userName }}</b>
          <span v-if="line.event.source === 'simulation'" class="tag">{{ t('overlay.chatWindow.simulated') }}</span>
          <span v-if="look.show.firstChat && isFirst(line.event)" class="tag">{{ t('overlay.chatWindow.firstChat') }}</span> <span class="text">
            <template v-for="(part, i) in parts(line.event)" :key="i">
              <img v-if="part.url" class="chat-emote" :src="part.url" :alt="part.text" :title="part.text" @error="failed.add(part.url)" />
              <template v-else>{{ part.text }}</template>
            </template>
          </span>
        </template>
        <template v-else>
          <span>{{ itemText(line.event.payload) }}</span>
          <span v-if="line.event.source === 'simulation'" class="tag">{{ t('overlay.chatWindow.simulated') }}</span>
        </template>
      </li>
    </ol>
    <!-- After the list: lines that do not fit go off the top, so this always shows. -->
    <p v-if="status !== 'open'" class="status" role="status" data-tauri-drag-region><span>{{ t(`overlay.status.${status}`) }}</span></p>
  </div>
</template>

<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { computed, onBeforeUnmount, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import type { components } from '../../api/schema'
import { emoteUrl } from '../../emote'
import { alertTitle } from '../alerts/alerts'
import { type BadgeTable, badgeReader, badgesOf } from '../chat/badges'
import { type ChatEvent, type ChatState, type Incoming, MAX_MESSAGES, ROLES_SHOWN, apply } from '../chat/chat'
import { connectOverlaySocket } from '../socket'
import { formatClock } from '../../format'

type Item = components['schemas']['ChatWindowItemEvent']
type Line = { kind: 'chat'; event: ChatEvent } | { kind: 'item'; event: Item }

const { t } = useI18n()
const inApp = '__TAURI_INTERNALS__' in window
const status = ref<'connecting' | 'open' | 'closed'>('connecting')
const state = shallowRef<ChatState>({ messages: [], lastSeq: 0 })
// The defaults until the snapshot brings the saved look.
const look = ref<components['schemas']['ChatWindowLook']>({
  opacity: 70,
  zoom: 100,
  style: 'default',
  show: { time: true, badges: true, firstChat: true, redemptions: true, support: false },
  clickThrough: false,
})
const items = shallowRef<Item[]>([])
/** Messages a later `chat.first` marked 第一次聊天. */
const firsts = reactive(new Set<string>())
/** Emote and badge images that failed to load show their name instead. */
const failed = reactive(new Set<string>())
const FAILED_MAX = 500
const badges = shallowRef<BadgeTable>(new Map())
const readBadges = badgeReader((table) => (badges.value = table))

/** The message's text, each emote as Twitch's image. Viewer text only ever goes in as text. */
function parts({ payload: { text, fragments } }: ChatEvent): { text: string; url?: string }[] {
  if (!fragments?.length) return [{ text }]
  return fragments.map((f) => {
    const url = f.type === 'emote' ? emoteUrl(f.emoteId) : undefined
    return url && !failed.has(url) ? { text: f.text, url } : { text: f.text }
  })
}

/** The viewer's name color on the line, for the bubble's edge. */
const userColor = (line: Line) => (line.kind === 'chat' && line.event.payload.color ? { '--user-color': line.event.payload.color } : undefined)

const isFirst = (m: ChatEvent) => m.payload.firstChat || firsts.has(m.id)

/** Chat, redemptions and subs, cheers and raids in the order they happened; the newest `MAX_MESSAGES`. */
const lines = computed<Line[]>(() => {
  const { redemptions, support } = look.value.show
  const shown = items.value.filter((i) => (i.payload.kind === 'redemption' ? redemptions : support))
  return [
    ...state.value.messages.map((event): Line => ({ kind: 'chat', event })),
    ...shown.map((event): Line => ({ kind: 'item', event })),
  ]
    .sort((a, b) => Date.parse(a.event.occurredAt) - Date.parse(b.event.occurredAt) || a.event.seq - b.event.seq)
    .slice(-MAX_MESSAGES)
})


function itemText(p: Item['payload']): string {
  if (p.kind === 'redemption') {
    return t('overlay.chatWindow.redemption', { name: p.userName ?? '', reward: p.rewardTitle ?? '' })
  }
  return alertTitle({ ...p, kind: p.kind })
}

function receive(msg: Incoming) {
  if (msg.type === 'snapshot') {
    const saved = msg.payload['chat_window.changed']?.at(-1)
    if (saved) look.value = saved.payload
    items.value = (msg.payload['chat_window.item'] ?? []).slice(-MAX_MESSAGES)
    firsts.clear()
    failed.clear()
  } else if (msg.seq > state.value.lastSeq) {
    if (msg.type === 'chat_window.changed') look.value = msg.payload
    if (msg.type === 'chat_window.item') items.value = [...items.value, msg].slice(-MAX_MESSAGES)
    if (msg.type === 'chat.first') {
      // Only what is still listed, or a day-long stream would keep every one.
      for (const id of firsts) if (!state.value.messages.some((m) => m.id === id)) firsts.delete(id)
      firsts.add(msg.payload.messageId)
    }
    // Images that fail again put their own names back.
    if (failed.size > FAILED_MAX) failed.clear()
  }
  const next = apply(state.value, msg)
  // `apply` only counts chat events; this window's own must not be taken twice either.
  state.value = msg.type !== 'snapshot' && msg.seq > next.lastSeq ? { ...next, lastSeq: msg.seq } : next
  if (look.value.show.badges) readBadges(state.value.messages)
}

function close() {
  void getCurrentWindow().close()
}

const stop = connectOverlaySocket<Incoming>('chatwindow', receive, {
  onConnect: () => (status.value = 'connecting'),
  onOpen: () => (status.value = 'open'),
  onClose: () => (status.value = 'closed'),
})
onBeforeUnmount(stop)
</script>

<style>
html,
body {
  height: 100%;
  margin: 0;
  overflow: hidden;
  /* The desktop window is transparent; only .win paints, at the chosen opacity. */
  background: transparent;
}

#app {
  height: 100%;
}

/* The chat can be highlighted, the window's own text cannot. */
.bar,
.tag,
.status {
  user-select: none;
}
</style>

<style scoped>
.win {
  position: relative;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  justify-content: flex-end;
  height: 100%;
  padding: 0.5rem 0.75rem;
  overflow: hidden;
  background: rgb(0 0 0 / var(--bg-alpha));
  color: #fff;
  /* Still readable over a light desktop with the background turned down to nothing. */
  text-shadow: 0 0 2px #000, 0 1px 2px #000;
  font: 0.875rem/1.5 system-ui, 'Microsoft JhengHei UI', sans-serif;
}

.bar {
  position: absolute;
  inset: 0 0 auto;
  display: flex;
  justify-content: flex-end;
  height: 1.75rem;
  background: rgb(0 0 0 / 0.6);
  opacity: 0;
  transition: opacity 0.15s;
  cursor: move;
}

.win:hover .bar,
.bar:focus-within,
:root[data-unlocked] .bar {
  opacity: 1;
}

/* Unlocked from click-through for a moment (the desktop app sets the mark): a frame shows it can be moved. */
:root[data-unlocked] .win {
  outline: 2px solid #38bdf8;
  outline-offset: -2px;
}

.close {
  width: 1.75rem;
  border: 0;
  background: none;
  color: inherit;
  font-size: 1.125rem;
  cursor: pointer;
}

.close:hover,
.close:focus-visible {
  background: #c42b1c;
}

.lines time {
  margin-right: 0.375rem;
  color: #a1a1aa;
  font-variant-numeric: tabular-nums;
}

.badge {
  margin-right: 0.25rem;
  padding: 0 0.375rem;
  border-radius: 6px;
  background: #3f3f46;
  font-size: 0.75rem;
}

.tag {
  margin-left: 0.375rem;
  padding: 0 0.375rem;
  border-radius: 999px;
  background: #0e7490;
  font-size: 0.75rem;
}

.item {
  color: #fca5a5;
}

.status {
  margin: 0.25rem 0 0;
  color: #fcd34d;
}

.lines {
  display: grid;
  /* A one-line (compact) message is cut off rather than widening the list. */
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
  margin: 0;
  padding: 0;
  list-style: none;
  overflow-wrap: anywhere;
}

/*
 * The looks of the built-in chat templates (style.css in each ../chat/templates folder) at the window's size. `default` is the lines as
 * above, with nothing behind them but the window's own opacity.
 */
.style-compact .lines {
  gap: 0;
}

.style-compact li {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.style-compact .chat b::after {
  content: ':';
  color: #fff;
}

.style-bubble .lines {
  justify-items: start;
  gap: 0.5em;
}

.style-bubble li {
  max-width: 90%;
  padding: 0.4em 0.8em;
  border-left: 4px solid var(--user-color, #fff);
  border-radius: 1em;
  background: rgb(0 0 0 / 0.7);
  text-shadow: none;
}

.style-bubble .chat .text {
  display: block;
}
</style>
