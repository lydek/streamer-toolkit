<template>
  <!-- While a `marathon.test` value shows, the real countdown waits behind it. -->
  <div v-if="testMs !== undefined" class="timer test" data-marathon-test>{{ clockText(testMs) }}</div>
  <div v-else-if="text" class="timer" :class="{ paused: !running }" data-marathon>{{ text }}</div>
</template>

<script setup lang="ts">
import { followAppearance } from '../appearance'
import { computed, onBeforeUnmount, ref, shallowRef } from 'vue'
import { clockText } from '../../clock'
import type { Incoming } from '../chat/chat'
import { connectOverlaySocket } from '../socket'
import { type Marathon, remainingMs } from './marathon'
import { tickWhile } from '../tick'

// `/overlay/marathon/`: the sub marathon countdown, as the Host's clock says.
// How long a `marathon.test` time stays; another one starts the time again.
const TEST_MS = 3000
const testMs = ref<number>()
let hideTest: ReturnType<typeof setTimeout> | undefined
const latest = shallowRef<{ payload: Marathon; occurredAt: string }>()
const now = ref(Date.now())
const running = computed(() => latest.value?.payload.running ?? false)
const left = computed(() => (latest.value ? remainingMs(latest.value.payload, latest.value.occurredAt, now.value) : 0))
const text = computed(() => (latest.value ? clockText(left.value) : ''))
tickWhile(now, () => running.value && left.value > 0)
let lastSeq = 0

// Theme and text size from 畫面工具 (built-in look only).
const appearance = followAppearance()

function receive(msg: Incoming) {
  appearance(msg)
  if (msg.type === 'snapshot') {
    lastSeq = msg.seq
    latest.value = msg.payload['counter.marathon'].at(-1)
  } else if (msg.type === 'counter.marathon' && msg.seq > lastSeq) {
    lastSeq = msg.seq
    latest.value = msg
  } else if (msg.type === 'marathon.test') {
    testMs.value = msg.payload.remainingMs
    clearTimeout(hideTest)
    hideTest = setTimeout(() => (testMs.value = undefined), TEST_MS)
  }
}

const stop = connectOverlaySocket<Incoming>('marathon', receive)
onBeforeUnmount(() => {
  stop()
  clearTimeout(hideTest)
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
.timer {
  padding: 0.5rem;
  font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif;
  font-size: calc(3rem * var(--ov-scale, 1));
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  color: var(--ov-fg, #fff);
  text-shadow: var(--ov-shadow, 0 2px 4px rgb(0 0 0 / 80%));
}

.paused {
  opacity: 0.7;
}

.test {
  color: #ffd54f;
  font-style: italic;
}
</style>
