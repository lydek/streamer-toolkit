<template>
  <main class="remote">
    <h1 class="sr-only">{{ t('title') }}</h1>
    <p v-if="phase === 'loading'" class="muted" role="status">{{ reconnecting ? t('reconnecting') : t('loading') }}</p>

    <!-- Not paired: only this shows. The code is typed, never put in the URL. -->
    <form v-else-if="phase === 'pair'" class="card" aria-labelledby="pair-title" @submit.prevent="pair">
      <h2 id="pair-title">{{ t('pair.title') }}</h2>
      <p v-if="revoked" class="error" role="alert">{{ t('pair.revoked') }}</p>
      <div class="row">
        <label for="code">{{ t('pair.code') }}</label>
        <!-- maxlength is one more than the digits: room for the space in "1234 5678". -->
        <input
          id="code"
          v-model="code"
          inputmode="numeric"
          autocomplete="one-time-code"
          :maxlength="limits.console.codeDigits + 1"
          :placeholder="t('pair.codePlaceholder', { digits: limits.console.codeDigits })"
          :aria-invalid="codeError ? true : undefined"
          aria-describedby="code-error code-help"
          required
        />
        <span id="code-error" class="error" role="alert">{{ codeError }}</span>
      </div>
      <div class="row">
        <label for="name">{{ t('pair.name') }}</label>
        <input
          id="name"
          v-model="name"
          :maxlength="limits.console.deviceNameMax"
          :aria-invalid="nameError ? true : undefined"
          aria-describedby="name-error"
          required
        />
        <span id="name-error" class="error" role="alert">{{ nameError }}</span>
      </div>
      <p id="code-help" class="muted">{{ t('pair.codeHelp') }}</p>
      <button class="primary" type="submit" :disabled="busy">{{ t('pair.submit') }}</button>
    </form>

    <!-- Paired: what a stream needs at hand. -->
    <template v-else>
      <p v-if="reconnecting" class="banner" role="status">{{ t('reconnecting') }}</p>
      <div class="chips">
        <span class="chip" :class="{ ok: live.twitchOn }"><span aria-hidden="true">{{ live.twitchOn ? '✓' : '✕' }}</span><span>{{ t(live.twitchOn ? 'status.twitchOn' : 'status.twitchOff') }}</span></span>
        <span class="chip" :class="{ ok: live.obsOn }"><span aria-hidden="true">{{ live.obsOn ? '✓' : '✕' }}</span><span>{{ t(live.obsOn ? 'status.obsOn' : 'status.obsOff') }}</span></span>
        <span class="chip" :class="{ live: isLive }"><span aria-hidden="true">●</span><span>{{ isLive ? t('status.live', { time: liveFor }) : t('status.offline') }}</span></span>
      </div>

      <section class="card" aria-labelledby="q-title">
        <h2 id="q-title">{{ t('queue.title') }}</h2>
        <p class="muted">{{ queueText }}</p>
        <div class="buttons">
          <button type="button" :disabled="busy" @click="act('POST', '/api/console/queue/skip', undefined, t('queue.skipped'))">{{ t('queue.skip') }}</button>
          <button type="button" class="danger" :disabled="stopping" @click="stopNow">{{ t('queue.stop') }}</button>
        </div>
      </section>

      <section class="card" aria-labelledby="scene-title">
        <h2 id="scene-title">{{ t('scenes.title') }}</h2>
        <p v-if="live.obs?.scene" class="muted">{{ t('scenes.current', { scene: live.obs.scene }) }}</p>
        <div v-if="live.obs?.scenes.length" class="buttons">
          <button
            v-for="s in live.obs.scenes"
            :key="s.name"
            type="button"
            :class="{ primary: s.name === live.obs.scene }"
            :aria-pressed="s.name === live.obs.scene"
            :disabled="busy || !live.obsOn"
            :aria-describedby="live.obsOn ? undefined : 'scenes-off'"
            @click="act('PUT', '/api/console/obs/scene', { scene: s.name })"
          >
            {{ s.name }}
          </button>
        </div>
        <p v-if="!live.obsOn" id="scenes-off" class="muted">{{ t('scenes.obsDown') }}</p>
        <p v-else-if="!live.obs?.scenes.length" class="muted">{{ t('scenes.none') }}</p>
      </section>

      <section class="card" aria-labelledby="sound-title">
        <h2 id="sound-title" ref="soundTitle" tabindex="-1">{{ t('sounds.title') }}</h2>
        <div class="buttons">
          <button v-for="s in sounds" :key="s.id" type="button" :disabled="busy" @click="act('POST', `/api/console/sounds/${encodeURIComponent(s.id)}/play`)">{{ s.label }}</button>
          <button type="button" class="text" :disabled="busy" @click="act('POST', '/api/console/sounds/stop')">{{ t('sounds.stop') }}</button>
        </div>
        <p v-if="soundsFailed" class="muted" role="alert">
          {{ t('sounds.failed') }}
          <button ref="soundRetry" type="button" class="text" @click="loadSounds">{{ t('sounds.retry') }}</button>
        </p>
        <p v-else-if="soundsFailed === false && !sounds.length" class="muted">{{ t('sounds.none') }}</p>
      </section>

      <section class="card" aria-labelledby="music-title">
        <h2 id="music-title">{{ t('music.title') }}</h2>
        <p class="muted">{{ live.bgm?.track?.title ?? t('music.idle') }}</p>
        <div class="buttons">
          <button type="button" :disabled="busy || !live.bgm?.playlist" @click="act('POST', '/api/console/music/player', { action: playing ? 'pause' : 'play' })">{{ t(playing ? 'music.pause' : 'music.play') }}</button>
          <button type="button" :disabled="busy || !live.bgm?.playlist" @click="act('POST', '/api/console/music/player', { action: 'next' })">{{ t('music.next') }}</button>
        </div>
      </section>

      <section class="card" aria-labelledby="count-title">
        <h2 id="count-title">{{ t('counters.title') }}</h2>
        <ul v-if="live.counters.length" class="rows">
          <li v-for="c in live.counters" :key="c.id">
            <span class="grow">{{ c.name }}</span>
            <b class="num">{{ c.value }}</b>
            <button type="button" :aria-label="t('counters.addLabel', { name: c.name })" :disabled="busy" @click="act('POST', `/api/console/counters/${encodeURIComponent(c.id)}/add`, { delta: 1 })">{{ t('counters.add') }}</button>
          </li>
        </ul>
        <p v-else class="muted">{{ t('counters.none') }}</p>
      </section>

      <section class="card" aria-labelledby="marathon-title">
        <h2 id="marathon-title">{{ t('marathon.title') }}</h2>
        <p class="muted">{{ marathonOn ? t('marathon.left', { time: marathonLeft }) : t('marathon.off') }}</p>
        <div class="buttons">
          <button type="button" :disabled="busy || !marathonOn" @click="act('POST', '/api/console/counters/marathon/pause', { paused: !live.marathon?.payload.paused })">{{ t(live.marathon?.payload.paused ? 'marathon.resume' : 'marathon.pause') }}</button>
          <button type="button" :disabled="busy || !marathonOn" @click="act('POST', '/api/console/counters/marathon/add', { minutes: 5 })">{{ t('marathon.add') }}</button>
        </div>
      </section>

      <section class="card row-card" aria-labelledby="break-title">
        <h2 id="break-title">{{ t('break.title') }}</h2>
        <label class="switch">
          <input type="checkbox" role="switch" :checked="live.breakCard?.shown ?? false" :disabled="busy" :aria-label="t('break.toggle')" @change="toggleBreak($event)" />
          <span aria-hidden="true"></span>
        </label>
      </section>

      <section class="card" aria-labelledby="chat-title">
        <h2 id="chat-title">{{ t('chat.title') }}</h2>
        <ul ref="chatList" class="chat" role="log" aria-labelledby="chat-title" @scroll="atEnd = isAtEnd()">
          <li v-for="m in live.chat" :key="m.id"><b>{{ m.payload.userName }}</b> <span v-if="m.source === 'simulation'" class="tag">{{ t('chat.simulated') }}</span> {{ m.payload.text }}</li>
        </ul>
        <p v-if="!live.chat.length" class="muted">{{ t('chat.empty') }}</p>
        <form class="say" @submit.prevent="sayInChat">
          <input v-model="message" :aria-label="t('chat.say')" :placeholder="t('chat.placeholder')" :maxlength="limits.chat.messageMax" :disabled="!live.twitchOn" :aria-describedby="live.twitchOn ? undefined : 'chat-off'" />
          <button class="primary" type="submit" :disabled="sending || !live.twitchOn || !message.trim()">{{ t('chat.send') }}</button>
        </form>
        <p v-if="!live.twitchOn" id="chat-off" class="muted">{{ t('chat.twitchDown') }}</p>
      </section>
    </template>

    <p class="notice" role="status">{{ notice }}</p>
    <!-- A new element each time: the same words again would not be read out. -->
    <p v-if="failure" :key="failures" class="notice error" role="alert">{{ failure }}</p>
  </main>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, useTemplateRef, watch } from 'vue'
