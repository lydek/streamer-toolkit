<template>
  <!-- 不會被替換: the variables of the message above that the chat would get as typed, asked of the Host as it changes.
       Only a warning; saving is never blocked. -->
  <p class="left" aria-live="polite" data-left>{{ left.length ? t('bot.left', { list: formatList(left.map(shortVar)) }) : '' }}</p>
</template>

<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Schemas } from './api'
import { shortVar, tryMessage } from './botVars'
import { formatList } from '../format'

const DELAY_MS = 300

const props = defineProps<{ message: Schemas['BotPreviewBody'] }>()
const { t } = useI18n()
const left = ref<string[]>([])
let timer: number | undefined
// Only the answer about the latest message counts.
let latest = 0

watch(
  () => JSON.stringify(props.message),
  () => {
    window.clearTimeout(timer)
    const turn = ++latest
    if (!props.message.template.includes('{')) {
      left.value = []
      return
    }
    timer = window.setTimeout(() => {
      void tryMessage(props.message).then(
        (r) => turn === latest && (left.value = r.left),
        () => turn === latest && (left.value = []),
      )
    }, DELAY_MS)
  },
  { immediate: true },
)
onBeforeUnmount(() => {
  window.clearTimeout(timer)
  latest++
})
</script>

<style scoped>
.left {
  margin: 0;
  color: var(--p-yellow-400);
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}
</style>
