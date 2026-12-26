<template>
  <!-- How long the song has been sung, ticking; its own component, so the page around it is not drawn every second. -->
  <span class="muted" data-elapsed>{{ t('songs.elapsed', { time: durationText(now - Date.parse(since)) }) }}</span>
</template>

<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { durationText } from '../clock'

/** `since`: when the song began (RFC 3339). */
defineProps<{ since: string }>()

const { t } = useI18n()
const now = ref(Date.now())
const ticker = window.setInterval(() => (now.value = Date.now()), 1000)
onBeforeUnmount(() => window.clearInterval(ticker))
</script>
