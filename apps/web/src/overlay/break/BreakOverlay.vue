<template>
  <div v-if="card?.shown" class="card" data-break>
    <b v-if="card.text" class="text">{{ card.text }}</b>
    <span v-if="left > 0" class="num" data-break-countdown>{{ countdownText(left) }}</span>
    <span v-else-if="card.endText" class="end" data-break-end>{{ card.endText }}</span>
  </div>
</template>

<script setup lang="ts">
import { followAppearance } from '../appearance'
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import type { Incoming } from '../chat/chat'
import { connectOverlaySocket } from '../socket'
import { countdownText } from '../../clock'
import { type BreakCard, breakLeftMs } from './breakCard'
import { tickWhile } from '../tick'

// `/overlay/break/`: the break / starting-soon card, counting down to the end the Host stored.
const card = shallowRef<BreakCard>()
const now = ref(Date.now())
const left = computed(() => (card.value ? breakLeftMs(card.value, now.value) : 0))
tickWhile(now, () => !!card.value?.shown && left.value > 0)
// A tick up to 250 ms old would count a card that just arrived past its length (10:01 before 10:00).
watch(card, () => (now.value = Date.now()))
let lastSeq = 0

// Theme and text size from 畫面工具 (built-in look only).
const appearance = followAppearance()

function receive(msg: Incoming) {
  appearance(msg)
  if (msg.type === 'snapshot') {
    lastSeq = msg.seq
    card.value = msg.payload['screen.break'].at(-1)?.payload
  } else if (msg.type === 'screen.break' && msg.seq > lastSeq) {
    lastSeq = msg.seq
    card.value = msg.payload
  }
}

const stop = connectOverlaySocket<Incoming>('break', receive)
onBeforeUnmount(stop)
</script>

<style>
html,
body {
  margin: 0;
  background: transparent;
}
</style>

<style scoped>
.card {
  display: inline-grid;
  justify-items: center;
  gap: 0.25rem;
  padding: 1rem 1.75rem;
  border-radius: 0.75rem;
  background: var(--ov-bg, rgb(0 0 0 / 70%));
  color: var(--ov-fg, #fff);
  font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif;
  font-size: calc(1.5rem * var(--ov-scale, 1));
}

.num,
.end {
  font-size: calc(2rem * var(--ov-scale, 1));
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}
</style>