import limits from '../api/limits.json'
import type { components } from '../api/schema'
import { remainingMs } from '../overlay/marathon/marathon'
import { ConsoleError, applyLive, call, emptyLive, errorText, nextAt, playingText, t } from './console'
import { durationText } from '../clock'
import { WS_RETRY_MS } from '../overlay/socket'

type Sound = components['schemas']['Sound']


const phase = ref<'loading' | 'pair' | 'paired'>('loading')
const revoked = ref(false)
const reconnecting = ref(false)
const busy = ref(false)
/** Their own waits: the emergency stop and a chat message (which waits on Twitch) never hold the other buttons. */
const stopping = ref(false)
const sending = ref(false)
const notice = ref('')
const failure = ref('')
const failures = ref(0)
const code = ref('')
const name = ref(t('pair.defaultName'))
const codeError = ref('')
const nameError = ref('')
const message = ref('')
const live = shallowRef(emptyLive())
const chatList = ref<HTMLElement>()
// The newest message stays in view, unless the reader scrolled up to an older one.
function isAtEnd() {
  const list = chatList.value
  // A few pixels of slack for zoomed screens.
  return !list || list.scrollHeight - list.scrollTop - list.clientHeight <= 4
}
function toEnd() {
  if (chatList.value) chatList.value.scrollTop = chatList.value.scrollHeight
}
watch(
  () => live.value.chat,
  async () => {
    // Measured before the new line is drawn.
    if (!isAtEnd()) return
    await nextTick()
    toEnd()
  },
)
// A narrower window wraps the lines, so the end moves away by itself: only the last scroll says where the reader was.
let atEnd = true
const resized = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(() => atEnd && toEnd())
watch(chatList, (list) => {
  resized?.disconnect()
  atEnd = true
  if (list) resized?.observe(list)
})
const sounds = ref<Sound[]>([])
/** Whether the last read of the sounds failed; `undefined` before the first answer. */
const soundsFailed = ref<boolean>()
const now = ref(Date.now())
let socket: WebSocket | undefined
let retry: ReturnType<typeof setTimeout> | undefined
// When a closed socket last made the console check at once.
let quickAt = -Infinity
let noticeTimer: ReturnType<typeof setTimeout> | undefined
const clock = setInterval(() => (now.value = Date.now()), 1000)

