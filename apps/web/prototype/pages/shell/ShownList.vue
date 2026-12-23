<template>
  <!-- A list that grows with use: one page of its rows at a time, so the page stays as tall however many there are,
       and a search box once it is longer. The heading row is drawn here, so the box sits in it. `more` is for a queue,
       whose order runs across pages: its first rows with a way to the rest. `whole` draws every row and keeps the
       search; `skip` adds a link over a long list that moves keyboard focus past the rows. -->
  <div v-if="$slots.head || $slots.action || searchable || expanded || paged" ref="bar" class="shown-head" :class="[headClass, { 'bar-pin': barPinned, 'page-bar': barPinned && !tblTop }]">
    <slot name="head" />
    <!-- Search and pager are one group: on one line when there is room, under the heading as a pair when there is not.
         It pins with the heading, so the rows can be turned from anywhere in the list. -->
    <div v-if="searchable || expanded || paged || $slots.action" class="shown-end">
    <div v-if="searchable || expanded || paged" class="shown-tools">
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
      <TablePager v-if="paged" compact class="shown-pager" :page="current" :size="size" :total="matched.length" :sizes="sizes" @page="(n: number) => (page = n)" @size="resize" />
    </div>
    <div v-if="$slots.action" class="shown-action"><slot name="action" /></div>
    </div>
  </div>
  <SkipList :rows="skip ? shown.length : 0">
    <slot :items="shown" :matched="matched.length" :beside="besideMatched" />
    <p v-if="find === undefined && needle && !matched.length && !besideMatched.length" class="shown-none" role="status">{{ t('shownList.none') }}</p>
  </SkipList>
  <div v-if="more && matched.length > FIRST" ref="moreEl" class="shown-more">
    <Button :label="moreLabel" text size="small" :aria-expanded="expanded" @click="rest > 0 ? showMore() : collapse()" />
    <Button v-if="expanded && rest > 0" :label="t('shownList.less')" text size="small" @click="collapse" />
  </div>
</template>

<script setup lang="ts" generic="T">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import TablePager from './TablePager.vue'
import { PROTO_PAGE_SIZES } from './pageSizes'
import { holdBar, usePinTop } from './stickyBar'
import SkipList, { LONG_LIST } from '../../../src/admin/SkipList.vue'

const FIRST = 10
// Rows one press adds to a long list: drawing a thousand at once takes seconds.
const STEP = 50
const SEARCH_ABOVE = LONG_LIST
// A heading row taller than this (about two lines) does not pin.
const TALL = 100
// Twice this is more than the padding a pinned bar adds (1rem in all, 24px at the largest text size).
const TALL_MARGIN = 20

const props = defineProps<{
  items: readonly T[]
  /** The search box's name and placeholder. */
  label: string
  /** What the search reads of an item. */
  text: (item: T) => string
  /** Items drawn whatever the limit and the search say, e.g. the one being edited. */
  keep?: (item: T) => boolean
  headClass?: string
  // Pin the heading and search under the page's top block on a long page (a list that is one card is pinned by its tbl-top).
  pin?: boolean
  /** Never pins: another bar of the same card holds the spot under the page's top block. */
  unpin?: boolean
  /** Draws every row: no pages. The search stays. */
  whole?: boolean
  /** No pages: the first rows and "show more", for a list whose order is worked on. */
  more?: boolean
  /** The page sizes offered, the first one to start with. */
  sizes?: number[]
  /** A link over a long list that moves the keyboard focus past it. */
  skip?: boolean
  /** No search box however long the list is, for rows the page searches itself. */
  noSearch?: boolean
  /** Items the page draws in full beside the pages: counted for the search box, and handed back as the search leaves them. */
  beside?: readonly T[]
  /** The search text of a box the page draws itself: no box and no "nothing found" line are drawn here. */
  find?: string
}>()
const sizes = computed(() => props.sizes ?? PROTO_PAGE_SIZES)
defineSlots<{ head?: () => unknown; action?: () => unknown; default: (props: { items: T[]; matched: number; beside: readonly T[] }) => unknown }>()
const { t } = useI18n()

const query = ref('')
const bar = ref<HTMLElement>()
const pinTop = usePinTop()
const limit = ref(FIRST)
const page = ref(0)
const size = ref(sizes.value[0]!)
function resize(n: number) {
  size.value = n
  page.value = 0
}
// An item revealed far down the list, drawn on its own instead of with every row above it.
const revealed = shallowRef<(item: T) => boolean>()
const moreEl = ref<HTMLElement>()
const needle = computed(() => (props.find ?? query.value).trim().toLowerCase())
watch(
  () => props.find,
  () => {
    limit.value = FIRST
    page.value = 0
    revealed.value = undefined
  },
)
// The box stays while it holds text, also when deletions take the list under the threshold.
const searchable = computed(
  () => !props.noSearch && props.find === undefined && (props.items.length + (props.beside?.length ?? 0) > SEARCH_ABOVE || !!query.value),
)
const found = (items: readonly T[]) => (needle.value ? items.filter((i) => props.text(i).toLowerCase().includes(needle.value)) : items)
const matched = computed(() => found(props.items))
const besideMatched = computed(() => found(props.beside ?? []))
const paged = computed(() => !props.whole && !props.more && matched.value.length > sizes.value[0]!)
// Deleting the last row of the last page leaves the page before it.
const current = computed(() => Math.min(page.value, Math.max(0, Math.ceil(matched.value.length / size.value) - 1)))
// A revealed item turns to its page, once it is in the list.
const target = shallowRef<(item: T) => boolean>()
watch([target, () => props.items, () => props.items.length], () => {
  if (!target.value) return
  const at = matched.value.findIndex(target.value)
  if (at < 0) return
  page.value = Math.floor(at / size.value)
  target.value = undefined
})
const shown = computed(() => {
  if (props.whole) return [...matched.value]
  const from = props.more ? 0 : current.value * size.value
  const open = new Set(matched.value.slice(from, from + (props.more ? limit.value : size.value)))
  return props.items.filter((i) => open.has(i) || props.keep?.(i) || revealed.value?.(i))
})
// The heading row of any list with a search or pages pins, so the rows can be searched and turned from wherever the reader is; the
// column names pin under it. One that is three lines tall in a narrow card is left to scroll: it would take the window.
const tblTop = computed(() => /\btbl-top\b/.test(props.headClass ?? ''))
const tall = ref(false)
const barPinned = computed(() => pinTop.value && !props.unpin && !tall.value && (props.pin || searchable.value || paged.value))
// Pinning pads the bar and keeps its title to one line, so it changes the height it is judged by: a margin each way
// keeps a bar near TALL from pinning and unpinning every frame.
const watchHeight =
  typeof ResizeObserver === 'undefined'
    ? undefined
    : new ResizeObserver(() => {
        const h = bar.value?.offsetHeight ?? 0
        tall.value = tall.value ? h > TALL - TALL_MARGIN : h > TALL + TALL_MARGIN
      })
