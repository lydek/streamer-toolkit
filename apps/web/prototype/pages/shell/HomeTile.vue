<template>
  <!-- A feature not built yet: the same tile, grey, as a plain block that does nothing (no drawer, not focusable);
       in dev mode it opens its page (tabs.ts showUnbuilt), whose path is the tile ID. -->
  <RouterLink v-if="unbuilt && showUnbuilt()" :to="`/${id}`" class="tile off dev" :data-page-opener="id">
    <TileFace :name="name" :icon="icon" :tint="tint" :line="{ state: 'ready', text: t('home.unbuilt') }" rows />
  </RouterLink>
  <div v-else-if="unbuilt" class="tile off" :title="t('home.unbuilt')">
    <TileFace :name="name" :icon="icon" :tint="tint" :line="{ state: 'ready', text: t('home.unbuilt') }" rows />
  </div>
  <!-- Actions a tile does in place sit beside its button (never inside it), over the line they replace. Clicks and
       attributes given to the tile go to the button. -->
  <div v-else class="tile-wrap" :class="{ alarm, maskable }">
    <button
      ref="tileEl"
      v-bind="$attrs"
      type="button"
      class="tile"
      :class="{ acts: !!$slots.actions }"
      :aria-expanded="expanded"
      :aria-controls="controls ?? drawerId(id)"
      :data-drawer-tile="controls ? undefined : id"
    >
      <TileFace :name="name" :icon="icon" :tint="tint" :line="shown" rows :masked="masked" />
      <template v-if="attention || shown.state === 'failed'">
        <span class="dot" aria-hidden="true"></span>
        <span class="sr-only">{{ t('home.attention') }}</span>
      </template>
    </button>
    <!-- The button that shows a masked number and masks it again, laid over the number's place: the tile button cannot nest one. The layer is the
         same face with everything but that button invisible, so it lines up whatever the name's length. -->
    <div v-if="maskable" ref="layerEl" class="tile number-layer">
      <TileFace :name="name" :icon="icon" :tint="tint" :line="shown" rows :masked="masked" maskable @toggle-number="emit('toggleNumber')" />
    </div>
    <div v-if="$slots.actions" class="tile-actions" role="group" :aria-label="name"><slot name="actions" /></div>
  </div>
</template>

<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { drawerId } from '../../../src/admin/drawer'
import { type Line, type Tile } from '../../../src/admin/tiles'
import { useThrottled } from '../../../src/admin/viewHelpers'
import { showUnbuilt } from '../../../src/admin/tabs'
import TileFace from './TileFace.vue'

defineOptions({ inheritAttrs: false })
const props = defineProps<{
  id: string
  name: string
  icon: string
  tint: Tile['tint']
  line: Line
  attention?: boolean
  /** Its value shows in red (the chosen mic is muted). */
  alarm?: boolean
  expanded: boolean
  /** The element it opens when not a drawer (a home block); such a tile is no drawer tile for focus. */
  controls?: string
  /** A feature not built yet: grey, and it does nothing. */
  unbuilt?: boolean
  /** Its number shows as 「––」 (下播後, masked). */
  masked?: boolean
  /** Its number is a button that masks it or shows it again. */
  maskable?: boolean
  /** Its line shows every change at once (the mic's mute, masked numbers, a scene or track that changes rarely, a counter's
   *  +1/−1), not at most every few seconds. */
  immediate?: boolean
}>()
const emit = defineEmits<{ toggleNumber: [] }>()
const { t } = useI18n()

// Every tile's line is rebuilt on any live change; an equal one must not hold back the next real change.
const sameLine = (a: Line, b: Line) =>
  a.state === b.state && (a.state !== 'ready' || b.state !== 'ready' || (a.text === b.text && a.num === b.num && a.unit === b.unit))
const shown = useThrottled(() => props.line, () => (props.immediate ? 0 : 3000), sameLine)

