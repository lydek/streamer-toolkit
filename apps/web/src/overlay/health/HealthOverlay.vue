<template>
  <!-- Nothing without a number: no folder set, the feature off, or hp.txt unreadable. -->
  <div v-if="hp != null" class="health" data-health>
    <div class="bar" role="meter" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="hp"><i :style="{ transform: `scaleX(${hp / 100})` }"></i></div>
    <b>{{ hp }} / 100</b>
  </div>
</template>

<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { followAppearance } from '../appearance'
import type { Incoming } from '../chat/chat'

// `/overlay/health/`: VTuber Plus's health, as the Host reads it from hp.txt.
const RETRY_MS = 2000
const hp = ref<number | null>()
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
    hp.value = msg.payload['avatar.health']?.at(-1)?.payload.hp
  } else if (msg.type === 'avatar.health' && msg.seq > lastSeq) {
    lastSeq = msg.seq
    hp.value = msg.payload.hp
  }
}

function connect() {
  ws = new WebSocket(`ws://${location.host}/ws/overlay?kind=health`)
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
  background: transparent;
}
</style>

<style scoped>
.health {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  padding: 0.5rem;
  font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif;
  font-size: calc(1.5rem * var(--ov-scale, 1));
  font-variant-numeric: tabular-nums;
  color: var(--ov-fg, #fff);
  text-shadow: var(--ov-shadow, 0 2px 4px rgb(0 0 0 / 80%));
}

.bar {
  flex: 1;
  height: 1.25rem;
  overflow: hidden;
  border-radius: 999px;
  background: rgb(0 0 0 / 45%);
}

.bar i {
  display: block;
  height: 100%;
  background: #4ade80;
  transform-origin: left;
  transition: transform 0.12s;
}
</style>
