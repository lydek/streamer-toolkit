<template>
  <!-- A list that grows with use: its first rows with a way to the rest, and a search box once it is longer. The
       heading row is drawn here, so the box sits in it. `whole` draws every row (a table that pins its column names)
       and keeps the search; `skip` adds a link over a long list that moves keyboard focus past the rows. -->
  <div v-if="$slots.head || $slots.action || searchable || expanded" class="shown-head" :class="headClass">
    <slot name="head" />
    <InputText
      v-if="searchable"
      :model-value="query"
      class="shown-search"
      type="search"
      :placeholder="label"
      :aria-label="label"
      autocomplete="off"
      @update:model-value="search"
    />
    <!-- Also up here: the button under an opened list can be thousands of pixels down. -->
    <Button v-if="expanded" class="shown-less" :label="t('shownList.less')" text size="small" @click="collapse" />
    <div v-if="$slots.action" class="shown-action"><slot name="action" /></div>
  </div>
  <a v-if="skippable" class="skip-list" :href="`#${endId}`" @click.prevent="end?.focus()">{{ t('shownList.skip') }}</a>
  <slot :items="shown" />
  <p v-if="find === undefined && needle && !matched.length" class="shown-none" role="status">{{ t('shownList.none') }}</p>
  <span v-if="skippable" :id="endId" ref="end" class="sr-only" tabindex="-1">{{ t('shownList.end') }}</span>
  <div v-if="!whole && matched.length > FIRST" ref="more" class="shown-more">
    <Button :label="moreLabel" text size="small" :aria-expanded="expanded" @click="rest > 0 ? showMore() : collapse()" />
    <Button v-if="expanded && rest > 0" :label="t('shownList.less')" text size="small" @click="collapse" />
  </div>
</template>

<script setup lang="ts" generic="T">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { computed, nextTick, ref, shallowRef, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const FIRST = 10
// Rows one press adds to a long list: drawing a thousand at once takes seconds.
const STEP = 50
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
  /** Draws every row: no first ten, no "show all". The search stays. */
  whole?: boolean
  /** A link over a long list that moves the keyboard focus past it. */
  skip?: boolean
  /** No search box however long the list is, for rows the page searches itself. */
  noSearch?: boolean
  /** The search text of a box the page draws itself: no box and no "nothing found" line are drawn here. */
  find?: string
}>()
defineSlots<{ head?: () => unknown; action?: () => unknown; default: (props: { items: T[] }) => unknown }>()
const { t } = useI18n()

const query = ref('')
const limit = ref(FIRST)
// An item revealed far down the list, drawn on its own instead of with every row above it.
const revealed = shallowRef<(item: T) => boolean>()
const more = ref<HTMLElement>()
const end = ref<HTMLElement>()
const endId = useId()
const needle = computed(() => (props.find ?? query.value).trim().toLowerCase())
watch(
  () => props.find,
  () => {
    limit.value = FIRST
    revealed.value = undefined
  },
)
// The box stays while it holds text, also when deletions take the list under the threshold.
const searchable = computed(
  () => !props.noSearch && props.find === undefined && (props.items.length > SEARCH_ABOVE || !!query.value),
)
const matched = computed(() =>
  needle.value ? props.items.filter((i) => props.text(i).toLowerCase().includes(needle.value)) : props.items,
)
const shown = computed(() => {
  if (props.whole) return [...matched.value]
  const open = new Set(matched.value.slice(0, limit.value))
  return props.items.filter((i) => open.has(i) || props.keep?.(i) || revealed.value?.(i))
})
const expanded = computed(() => !props.whole && limit.value > FIRST && matched.value.length > FIRST)
const skippable = computed(() => props.skip && shown.value.length > SEARCH_ABOVE)
const rest = computed(() => matched.value.length - limit.value)
const moreLabel = computed(() => {
  if (rest.value > STEP) return t('shownList.more', { n: STEP })
  return rest.value > 0 ? t('shownList.all', { n: matched.value.length }) : t('shownList.less')
})

function search(value: string | undefined) {
  query.value = value ?? ''
  limit.value = FIRST
  revealed.value = undefined
}

function showMore() {
  // A rest of one step or less opens whole, as the button's label says.
  limit.value = rest.value > STEP ? limit.value + STEP : matched.value.length
}

async function collapse() {
  limit.value = FIRST
  revealed.value = undefined
  // The rows above the button are gone: keep the button on screen, and the focus when its own button is gone.
  await nextTick()
  if (document.activeElement === document.body) more.value?.querySelector('button')?.focus({ preventScroll: true })
  more.value?.scrollIntoView?.({ block: 'nearest' })
}

defineExpose({
  /** The items drawn now, for an action on the rows on screen. */
  shown,
  /** Clears the search, so an item just added is drawn; and opens a capped list when the item (`match`) is past the first rows. */
  reveal(match?: (item: T) => boolean) {
    query.value = ''
    if (!match || props.whole) return
    const at = props.items.findIndex(match)
    if (at < Math.max(FIRST, limit.value)) return
    if (at < FIRST + STEP) limit.value = FIRST + STEP
    else revealed.value = match
  },
})
</script>

<style scoped>
.shown-head {
  box-sizing: border-box;
  max-width: 100%;
  display: flex;
  min-width: 0;
  max-width: 100%;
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
  min-width: 0;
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

/* Out of sight until it has the keyboard focus. */
.skip-list {
  display: table;
  margin: 0.5rem 0.75rem 0;
}

.skip-list:not(:focus) {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: 0;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}

.shown-more {
  display: flex;
  justify-content: center;
  padding: 0.25rem;
}
</style>