const isLive = computed(() => live.value.stream?.state === 'live')
const liveFor = computed(() => {
  const started = live.value.stream?.startedAt
  return started ? durationText(now.value - Date.parse(started)) : ''
})
const playing = computed(() => live.value.bgm?.state === 'playing')
const marathonOn = computed(() => !!(live.value.marathon?.payload.running || live.value.marathon?.payload.paused))
const marathonLeft = computed(() => {
  const m = live.value.marathon
  return m ? durationText(remainingMs(m.payload, m.occurredAt, now.value)) : ''
})
const queueText = computed(() => {
  const queues = live.value.queues ?? []
  const playing = queues.flatMap((q) => (q.current ? [playingText(q.current.subject)] : []))
  if (!playing.length) return t('queue.empty')
  const parts = [t('queue.playing', { what: playing.join(t('listSeparator')) })]
  const waiting = queues.reduce((n, q) => n + q.waiting.length, 0)
  if (waiting) parts.push(t('queue.waiting', { n: waiting }))
  return parts.join(' · ')
})

/** Says how an action went. A failure stays as long as the admin window's error toasts and can be copied. */
function tell(text: string, failed = false) {
  notice.value = failed ? '' : text
  failure.value = failed ? text : ''
  if (failed) failures.value++
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => (notice.value = failure.value = ''), failed ? 8000 : 4000)
}

function stopSocket() {
  if (!socket) return
  socket.onclose = null
  socket.close()
  socket = undefined
}

/** Asks whether this device is paired; then connects, shows the pairing form, or tries again. */
async function check() {
  clearTimeout(retry)
  try {
    await call('GET', '/api/console/session')
    phase.value = 'paired'
    revoked.value = false
    connect()
    void loadSounds()
  } catch (e) {
    if (e instanceof ConsoleError && e.status === 401) {
      // Paired before and refused now: revoked, which the form says.
      if (phase.value === 'paired') revoked.value = true
      stopSocket()
      reconnecting.value = false
      phase.value = 'pair'
      return
    }
    // The toolkit is closed or the console moving: keep what is shown and try again.
    if (phase.value !== 'pair') reconnecting.value = true
    retry = setTimeout(check, WS_RETRY_MS)
  }
}

