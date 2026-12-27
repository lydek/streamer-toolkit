<template>
  <div v-if="card?.shown" class="stage">
    <BreakCardFace :text="card.text" data-break>
      <span v-if="left > 0" data-break-countdown>{{ countdownText(left) }}</span>
      <span v-else-if="card.endText" data-break-end>{{ card.endText }}</span>
    </BreakCardFace>
  </div>
</template>

<script setup lang="ts">
import { followAppearance } from '../appearance'
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import type { Incoming } from '../chat/chat'
import { connectOverlaySocket } from '../socket'
import { countdownText } from '../../clock'
import { type BreakCard, breakLeftMs } from './breakCard'
import BreakCardFace from './BreakCardFace.vue'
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
/* In the middle of the source, whatever its size. */
.stage {
  --u: 1px;
  display: grid;
  place-items: center;
  min-height: 100vh;
}
</style>
