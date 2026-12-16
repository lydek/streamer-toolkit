<template>
  <!-- A list that grows with use: its first rows with a way to the rest, and a search box once it is longer. The
       heading row is drawn here, so the box sits in it. -->
  <div v-if="$slots.head || $slots.action || searchable" class="shown-head" :class="headClass">
    <slot name="head" />
    <InputText
      v-if="searchable"
      v-model="query"
      class="shown-search"
      type="search"
      :placeholder="label"
      :aria-label="label"
      autocomplete="off"
    />
    <div v-if="$slots.action" class="shown-action"><slot name="action" /></div>
  </div>
  <slot :items="shown" />
  <p v-if="needle && !matched.length" class="shown-none" role="status">{{ t('shownList.none') }}</p>
  <div v-if="matched.length > FIRST" ref="more" class="shown-more">
    <Button
      :label="all ? t('shownList.less') : t('shownList.all', { n: matched.length })"
      text
      size="small"
      :aria-expanded="all"
      @click="toggle"
    />
  </div>
</template>

<script setup lang="ts" generic="T">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'

const FIRST = 10
const SEARCH_ABOVE = 15

const props = defineProps<{
  items: readonly T[]
  /** The search box's name and placeholder. */
  label: string
  /** What the search reads of an item. */
  text: (item: T) => string
  /** Items drawn whatever the limit and the search say, e.g. the one being edited. */
  keep?: (item: T) => boolean
  headClass?: string
}>()
defineSlots<{ head?: () => unknown; action?: () => unknown; default: (props: { items: T[] }) => unknown }>()
const { t } = useI18n()

const query = ref('')
const all = ref(false)
const more = ref<HTMLElement>()
const needle = computed(() => query.value.trim().toLowerCase())
// The box stays while it holds text, also when deletions take the list under the threshold.
const searchable = computed(() => props.items.length > SEARCH_ABOVE || !!query.value)
const matched = computed(() =>
  needle.value ? props.items.filter((i) => props.text(i).toLowerCase().includes(needle.value)) : props.items,
)
const shown = computed(() => {
  const open = new Set(all.value ? matched.value : matched.value.slice(0, FIRST))
  return props.items.filter((i) => open.has(i) || props.keep?.(i))
})

async function toggle() {
  all.value = !all.value
  if (all.value) return
  // The rows above the button are gone: keep the button on screen.
  await nextTick()
  more.value?.scrollIntoView?.({ block: 'nearest' })
}

defineExpose({
  /** Makes the item drawn: clears the search, and opens the list when the item is past the first rows. */
  reveal(match: (item: T) => boolean) {
    query.value = ''
    if (props.items.findIndex(match) >= FIRST) all.value = true
  },
})
</script>

<style scoped>
.shown-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem 1rem;
}

.shown-head:not(.tbl-top) {
  margin-bottom: 0.75rem;
}

.shown-search {
  width: 16rem;
  max-width: 100%;
  margin-left: auto;
}

.shown-action {
  margin-left: auto;
}

.shown-search + .shown-action {
  margin-left: 0;
}

.shown-none {
  margin: 0;
  padding: 0.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  text-align: center;
}

.shown-more {
  display: flex;
  justify-content: center;
  padding: 0.25rem;
}
</style>
