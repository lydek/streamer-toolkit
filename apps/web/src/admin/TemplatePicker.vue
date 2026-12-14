<template>
  <section class="preview-section" aria-labelledby="preview-heading">
    <h2 id="preview-heading">{{ t('preview.heading') }}</h2>
    <p v-if="loadFailed" role="alert">{{ t('preview.loadFailed') }}</p>
    <p v-if="templateError" role="alert">{{ errorMessage(templateError) }}</p>
    <div class="options" role="radiogroup" aria-labelledby="preview-heading">
      <!-- Picking applies at once; clicks on a preview reach the radio because the iframe ignores the pointer. -->
      <div v-for="id in ids" :key="id" class="option">
        <label :id="`${overlay}-name-${id}`" class="choice">
          <input
            :id="`${overlay}-pick-${id}`"
            type="radio"
            :name="`${overlay}-template`"
            :value="id"
            :checked="selected === id"
            :aria-labelledby="`${overlay}-name-${id}`"
            @change="choose(id)"
          />
          {{ label(id) }}
          <span v-if="selected === id" class="applied">{{ t('preview.applied') }}</span>
        </label>
        <!-- Templates never render in the admin window. Each preview is the overlay in a sandbox without
             allow-same-origin: its origin is `null`, so it gets no IPC and no token, and data arrives by postMessage.
             A new key reloads the preview, which replays its entrance animation. -->
        <div class="box">
          <label class="frame" :class="overlay" :for="`${overlay}-pick-${id}`">
            <iframe
              :key="runs[id] ?? 0"
              ref="frames"
              class="preview"
              sandbox="allow-scripts"
              loading="lazy"
              tabindex="-1"
              :src="`/overlay/${overlay}/?preview&template=${id}`"
              :title="label(id)"
              @load="post(start(), $event.target as HTMLIFrameElement)"
            ></iframe>
          </label>
          <PreviewReplay @click="runs[id] = (runs[id] ?? 0) + 1" />
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { useToast } from 'openvue/usetoast'
import { onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import type { PreviewBadges } from '../overlay/chat/badges'
import type { Incoming } from '../overlay/chat/chat'
import { ApiError, type Schemas, api, client } from './api'
import PreviewReplay from './PreviewReplay.vue'
import { errorToast } from './toasts'
import { useLiveEvents } from './liveState'

// The built-in template picker of an overlay's full page: one live preview per template.
const props = defineProps<{
  overlay: 'chat' | 'alerts'
  ids: string[]
  label: (id: string) => string
  /** What a preview starts from, posted when it loads, after each new snapshot and on `repost`. */
  start: () => (Incoming | PreviewBadges)[]
  /** Sees each live event before it is forwarded to the previews. */
  onLive?: (msg: Incoming) => void
}>()

const { t } = useI18n()
const toast = useToast()
const frames = ref<HTMLIFrameElement[]>([])
// How often each preview was replayed.
const runs = reactive<Record<string, number>>({})
const selected = ref<string>()
const templateError = ref<string | null>(null)
const loadFailed = ref(false)

let choosing = false
let next: string | undefined

// The iframes' origin is `null`, which no targetOrigin can name; what goes in is public overlay data only.
const post = (msgs: (Incoming | PreviewBadges)[], frame?: HTMLIFrameElement) =>
  (frame ? [frame] : frames.value).forEach((f) => msgs.forEach((m) => f.contentWindow?.postMessage(m, '*')))
defineExpose({ repost: () => post(props.start()) })

useLiveEvents(2000, (msg) => {
  props.onLive?.(msg)
  // Rebuilt rather than forwarded, so an empty overlay still shows its samples.
  if (msg.type === 'snapshot') post(props.start())
  else post([msg])
  if (msg.type === 'template.changed' && msg.payload.overlay === props.overlay) void refresh()
})

const read = () =>
  props.overlay === 'chat'
    ? api(client.GET('/api/admin/templates/chat'))
    : api(client.GET('/api/admin/templates/alerts'))

const save = (id: string) =>
  props.overlay === 'chat'
    ? api(client.PUT('/api/admin/templates/chat', { body: { selected: id as Schemas['ChatTemplate'] } }))
    : api(client.PUT('/api/admin/templates/alerts', { body: { selected: id as Schemas['AlertTemplate'] } }))

/** The selected template, and (chat only) why the user template is not in use: the overlay shows the default. */
async function refresh() {
  try {
    const status = await read()
    // A switch still in flight wins over an older answer.
    if (!choosing) selected.value = status.selected
    templateError.value = 'error' in status ? status.error : null
    loadFailed.value = false
  } catch {
    // Say so instead of showing no template picked; the next template change tries again.
    loadFailed.value = true
  }
}

/** Saves one pick at a time and then only the latest, so quick arrow-key moves cannot land out of order. */
async function choose(id: string) {
  selected.value = id
  next = id
  if (choosing) return
  choosing = true
  try {
    while (next) {
      const pick = next
      next = undefined
      try {
        await save(pick)
      } catch (e) {
        toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
      }
    }
  } finally {
    choosing = false
  }
  // Shows what the Host really has: the old template after a failure.
  await refresh()
}

onMounted(refresh)
</script>

<style scoped>
.preview-section {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

.preview-section h2 {
  margin: 0;
}

.options {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(14rem, 100%), 1fr));
  gap: 1rem;
}

.option {
  display: grid;
  gap: 0.75rem;
  padding: 0.75rem;
  border: 2px solid transparent;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.option:hover {
  background: var(--p-surface-800);
}

.option:has(input:checked) {
  border-color: var(--p-primary-color);
}

.option:has(input:focus-visible) {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 2px;
}

.choice {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  font-weight: 600;
  cursor: pointer;
}

.box {
  position: relative;
}

.applied {
  margin-left: auto;
  /* On a light theme the primary on the hover fill (surface-800) falls under 4.5:1; one step darker reads. */
  color: light-dark(var(--p-primary-600), var(--p-primary-color));
  font-size: 0.8125rem;
  font-weight: 400;
}

.choice input {
  width: 1.25rem;
  height: 1.25rem;
  margin: 0;
  accent-color: var(--p-primary-color);
}

/* OBS browser sources are transparent: a dark checkerboard stands in for the scene. Each frame has the ratio of its
   overlay's suggested OBS size: alerts 1920 × 1080, chat 400 × 600. */
.frame {
  position: relative;
  display: block;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: 4px;
  background: repeating-conic-gradient(#1b1d2a 0 25%, #222433 0 50%) 0 0 / 1rem 1rem;
  cursor: pointer;
  --scale: 0.35;
}

.frame.chat {
  aspect-ratio: 2 / 3;
  container-type: inline-size;
  /* 400px wide inside, as in OBS (tan(atan2()) divides two lengths). */
  --scale: tan(atan2(100cqw, 400px));
}

/* The overlay at its own sizes in a frame `1 / --scale` times bigger, scaled down to fit the card whole.
   Its color scheme matches the overlay's, or the browser paints the frame opaque white behind it. */
.preview {
  position: absolute;
  top: 0;
  left: 0;
  width: calc(100% / var(--scale));
  height: calc(100% / var(--scale));
  border: 0;
  background: transparent;
  color-scheme: normal;
  transform: scale(var(--scale));
  transform-origin: 0 0;
  pointer-events: none;
}
</style>
