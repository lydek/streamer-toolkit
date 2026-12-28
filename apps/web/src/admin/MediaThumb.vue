<template>
  <!-- One still of the file; pressed, it plays large (MediaPlayer). A file that is gone or cannot be read is an icon. -->
  <span v-if="item.missing || broken" class="thumb gone"><i class="pi pi-image" aria-hidden="true"></i></span>
  <button v-else ref="el" type="button" class="thumb" :aria-label="t('screenTools.media.play', { title: item.title })" @click="emit('play')">
    <!-- A GIF would go on moving in the list: only its first frame is drawn. -->
    <canvas v-if="item.format === 'gif'" ref="canvas"></canvas>
    <video v-else-if="seen" :src="item.url" muted preload="metadata" tabindex="-1" @loadedmetadata="toMiddle" @error="broken = true"></video>
    <i class="pi pi-play" aria-hidden="true"></i>
  </button>
</template>

<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Schemas } from './api'

const props = defineProps<{ item: Schemas['MediaItem'] }>()
const emit = defineEmits<{ play: [] }>()
const { t } = useI18n()
/** The most pixels a still takes, sharp at any text size and scale: a full-size frame can be tens of megabytes. */
const STILL = { width: 240, height: 135 }
const el = ref<HTMLElement>()
const canvas = ref<HTMLCanvasElement>()
const broken = ref(false)

// Read only once the row is near the window: a file can be tens of megabytes.
const seen = ref(false)
const watcher = new IntersectionObserver(
  (entries) => {
    if (!entries.some((e) => e.isIntersecting)) return
    seen.value = true
    watcher.disconnect()
  },
  { rootMargin: '200px' },
)
// The button is drawn anew when a file that was gone is back.
watch(el, (now) => now && !seen.value && watcher.observe(now))
watch([() => props.item.missing, () => props.item.url], () => (broken.value = false))
onBeforeUnmount(() => watcher.disconnect())

// Many clips start on black or fade in.
function toMiddle(e: Event) {
  const video = e.target as HTMLVideoElement
  if (Number.isFinite(video.duration)) video.currentTime = video.duration / 2
}

watch([seen, canvas, () => props.item.url], (_now, _before, onCleanup) => {
  const still = canvas.value
  if (!seen.value || !still) return
  const image = new Image()
  image.onload = () => {
    const scale = Math.min(1, STILL.width / image.naturalWidth, STILL.height / image.naturalHeight)
    still.width = Math.max(1, Math.round(image.naturalWidth * scale))
    still.height = Math.max(1, Math.round(image.naturalHeight * scale))
    const context = still.getContext('2d')
    if (!context) return
    context.imageSmoothingQuality = 'high'
    context.drawImage(image, 0, 0, still.width, still.height)
  }
  image.onerror = () => (broken.value = true)
  // A file gone and back is read again: what the read before it says no longer counts.
  onCleanup(() => (image.onload = image.onerror = null))
  image.src = props.item.url
})
</script>

<style scoped>
.thumb {
  position: relative;
  display: grid;
  flex: none;
  place-items: center;
  width: 5rem;
  height: 2.8125rem;
  overflow: hidden;
  padding: 0;
  border: 0;
  border-radius: 4px;
  background: var(--p-surface-950);
  color: var(--p-text-muted-color);
}

button.thumb {
  cursor: pointer;
}

canvas,
video {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
  pointer-events: none;
}

button .pi {
  position: relative;
  display: grid;
  place-items: center;
  width: 1.5rem;
  height: 1.5rem;
  border-radius: 50%;
  background: rgb(0 0 0 / 0.6);
  color: #fff;
  font-size: 0.625rem;
}

.thumb:hover .pi {
  background: #000;
}
</style>