function connect() {
  stopSocket()
  const ws = new WebSocket(`ws://${location.host}/ws/console`)
  socket = ws
  let heard = false
  ws.onmessage = (e) => {
    heard = true
    reconnecting.value = false
    live.value = applyLive(live.value, JSON.parse(e.data))
  }
  // Closed by the Host (revoked, switched off, moved) or the network: find out which.
  ws.onclose = () => {
    socket = undefined
    reconnecting.value = true
    // At once, so a revoked device says so. One that never answered, or a second close within WS_RETRY_MS, waits, or it
    // would reconnect in a tight loop.
    if (heard && Date.now() - quickAt >= WS_RETRY_MS) {
      quickAt = Date.now()
      void check()
    } else retry = setTimeout(check, WS_RETRY_MS)
  }
}

// A reconnect and 重試 can read at the same time: only the newest answer counts.
let soundReads = 0
async function loadSounds() {
  const read = ++soundReads
  try {
    const now = (await call<{ sounds: Sound[] }>('GET', '/api/console/sounds')).sounds
    if (read !== soundReads) return
    sounds.value = now
    soundsFailed.value = false
  } catch {
    // The sounds read before stay; the next connect reads them again.
    if (read === soundReads) soundsFailed.value = true
  }
}
// 重試 leaves with its line once the sounds are there: the focus it had goes to the heading above them.
const soundTitle = useTemplateRef('soundTitle')
const soundRetry = useTemplateRef('soundRetry')
watch(soundsFailed, async () => {
  if (!soundRetry.value || document.activeElement !== soundRetry.value) return
  await nextTick()
  soundTitle.value?.focus()
})

async function pair() {
  codeError.value = nameError.value = ''
  busy.value = true
  try {
    await call('POST', '/pair', { code: code.value, name: name.value })
    code.value = ''
    await check()
  } catch (e) {
    const failed = e instanceof ConsoleError ? e.code : ''
    if (failed === 'console.name_invalid') nameError.value = t('pair.nameInvalid', { max: limits.console.deviceNameMax })
    else if (failed === 'console.devices_full') codeError.value = t('pair.full', { max: limits.console.maxDevices })
    else if (failed === 'console.pair_failed') codeError.value = t('pair.failed')
    else codeError.value = t('pair.unreachable')
  } finally {
    busy.value = false
  }
}

/** Sends an action; says what went wrong. Whether it went through. */
async function send(method: 'POST' | 'PUT', path: string, body?: unknown, done?: string): Promise<boolean> {
  try {
    await call(method, path, body)
    if (done) tell(done)
    // What failed before is over; what was done before stays its time.
    else failure.value = ''
    return true
  } catch (e) {
    if (e instanceof ConsoleError && e.status === 401) void check()
    else tell(e instanceof ConsoleError ? errorText(e.code) : t('pair.unreachable'), true)
    return false
  }
}

async function act(method: 'POST' | 'PUT', path: string, body?: unknown, done?: string): Promise<boolean> {
  busy.value = true
  try {
    return await send(method, path, body, done)
  } finally {
    busy.value = false
  }
}

async function stopNow() {
  stopping.value = true
  try {
    await send('POST', '/api/console/queue/stop', undefined, t('queue.stopped'))
  } finally {
    stopping.value = false
  }
}

async function toggleBreak(e: Event) {
  const box = e.target as HTMLInputElement
  const card = live.value.breakCard
  const until = card?.mode === 'until' && card.untilTime ? nextAt(card.untilTime) : undefined
  const done = card?.shown
    ? await act('POST', '/api/console/screen-tools/break/hide')
    : await act('POST', '/api/console/screen-tools/break/show', until ? { until } : { minutes: card?.minutes ?? 10 })
  // Failed: back to what the overlay shows (the bound value did not change, so Vue would not put it back).
  if (!done) box.checked = live.value.breakCard?.shown ?? false
}

async function sayInChat() {
  const text = message.value.trim()
  if (!text) return
  sending.value = true
  try {
    if (await send('POST', '/api/console/chat/send', { text })) message.value = ''
  } finally {
    sending.value = false
  }
}

onBeforeUnmount(() => {
  resized?.disconnect()
  clearInterval(clock)
  clearTimeout(retry)
  clearTimeout(noticeTimer)
  stopSocket()
})

void check()
</script>
