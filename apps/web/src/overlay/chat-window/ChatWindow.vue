<template>
  <!-- 桌面置頂聊天室: the desktop app's always-on-top window shows this page; read-only, like an overlay. -->
  <div class="win" :style="{ '--bg-alpha': look.opacity / 100, zoom: look.zoom / 100 }">
    <!-- Only inside the desktop window: elsewhere (a browser, OBS) there is no window to drag or close. -->
    <div v-if="inApp" class="bar" data-tauri-drag-region>
      <button type="button" class="close" :aria-label="t('overlay.chatWindow.close')" @click="close">×</button>
    </div>
    <p v-if="status !== 'open'" class="status" role="status">{{ t(`overlay.status.${status}`) }}</p>
    <ol class="lines">
      <li v-for="m in state.messages" :key="m.id">
        <b :style="m.payload.color ? { color: m.payload.color } : undefined">{{ m.payload.userName }}</b> <span>
          <template v-for="(part, i) in parts(m)" :key="i">
            <img v-if="part.url" class="chat-emote" :src="part.url" :alt="part.text" :title="part.text" @error="failed.add(part.url)" />
            <template v-else>{{ part.text }}</template>
          </template>
        </span>
      </li>
    </ol>
  </div>
</template>

<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { onBeforeUnmount, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import type { components } from '../../api/schema'
import { emoteUrl } from '../../emote'
import { type ChatEvent, type ChatState, type Incoming, apply } from '../chat/chat'

const RETRY_MS = 2000

const { t } = useI18n()
const inApp = '__TAURI_INTERNALS__' in window
const status = ref<'connecting' | 'open' | 'closed'>('connecting')
const state = shallowRef<ChatState>({ messages: [], lastSeq: 0 })
// The defaults until the snapshot brings the saved look.
const look = ref<components['schemas']['ChatWindowLook']>({ opacity: 70, zoom: 100 })
/** Emote images that failed to load show their name instead. */
const failed = reactive(new Set<string>())
let ws: WebSocket | undefined
let retry: ReturnType<typeof setTimeout> | undefined
let stopped = false

/** The message's text, each emote as Twitch's image. Viewer text only ever goes in as text. */
function parts({ payload: { text, fragments } }: ChatEvent): { text: string; url?: string }[] {
  if (!fragments?.length) return [{ text }]
  return fragments.map((f) => {
    const url = f.type === 'emote' ? emoteUrl(f.emoteId) : undefined
    return url && !failed.has(url) ? { text: f.text, url } : { text: f.text }
  })
}

function receive(msg: Incoming) {
  if (msg.type === 'snapshot') {
    const saved = msg.payload['chat_window.changed']?.at(-1)
    if (saved) look.value = saved.payload
  }
  if (msg.type === 'chat_window.changed') look.value = msg.payload
  state.value = apply(state.value, msg)
}

function connect() {
  status.value = 'connecting'
  ws = new WebSocket(`ws://${location.host}/ws/overlay?kind=chatwindow`)
  ws.onopen = () => (status.value = 'open')
  ws.onmessage = (e) => receive(JSON.parse(e.data) as Incoming)
  ws.onclose = () => {
    status.value = 'closed'
    if (!stopped) retry = setTimeout(connect, RETRY_MS)
  }
}

function close() {
  void getCurrentWindow().close()
}

connect()
onBeforeUnmount(() => {
  stopped = true
  clearTimeout(retry)
  ws?.close()
})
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
.bar:focus-within {
  opacity: 1;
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

.status {
  margin: 0 0 0.25rem;
  color: #fcd34d;
}

.lines {
  display: grid;
  gap: 0.25rem;
  margin: 0;
  padding: 0;
  list-style: none;
  overflow-wrap: anywhere;
}
</style>
