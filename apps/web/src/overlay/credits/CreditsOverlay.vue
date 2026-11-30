<template>
  <div v-if="show" :key="show.id" class="credits" :class="show.mode" data-credits>
    <!-- A background the Host picked at random; without one the plain color shows. -->
    <img v-if="show.background" class="bg" :src="show.background" alt="" />
    <div class="roll" :style="{ animationDuration: `${seconds}s` }" @animationend="show = undefined">
      <h1 v-if="show.mode === 'end'" class="title">{{ t('overlay.credits.title') }}</h1>
      <section v-for="k in kinds" :key="k">
        <h2>{{ t(`overlay.credits.kinds.${k}`) }}</h2>
        <!-- Viewer names as text only. -->
        <p v-for="(c, i) in show.credits[k]" :key="i" class="name">
          {{ c.name }}<small v-if="c.value != null">{{ t(`overlay.credits.values.${k}`, { n: c.value.toLocaleString() }) }}</small>
        </p>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import type { components } from '../../api/schema'
import type { Incoming } from '../chat/chat'

type Play = components['schemas']['CreditsPlayPayload'] & { id: string }

// `/overlay/credits/`: plays the list once each time the Host says so (感謝名單 or 片尾名單), then shows nothing.
const RETRY_MS = 2000
const KINDS = ['raids', 'subs', 'bits', 'follows', 'redemptions', 'songs', 'chatters'] as const
/** Seconds to roll: a moment to start, then this long per line, and never longer than the cap. */
const START_S = 6
const LINE_S = 0.8
const MAX_S = 180

const { t } = useI18n()
const show = shallowRef<Play>()
const kinds = computed(() => KINDS.filter((k) => show.value?.credits[k].length))
const seconds = computed(() => {
  const lines = kinds.value.reduce((n, k) => n + 2 + show.value!.credits[k].length, 0)
  return Math.min(MAX_S, START_S + lines * LINE_S)
})
let lastSeq = 0
let ws: WebSocket | undefined
let retry: ReturnType<typeof setTimeout> | undefined
let stopped = false

function receive(msg: Incoming) {
  if (msg.type === 'snapshot') {
    // Back after missing events: a stop may have been one of them, and snapshots do not keep it, so stop playing.
    if (msg.seq !== lastSeq) show.value = undefined
    lastSeq = msg.seq
  } else if (msg.seq <= lastSeq) return
  else {
    lastSeq = msg.seq
    if (msg.type === 'credits.play') show.value = { ...msg.payload, id: msg.id }
    // The emergency stop clears every overlay.
    else if (msg.type === 'presentation.stopped') show.value = undefined
  }
}

function connect() {
  ws = new WebSocket(`ws://${location.host}/ws/overlay?kind=credits`)
  ws.onmessage = (e) => receive(JSON.parse(e.data) as Incoming)
  ws.onclose = () => {
    if (!stopped) retry = setTimeout(connect, RETRY_MS)
  }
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
  margin: 0;
  overflow: hidden;
  background: transparent;
}
</style>

<style scoped>
.credits {
  position: fixed;
  inset: 0 0 0 auto;
  width: 32rem;
  overflow: hidden;
  background: rgb(0 0 0 / 70%);
  color: #fff;
  font-family: system-ui, sans-serif;
  text-align: center;
}

.credits.end {
  inset: 0;
  width: auto;
  background: #111;
}

.bg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  opacity: 0.5;
}

.roll {
  position: absolute;
  inset-inline: 0;
  top: 100%;
  padding: 0 2rem;
  animation-name: roll;
  animation-timing-function: linear;
  animation-fill-mode: forwards;
}

@keyframes roll {
  to {
    transform: translateY(calc(-100% - 100vh));
  }
}

.title {
  margin: 0 0 3rem;
  font-size: 3.5rem;
}

section {
  margin-bottom: 2.5rem;
}

h2 {
  margin: 0 0 0.75rem;
  color: #d8b7ff;
  font-size: 1.5rem;
}

.name {
  margin: 0.25rem 0;
  font-size: 1.25rem;
}

.end h2 {
  font-size: 2.25rem;
}

.end .name {
  font-size: 1.75rem;
}

small {
  margin-inline-start: 0.5em;
  opacity: 0.7;
  font-size: 0.8em;
}
</style>