// The number's button goes away once no number is masked: its focus moves to the tile.
const tileEl = ref<HTMLButtonElement>()
const layerEl = ref<HTMLElement>()
watch(
  () => props.maskable,
  (maskable) => {
    if (!maskable && layerEl.value?.contains(document.activeElement)) void nextTick(() => tileEl.value?.focus())
  },
)
</script>

<style scoped>
.tile-wrap {
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100%;
  min-block-size: 7.25rem;
  border: 1px solid transparent;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.tile-wrap:hover {
  background: var(--p-surface-800);
}

/* The tile's hover colour is the secondary buttons' own, so they step up one to stay apart from it. */
.tile-wrap:hover .tile-actions :deep(.p-button-secondary) {
  border-color: var(--p-surface-700);
  background: var(--p-surface-700);
}

.tile-wrap:hover .tile-actions :deep(.p-button-secondary:not(:disabled):hover) {
  border-color: var(--p-surface-600);
  background: var(--p-surface-600);
}

.tile-wrap:has(> .tile[aria-expanded='true']) {
  border-color: var(--p-primary-color);
}

/* Normal flow below the number row, lined up with the text column, so wrapped buttons never cover the number. */
.tile-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
  padding: 0 1.125rem 0.75rem calc(1.125rem + 2.75rem + 0.875rem);
}

.tile-actions :deep(.p-button) {
  max-width: 100%;
  padding: 0.1875rem 0.5rem;
  font-size: 0.8125rem;
}

/* A label stays on one line (cut short rather than one character a line); the button keeps its full name. */
.tile-actions :deep(.p-button-label) {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

/* Two tiles a row: the buttons use the tile's full width instead of lining up with the text column. */
@container view (max-width: 40rem) {
  .tile-actions {
    padding-left: 1.125rem;
  }
}

.tile.acts {
  padding-bottom: 0.375rem;
}

.tile.acts :deep(.line) {
  display: none;
}

.tile {
  position: relative;
  flex: 1;
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-content: start;
  gap: 0.25rem 0.875rem;
  width: 100%;
  min-width: 0;
  padding: 1rem 1.125rem;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: start;
  cursor: pointer;
}

/* A phone's two tiles a row (see TileFace.vue): less padding. `.tile.acts` keeps its smaller bottom padding. */
@media (max-width: 600px) {
  @container view (max-width: 40rem) {
    .tile {
      gap: 0.125rem 0.625rem;
      padding: 0.75rem;
    }

    .tile-actions {
      padding-inline: 0.75rem;
    }
  }
}

.alarm > .tile :deep(.num) {
  color: var(--p-red-400);
}

.tile.number-layer {
  position: absolute;
  inset: 0 0 auto;
  pointer-events: none;
}

.number-layer > :deep(.badge),
.number-layer > :deep(.name),
.number-layer > :deep(.line) {
  visibility: hidden;
}

/* The layer's button draws the number or its dashes. */
.maskable > button.tile :deep(:is(.num, .num small)) {
  color: transparent;
}

/* Grey, with the muted text color (dev.md contrast), not lowered opacity. */
.tile.off {
  height: 100%;
  min-block-size: 7.25rem;
  border: 1px dashed var(--p-surface-500);
  border-radius: 6px;
  background: var(--p-surface-900);
  color: var(--p-text-muted-color);
  cursor: default;
}

.tile.off.dev {
  text-decoration: none;
  cursor: pointer;
}

.dot {
  position: absolute;
  top: 0.75rem;
  right: 0.75rem;
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--p-primary-color);
}

/* In the corner above the name, which on a phone reaches the tile's edge. */
@media (max-width: 600px) {
  .dot {
    top: 0.25rem;
    right: 0.25rem;
  }
}

/* A 320px phone: the last pixels that keep four characters a line, so an eight-character name takes two. */
@container view (max-width: 20rem) {
  .tile,
  .tile-actions {
    padding-inline: 0.625rem;
  }
}
</style>
