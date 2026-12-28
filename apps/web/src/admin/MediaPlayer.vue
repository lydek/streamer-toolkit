<template>
  <!-- A media file played large, with its sound. -->
  <AppDialog ref="dialog" class="sheet media-player" :aria-labelledby="titleId" @close="item = undefined">
    <div class="head">
      <h2 :id="titleId">{{ item?.title }}</h2>
      <Button icon="pi pi-times" text severity="secondary" autofocus :aria-label="t('app.close')" @click="dialog?.close()" />
    </div>
    <template v-if="item">
      <img v-if="item.format === 'gif'" :src="item.url" alt="" />
      <video v-else ref="video" :src="item.url" controls></video>
    </template>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { nextTick, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Schemas } from './api'
import AppDialog from './AppDialog.vue'
import { type Sink, routeToOutput } from './outputDevice'

const { t } = useI18n()
const titleId = useId()
const dialog = ref<InstanceType<typeof AppDialog>>()
const video = ref<HTMLVideoElement>()
const item = ref<Schemas['MediaItem']>()

defineExpose({
  async open(media: Schemas['MediaItem']) {
    item.value = media
    dialog.value?.open()
    await nextTick()
    const el = video.value
    if (!el) return
    // On the chosen output device; closed meanwhile, it never starts.
    await routeToOutput(el as Sink)
    if (video.value === el) await el.play().catch(() => {})
  },
})
</script>

<style scoped>
.media-player {
  box-sizing: border-box;
  width: min(48rem, calc(100vw - 2rem));
  padding: 1rem;
}

.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  margin-bottom: 0.75rem;
}

h2 {
  min-width: 0;
  margin: 0;
  font-size: 1rem;
  overflow-wrap: anywhere;
}

img,
video {
  display: block;
  width: 100%;
  max-height: 65dvh;
  object-fit: contain;
  background: var(--p-surface-950);
}
</style>
