<template>
  <!-- Viewers' words (titles they typed into the list, their names) go in as text only. -->
  <div class="stack">
  <section v-if="queue && (queue.singing || queue.next.length)" class="songs" data-songs>
    <template v-if="queue.singing">
      <h1 class="label">{{ t('overlay.songs.singing') }}</h1>
      <p class="singing">
        <span class="title">{{ queue.singing.title }}</span>
        <span v-if="queue.singing.artist" class="artist">{{ queue.singing.artist }}</span>
        <span v-if="queue.singing.viewer" class="viewer">{{ queue.singing.viewer }}</span>
      </p>
    </template>
    <template v-if="queue.next.length">
      <h2 class="label">{{ t('overlay.songs.next') }}</h2>
      <ol class="next">
        <li v-for="(s, i) in queue.next" :key="i">
          <span class="title">{{ s.title }}</span>
          <span v-if="s.artist" class="artist">{{ s.artist }}</span>
          <span v-if="s.viewer" class="viewer">{{ s.viewer }}</span>
        </li>
      </ol>
    </template>
  </section>
  <p v-if="hint" class="hint" data-hint>{{ hintText(hint) }}</p>
  </div>
</template>

<script setup lang="ts">
import { onBeforeUnmount, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import type { components } from '../../api/schema'
import { followAppearance } from '../appearance'
import type { Incoming } from '../chat/chat'
import { daysAgo, hintText as text } from './hint'

type Queue = components['schemas']['SongsQueuePayload']
type Hint = components['schemas']['SongsHintPayload']

// `/overlay/songs/`: the song being sung and the next ones, as `songs.queue` says; empty with nothing queued.
const RETRY_MS = 2000
/** How long a hint stays. */
const HINT_MS = 8000
const { t } = useI18n()
const queue = shallowRef<Queue>()
// A song chat named that was sung before (`songs.hint`, never in the snapshot); the latest one replaces it.
const hint = shallowRef<Hint>()
let hintTimer: ReturnType<typeof setTimeout> | undefined
const hintText = (h: Hint) => text(t, { title: h.title, days: daysAgo(h.sungAt) })
let lastSeq = 0
let ws: WebSocket | undefined
let retry: ReturnType<typeof setTimeout> | undefined
let stopped = false

// Theme and text size from 畫面工具 (built-in look only).
const appearance = followAppearance()

function receive(msg: Incoming) {
  appearance(msg)
  if (msg.type === 'snapshot') {
    lastSeq = msg.seq
    queue.value = msg.payload['songs.queue']?.at(-1)?.payload
  } else if (msg.type === 'songs.queue' && msg.seq > lastSeq) {
    lastSeq = msg.seq
    queue.value = msg.payload
  } else if (msg.type === 'songs.hint' && msg.seq > lastSeq) {
    lastSeq = msg.seq
    hint.value = msg.payload
    clearTimeout(hintTimer)
    hintTimer = setTimeout(() => (hint.value = undefined), HINT_MS)
  }
}

function connect() {
  ws = new WebSocket(`ws://${location.host}/ws/overlay?kind=songs`)
  ws.onmessage = (e) => receive(JSON.parse(e.data) as Incoming)
  ws.onclose = () => {
    if (!stopped) retry = setTimeout(connect, RETRY_MS)
  }
}

connect()
onBeforeUnmount(() => {
  stopped = true
  clearTimeout(retry)
  clearTimeout(hintTimer)
  ws?.close()
})
</script>

<style>
html,
body {
  margin: 0;
  background: transparent;
}
</style>

<style scoped>
.stack {
  display: inline-grid;
  gap: 0.5rem;
  justify-items: start;
  max-width: 100%;
}

.songs {
  display: inline-grid;
  gap: 0.375rem;
  min-width: 16rem;
  box-sizing: border-box;
  padding: 0.75rem 1rem;
  border-radius: 0.75rem;
  background: var(--ov-bg, rgb(0 0 0 / 70%));
  color: var(--ov-fg, #fff);
  font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif;
  font-size: calc(1.125rem * var(--ov-scale, 1));
  text-shadow: var(--ov-shadow, 0 1px 2px rgb(0 0 0 / 60%));
}

.label {
  margin: 0;
  font-size: calc(0.875rem * var(--ov-scale, 1));
  color: var(--ov-accent, #ffd54f);
}

.singing {
  margin: 0;
  font-size: calc(1.375rem * var(--ov-scale, 1));
}

.singing .title {
  font-weight: 700;
}

.next {
  display: grid;
  gap: 0.25rem;
  margin: 0;
  padding-left: 1.5em;
}

.title,
.artist,
.viewer {
  overflow-wrap: anywhere;
}

.artist::before {
  content: ' · ';
}

.artist,
.viewer {
  opacity: 0.75;
}

.viewer {
  margin-left: 0.5em;
  font-size: 0.8em;
}

.hint {
  display: inline-flex;
  align-items: center;
  gap: 0.5em;
  margin: 0;
  padding: 0.375em 0.75em;
  border-radius: 999px;
  background: var(--ov-bg, rgb(0 0 0 / 70%));
  color: var(--ov-fg, #fff);
  font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif;
  font-size: calc(1rem * var(--ov-scale, 1));
  text-shadow: var(--ov-shadow, 0 1px 2px rgb(0 0 0 / 60%));
  overflow-wrap: anywhere;
}

/* Overlays load no icon font. */
.hint::before {
  content: '♪';
}
</style>
