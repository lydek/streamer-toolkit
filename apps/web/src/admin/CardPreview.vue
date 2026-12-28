<template>
  <section class="previews" :aria-label="t('cardStyle.preview')">
    <SelectButton
      v-model="active"
      :options="variantOptions"
      option-label="label"
      option-value="value"
      :allow-empty="false"
      :aria-label="t('cardStyle.previewMode')"
    />
    <!-- Both sandboxed frames stay mounted and laid out (only one is visible), so toggling between variants does
         not reload the iframe and a hidden card can size itself; neither ever leaves sandbox="allow-scripts"
         (origin `null`, no IPC, no token). -->
    <div class="stage">
      <figure v-for="v in VARIANTS" :key="v" :class="{ off: active !== v }">
        <iframe
          ref="frames"
          class="frame"
          sandbox="allow-scripts"
          tabindex="-1"
          src="/overlay/checkin/?preview"
          :title="t(`cardStyle.previews.${v}`)"
          :data-variant="v"
          @load="post($event.target as HTMLIFrameElement)"
        ></iframe>
      </figure>
      <PreviewReplay @click="replay" />
    </div>
  </section>
</template>

<script setup lang="ts">
import SelectButton from 'openvue/selectbutton'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Schemas } from './api'
import { previewCard } from './cardStyle'
import PreviewReplay from './PreviewReplay.vue'

const VARIANTS = ['stamped', 'repeat'] as const
type Variant = (typeof VARIANTS)[number]

const props = defineProps<{ style: Schemas['CardStyleBody']; slots: number }>()
const { t } = useI18n()
const active = ref<Variant>('stamped')
const variantOptions = computed(() => VARIANTS.map((value) => ({ value, label: t(`cardStyle.previews.${value}`) })))
const frames = ref<HTMLIFrameElement[]>([])
// Each message needs a newer seq than the last, or the overlay takes it for a replay.
let seq = 0
// The card's message id: the overlay plays the card when the id is new, and updates it in place when it is not.
let run = 0

// The iframes' origin is `null`, which no targetOrigin can name; what goes in is the broadcaster's own sample only.
function post(frame: HTMLIFrameElement) {
  const repeat = frame.dataset.variant === 'repeat'
  const target = frame.contentWindow
  if (!target) return
  target.postMessage({ type: 'snapshot', version: 1, seq: ++seq, payload: {} }, '*')
  target.postMessage(
    {
      id: `preview-${run}`,
      type: 'checkin.stamped',
      version: 1,
      seq: ++seq,
      occurredAt: new Date().toISOString(),
      source: 'simulation',
      payload: previewCard(props.style, props.slots, repeat),
    },
    '*',
  )
}

function replay() {
  run++
  frames.value.forEach(post)
}

// Posted again only when the sample cards change, not on every edit of the form.
watch(
  () => JSON.stringify([false, true].map((repeat) => previewCard(props.style, props.slots, repeat))),
  () => frames.value.forEach(post),
)
// A new entrance animation or the other preview case plays the card again.
watch([() => props.style.animation, active], replay)
</script>

<style scoped>
.previews {
  display: grid;
  gap: 0.75rem;
  align-content: start;
}

/* Its own width, not the card's. */
.previews > .p-selectbutton {
  justify-self: start;
}

.stage {
  position: relative;
  display: grid;
}

figure {
  grid-area: 1 / 1;
  position: relative;
  margin: 0;
  aspect-ratio: 2 / 1;
  overflow: hidden;
  border-radius: 6px;
  background: var(--p-surface-800);
  container-type: inline-size;
}

figure.off {
  visibility: hidden;
}

/* The overlay at OBS's suggested 800 × 400, scaled to the frame's width (tan(atan2()) divides two lengths). */
.frame {
  position: absolute;
  top: 0;
  left: 0;
  width: 800px;
  height: 400px;
  border: 0;
  transform: scale(tan(atan2(100cqw, 800px)));
  transform-origin: 0 0;
  /* Light, as the framed page has no color-scheme of its own: a scheme that differs from the page's makes the
     browser paint the frame opaque white, and `normal` here takes the admin's dark one from its meta tag. */
  color-scheme: light;
  pointer-events: none;
}
</style>
