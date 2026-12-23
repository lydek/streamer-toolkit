<template>
  <span class="badge" :class="`tint-${tint}`" aria-hidden="true"><i :class="icon"></i></span>
  <span class="name">{{ name }}</span>
  <!-- Masked (下播後 numbers the streamer chose not to see yet): 「––」 in the number's place. One button for both, so
       focus stays on it. -->
  <button
    v-if="num && maskable"
    type="button"
    class="num fixed toggle"
    :class="{ masked }"
    :aria-label="masked ? t('app.labelled', { label: t('home.numbers.reveal'), value: name }) : t('app.labelled', { label: t('home.numbers.mask'), value: `${name} ${num}` })"
    @click="emit('toggleNumber')"
  >
    {{ masked ? MASKED : num }}<small v-if="unit && !masked">{{ unit }}</small>
  </button>
  <span v-else-if="num && masked" class="num fixed masked">{{ MASKED }}<span class="sr-only">{{ t('home.numbers.masked') }}</span></span>
  <span v-else-if="num" class="num" :class="{ word: !COUNT.test(num), fixed: rows }">{{ num }}<small v-if="unit">{{ unit }}</small></span>
  <!-- Small tiles keep all three rows, so every one is the same height: a dash for no number, an empty line kept. -->
  <span v-else-if="rows" class="num fixed none" aria-hidden="true">{{ EMPTY }}</span>
  <span v-if="text || rows" class="line" :class="{ fixed: rows }">{{ text }}</span>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { COUNT, type Line, type Tile } from '../../../src/admin/tiles'
import { EMPTY, MASKED } from '../../../src/admin/units'

// What a home tile shows, for the tile button and for the same tile while home is edited. The parent is a two-column
// grid (`auto minmax(0, 1fr)`).
// `rows`: a small tile, which always shows the name, number and line rows at fixed heights.
// `maskable`: the number is a button that shows it, or masks it again (HomeTile's layer over the tile button).
const props = defineProps<{ name: string; icon: string; tint: Tile['tint']; line: Line; rows?: boolean; masked?: boolean; maskable?: boolean }>()
const emit = defineEmits<{ toggleNumber: [] }>()
const { t } = useI18n()

const text = computed(() =>
  props.line.state === 'ready' ? props.line.text : t(props.line.state === 'loading' ? 'app.loading' : 'home.loadFailed'),
)
const num = computed(() => (props.line.state === 'ready' ? props.line.num : undefined))
const unit = computed(() => (props.line.state === 'ready' ? props.line.unit : undefined))
</script>

<style scoped>
.badge {
  grid-row: span 3;
  display: grid;
  place-items: center;
  width: 2.75rem;
  height: 2.75rem;
  border-radius: 6px;
  font-size: 1.25rem;
}

.name {
  grid-column: 2;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.num {
  grid-column: 2;
  overflow: hidden;
  font-size: 1.625rem;
  font-weight: 700;
  line-height: 1.15;
  font-variant-numeric: tabular-nums;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* A small tile's number row is one height whether it holds a count, a word or the dash. */
.num.fixed {
  block-size: 2rem;
  line-height: 2rem;
}

.num.masked {
  color: var(--p-text-muted-color);
  letter-spacing: 0.1em;
}

.num.toggle {
  justify-self: start;
  max-inline-size: 100%;
  padding: 0;
  border: 0;
  background: none;
  font-family: inherit;
  cursor: pointer;
  pointer-events: auto;
}

.num.toggle:not(.masked) {
  color: inherit;
}

.num.toggle:not(.masked):hover {
  color: var(--p-text-muted-color);
}

.num.masked:hover {
  color: var(--p-text-color);
}

.num.none {
  color: var(--p-text-muted-color);
}

/* An empty line keeps its height on a small tile. */
.line.fixed {
  min-block-size: 1.3125rem;
}

/* A word (a song or scene name) instead of a count. */
.num.word {
  font-size: 1.125rem;
  font-weight: 600;
}

.num small {
  margin-left: 0.25rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  font-weight: 400;
}

/* One line; long values end in an ellipsis on purpose. */
.line {
  grid-column: 2;
  overflow: hidden;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* A phone's two tiles a row: a smaller badge and number leave the name its line (prototype's phone tile). The media
   query leaves out a desktop window narrowed by the chat dock and a drawer: from 1101px its tiles still fit the number. */
@media (max-width: 600px) {
  @container view (max-width: 40rem) {
    .badge {
      width: 2.25rem;
      height: 2.25rem;
      font-size: 1rem;
    }

    .num {
      font-size: 1.375rem;
    }
  }
}
</style>