onMounted(() => bar.value && watchHeight?.observe(bar.value))
watch(bar, (el, was) => {
  if (was) watchHeight?.unobserve(was)
  if (el) watchHeight?.observe(el)
})
onBeforeUnmount(() => watchHeight?.disconnect())
// An unpinned bar leaves --list-bar-h to the bar that does pin in the same card.
if (!props.unpin) holdBar(bar, barPinned)
const expanded = computed(() => !!props.more && limit.value > FIRST && matched.value.length > FIRST)
const rest = computed(() => matched.value.length - limit.value)
const moreLabel = computed(() => {
  if (rest.value > STEP) return t('shownList.more', { n: STEP })
  return rest.value > 0 ? t('shownList.all', { n: matched.value.length }) : t('shownList.less')
})

function search(value: string | undefined) {
  query.value = value ?? ''
  limit.value = FIRST
  page.value = 0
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
  if (document.activeElement === document.body) moreEl.value?.querySelector('button')?.focus({ preventScroll: true })
  moreEl.value?.scrollIntoView?.({ block: 'nearest' })
}

defineExpose({
  /** The items drawn now, for an action on the rows on screen. */
  shown,
  /** Clears the search, so an item just added is drawn; and opens a capped list when the item (`match`) is past the first rows. */
  reveal(match?: (item: T) => boolean) {
    query.value = ''
    if (!match || props.whole) return
    if (!props.more) return void (target.value = match)
    const at = props.items.findIndex(match)
    if (at < Math.max(FIRST, limit.value)) return
    if (at < FIRST + STEP) limit.value = FIRST + STEP
    else revealed.value = match
  },
})
</script>

<style>
/* A card without a table has nothing to scroll sideways, so it must not be a scroll box: a heading pinned in it would bind to
   the card, not the page, and sit pushed down inside the card by the app bar's height. */
.tbl-wrap:has(> .shown-head.bar-pin):not(:has(table)) {
  overflow-x: clip;
}
</style>

<style scoped>
.shown-head {
  box-sizing: border-box;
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

/* Everything after the heading, at the right: where it does not fit beside the heading it goes under it, still at the right,
   and an action that does not fit beside the search and pager goes under those. */
.shown-end,
.shown-tools {
  display: flex;
  flex: 0 1 auto;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 0.5rem 0.75rem;
  min-width: 0;
  max-width: 100%;
}

.shown-end {
  margin-left: auto;
}

.shown-search {
  /* The width as well as the basis: the group's own width counts the box at this size, not the one a bare input has. */
  width: 16rem;
  flex: 0 1 16rem;
  min-width: 6rem;
  max-width: 100%;
}

/* Several actions wrap among themselves rather than running off the card's edge. */
.shown-action {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

/* A narrow card (a phone): the tools start at the left edge under the heading, the search box on a line of its own, so
   nothing hangs at the right edge or is indented by the part of the line that is left over. */
@container view (max-width: 44.99rem) {
  .shown-end,
  .shown-tools {
    justify-content: flex-start;
    width: 100%;
    margin-left: 0;
  }

  .shown-search {
    flex-basis: 100%;
    width: 100%;
  }
}


.shown-none {
  margin: 0;
  padding: 0.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  text-align: center;
}

/* A card wide enough for it keeps the heading, search and pager on one line and pins that line under the page's top block;
   a narrower one lets them wrap and scrolls them away, as it always did. Solid, so the rows do not show through. */
@container view (min-width: 45rem) {
  .tbl-top.bar-pin {
    position: sticky;
    top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px));
    z-index: 4;
    padding-bottom: 0.5rem;
    background: var(--p-surface-900);
    box-shadow: 0 1px 0 var(--p-content-border-color);
  }

  /* On the page itself, not in a card: the page's color. */
  .shown-head.bar-pin:not(.tbl-top) {
    position: sticky;
    top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px));
    z-index: 4;
    align-self: stretch;
    justify-self: stretch;
    padding-block: 0.5rem;
    background: var(--page-bar-bg, var(--p-surface-950));
    box-shadow: 0 1px 0 var(--p-content-border-color);
  }

  .bar-pin .shown-action {
    flex: none;
    white-space: nowrap;
  }

  .bar-pin :deep(.tbl-head) {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
}

.shown-more {
  display: flex;
  justify-content: center;
  padding: 0.25rem;
}
</style>
