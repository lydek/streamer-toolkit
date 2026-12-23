<template>
  <section class="preview-section" aria-labelledby="preview-heading">
    <h2 id="preview-heading">{{ t('preview.heading') }}</h2>
    <p v-if="loadFailed" role="alert">{{ t('preview.loadFailed') }}</p>
    <p v-if="templateError" role="alert">{{ errorMessage(templateError) }}</p>
    <div class="picker" :class="overlay">
      <!-- One template per row; the one preview shows the template in use, or the one asked for with the eye. -->
      <div class="options" role="radiogroup" aria-labelledby="preview-heading">
        <div v-for="id in ids" :key="id" class="row" :class="{ viewing: viewing === id }">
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
            <span class="name">{{ label(id) }}</span>
            <span v-if="selected === id" class="applied">{{ t('preview.applied') }}</span>
          </label>
          <Button icon="pi pi-eye" text severity="secondary" :aria-label="t('preview.show', { name: label(id) })" :aria-pressed="viewing === id" @click="peek = id" />
        </div>
      </div>
      <!-- Templates never render in the admin window. The preview is the overlay in a sandbox without
           allow-same-origin: its origin is `null`, so it gets no IPC and no token, and data arrives by postMessage.
           Clicks on it reach the radio because the iframe ignores the pointer. A new key reloads the preview, which
           replays its entrance animation. -->
      <div v-if="viewing" class="box">
        <label class="frame" :class="overlay" :for="`${overlay}-pick-${viewing}`">
          <iframe
            :key="`${viewing}:${runs[viewing] ?? 0}`"
            ref="frame"
            class="preview"
            sandbox="allow-scripts"
            loading="lazy"
            tabindex="-1"
            :src="`/overlay/${overlay}/?preview&template=${viewing}`"
            :title="label(viewing)"
            @load="post(start())"
          ></iframe>
        </label>
        <PreviewReplay @click="runs[viewing] = (runs[viewing] ?? 0) + 1" />
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import type { PreviewBadges } from '../overlay/chat/badges'
import type { Incoming } from '../overlay/chat/chat'
import { ApiError, type Schemas, api, client } from './api'
import PreviewReplay from './PreviewReplay.vue'
import { errorToast } from './toasts'
import { latestOnly } from './latest'
import { useLiveEvents } from './liveState'
import { WS_RETRY_MS } from '../overlay/socket'

// The built-in template picker of an overlay's full page: one row per template and one live preview.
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
const frame = ref<HTMLIFrameElement>()
// How often each preview was replayed.
const runs = reactive<Record<string, number>>({})
const selected = ref<string>()
// The template asked for with the eye; otherwise the preview follows the one in use.
const peek = ref<string>()
const viewing = computed(() => peek.value ?? (props.ids.includes(selected.value!) ? selected.value : props.ids[0]))
const templateError = ref<string | null>(null)
const loadFailed = ref(false)

let choosing = false
let next: string | undefined

// The live events each overlay page reads (`OverlayKind::reads` in the Host). The admin stream also carries the Client
// ID, the paired devices and more, which no preview needs. `screen.media` is left out: a preview plays none.
const READS: Record<typeof props.overlay, string[]> = {
  chat: ['chat.message', 'chat.removed', 'template.changed', 'screen.appearance'],
  alerts: ['alert', 'template.changed', 'presentation.stopped', 'presentation.skipped', 'screen.appearance'],
}

// The iframes' origin is `null`, which no targetOrigin can name; what goes in is public overlay data only.
const post = (msgs: (Incoming | PreviewBadges)[]) => msgs.forEach((m) => frame.value?.contentWindow?.postMessage(m, '*'))
defineExpose({ repost: () => post(props.start()) })

useLiveEvents(WS_RETRY_MS, (msg) => {
  props.onLive?.(msg)
  // Rebuilt rather than forwarded, so an empty overlay still shows its samples.
  if (msg.type === 'snapshot') post(props.start())
  else if (READS[props.overlay].includes(msg.type)) post([msg])
  if (msg.type === 'template.changed' && msg.payload.overlay === props.overlay) void refresh()
})

type Status = { selected: string; error?: string | null }
const read = (): Promise<Status> =>
  props.overlay === 'chat'
    ? api(client.GET('/api/admin/templates/chat'))
    : api(client.GET('/api/admin/templates/alerts'))

const save = (id: string) =>
  props.overlay === 'chat'
    ? api(client.PUT('/api/admin/templates/chat', { body: { selected: id as Schemas['ChatTemplate'] } }))
    : api(client.PUT('/api/admin/templates/alerts', { body: { selected: id as Schemas['AlertTemplate'] } }))

/** The selected template, and (chat only) why the user template is not in use: the overlay shows the default. */
const refresh = latestOnly(
  read,
  (status) => {
    // A switch still in flight wins over an older answer, and reads again once it is over.
    if (choosing) return
    selected.value = status.selected
    templateError.value = status.error ?? null
    loadFailed.value = false
  },
  // Say so instead of showing no template picked; the next template change tries again.
  () => void (loadFailed.value = true),
)

/** Saves one pick at a time and then only the latest, so quick arrow-key moves cannot land out of order. */
async function choose(id: string) {
  selected.value = id
  peek.value = undefined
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

.picker {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 18rem;
  gap: 1rem;
  align-items: start;
}

.picker.chat {
  grid-template-columns: minmax(0, 1fr) 14rem;
}

.options {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
}

.row {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0 0.5rem 0 0;
  border: 2px solid transparent;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.row:hover,
.row.viewing {
  background: var(--p-surface-800);
}

.row:has(input:checked) {
  border-color: var(--p-primary-color);
}

.row:has(input:focus-visible) {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 2px;
}

.choice {
  display: flex;
  flex: 1;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
  padding: 0.625rem 0.75rem;
  font-weight: 600;
  cursor: pointer;
}

.name {
  min-width: 0;
  overflow-wrap: anywhere;
}

/* No room beside the list: the preview goes above it. */
@media (max-width: 800px) {
  .picker,
  .picker.chat {
    grid-template-columns: minmax(0, 1fr);
  }

  .box {
    order: -1;
    width: 100%;
    max-width: 24rem;
  }

  .picker.chat .box {
    max-width: 14rem;
  }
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
  flex: none;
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
  /* Light, as the framed page has no color-scheme of its own: a scheme that differs from the page's makes the
     browser paint the frame opaque white, and `normal` here takes the admin's dark one from its meta tag. */
  color-scheme: light;
  transform: scale(var(--scale));
  transform-origin: 0 0;
  pointer-events: none;
}
</style>
