<template>
  <!-- Transparent while the module is off, there is no set, or nothing has arrived yet. -->
  <div v-if="src && config" class="stage" :data-animation="config.animation">
    <!-- Keyed by the look, so a change of state plays the animation even when two looks share a picture. -->
    <Transition :name="config.animation">
      <img :key="look" :src="src" alt="" />
    </Transition>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import type { components } from '../../api/schema'
import type { Incoming } from '../chat/chat'

// `/overlay/mic-avatar/`: 跳跳's picture for talking, idle and AFK. Read-only: it gets the set in use
// (`mic-avatar.config`) and the state (`mic-avatar.state`), never the mic levels.
const RETRY_MS = 2000
type Config = components['schemas']['MicConfig']
type Look = 'talking' | 'idle' | 'afk'

const config = ref<Config>()
const look = ref<Look>('idle')
let lastSeq = 0
let ws: WebSocket | undefined
let retry: ReturnType<typeof setTimeout> | undefined
let stopped = false
// Held so the browser keeps the decoded pictures: switching shows no flash.
const preloaded: HTMLImageElement[] = []

const src = computed(() => {
  const c = config.value
  return c?.enabled && c.images ? c.images[look.value] : undefined
})

function show(next: Config | undefined) {
  config.value = next
  preloaded.splice(0, preloaded.length, ...Object.values(next?.images ?? {}).map((url) => Object.assign(new Image(), { src: url })))
}

function receive(msg: Incoming) {
  if (msg.type === 'snapshot') {
    lastSeq = msg.seq
    look.value = msg.payload['mic-avatar.state']?.at(-1)?.payload.state ?? 'idle'
    show(msg.payload['mic-avatar.config']?.at(-1)?.payload)
  } else if (msg.seq > lastSeq) {
    if (msg.type === 'mic-avatar.state') {
      lastSeq = msg.seq
      look.value = msg.payload.state
    } else if (msg.type === 'mic-avatar.config') {
      lastSeq = msg.seq
      show(msg.payload)
    }
  }
}

function connect() {
  ws = new WebSocket(`ws://${location.host}/ws/overlay?kind=mic-avatar`)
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
.stage {
  position: fixed;
  inset: 0;
}

/* Leaves room above for the jump. */
img {
  position: absolute;
  right: 0;
  bottom: 0;
  left: 0;
  width: 100%;
  height: 88%;
  object-fit: contain;
  object-position: center bottom;
}

/* 跳一下: the new picture jumps in; the old one is gone at once. */
.bounce-enter-active {
  animation: jump 0.4s ease-out;
}

@keyframes jump {
  40% {
    transform: translateY(-12%);
  }

  70% {
    transform: translateY(0);
  }

  85% {
    transform: translateY(-3%);
  }
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.25s;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}

.zoom-enter-active,
.zoom-leave-active {
  transition:
    transform 0.2s,
    opacity 0.2s;
  transform-origin: center bottom;
}

.zoom-enter-from,
.zoom-leave-to {
  opacity: 0;
  transform: scale(0.6);
}

.slide-enter-active,
.slide-leave-active {
  transition:
    transform 0.25s,
    opacity 0.25s;
}

.slide-enter-from {
  opacity: 0;
  transform: translateX(40%);
}

.slide-leave-to {
  opacity: 0;
  transform: translateX(-40%);
}

/* 直接切換 has no style: nothing to wait for. */
@media (prefers-reduced-motion: reduce) {
  .bounce-enter-active,
  .fade-enter-active,
  .fade-leave-active,
  .zoom-enter-active,
  .zoom-leave-active,
  .slide-enter-active,
  .slide-leave-active {
    transition: none;
    animation: none;
  }
}
</style>
