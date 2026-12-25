<template>
  <!-- The bar above a paged table: page size, the page (a list to jump by), previous and next. On a narrow page the
       table's headings are gone, so the bar also holds the sort. Nothing to page or sort: nothing is drawn. -->
  <nav v-if="sort ? total > 0 : paged" ref="root" class="pager" :class="{ 'sort-only': !paged, compact, pin: pinned }" :aria-label="t('redemption.pages')">
    <span v-if="sort && columns" class="sorter">
      <Select
        :model-value="sort.by"
        :options="columns"
        option-label="label"
        option-value="value"
        :aria-label="t('pager.sortBy')"
        append-to="self"
        data-sort-by
        @update:model-value="sortBy"
      />
      <Button
        :icon="sort.order === 'asc' ? 'pi pi-sort-amount-up' : 'pi pi-sort-amount-down'"
        text
        :aria-label="t(sort.order === 'asc' ? 'pager.asc' : 'pager.desc')"
        data-sort-order
        @click="change('sort', nextSort(sort!, sort!.by, sort!.order))"
      />
    </span>
    <template v-if="paged">
      <Select
        :model-value="size"
        :options="sizeOptions"
        option-label="label"
        option-value="value"
        :aria-label="t('pager.size')"
        append-to="self"
        data-page-size
        @update:model-value="(n: number) => change('size', n)"
      />
      <Select
        :model-value="page"
        :options="pageOptions"
        option-label="label"
        option-value="value"
        :aria-label="t('pager.jump')"
        append-to="self"
        data-page-jump
        @update:model-value="(n: number) => change('page', n)"
      />
      <Button :label="t('redemption.previous')" icon="pi pi-angle-left" text data-page="-1" :disabled="page <= 0" @click="turn(-1)" />
      <Button :label="t('redemption.next')" icon="pi pi-angle-right" icon-pos="right" text data-page="1" :disabled="page + 1 >= pages" @click="turn(1)" />
    </template>
  </nav>
</template>

<script setup lang="ts" generic="C extends string">
import Button from 'openvue/button'
import Select from 'openvue/select'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { type SortColumn, type TableSort, nextSort } from '../../../src/admin/tableSort'
import { PROTO_PAGE_SIZES } from './pageSizes'
import { holdBar, showRowsUnderBar, usePinTop } from './stickyBar'

const props = withDefaults(defineProps<{
  /** 0 for the first page. */
  page: number
  size: number
  /** Rows over all pages. */
  total: number
  /** Neither: a list with nothing to sort by. */
  sort?: TableSort<C>
  columns?: SortColumn<C>[]
  sizes?: number[]
  /** In a list's heading row: one line, the arrows without their words. */
  compact?: boolean
}>(), { sort: undefined, columns: undefined, sizes: () => PROTO_PAGE_SIZES })
const emit = defineEmits<{ page: [number]; size: [number]; sort: [TableSort<C>] }>()
const { t } = useI18n()
const root = ref<HTMLElement>()
// On its own row it pins under the page's top block, whichever row of a long list the reader is at; in a heading row the
// heading pins instead.
const pinTop = usePinTop()
const pinned = computed(() => !props.compact && pinTop.value)
holdBar(root, pinned)

// Up to the smallest size there is one page whatever is chosen.
const paged = computed(() => props.total > props.sizes[0]!)
const pages = computed(() => Math.max(1, Math.ceil(props.total / props.size)))
const sizeOptions = computed(() => props.sizes.map((value) => ({ value, label: t('pager.rows', { n: value }) })))
const pageOptions = computed(() =>
  Array.from({ length: pages.value }, (_, value) => ({ value, label: t('redemption.page', { page: value + 1, pages: pages.value }) })),
)

// Whatever changes the rows shown also keeps their first row clear of the pinned bar.
function change(...args: ['page' | 'size', number] | ['sort', TableSort<C>]) {
  ;(emit as (...a: unknown[]) => void)(...args)
  if (root.value) showRowsUnderBar(root.value)
}

function sortBy(by: C) {
  change('sort', { by, order: props.columns!.find((c) => c.value === by)!.first })
}

async function turn(by: -1 | 1) {
  change('page', props.page + by)
  await nextTick()
  // The button pressed is disabled at the first or last page: the other one takes the focus.
  const a = document.activeElement as HTMLButtonElement | null
  if (!a || a === document.body || a.disabled) root.value?.querySelector<HTMLElement>(`[data-page="${-by}"]`)?.focus()
}
</script>

<style scoped>
.pager {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 0.25rem 0.5rem;
  margin-block: 0.5rem;
}

/* The bar pins as a row of its own, solid over what scrolls under it. */
.pager.pin {
  position: sticky;
  top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px));
  z-index: 4;
  margin-block: 0;
  padding-block: 0.5rem;
  background: var(--p-surface-950);
}

/* In a heading row: previous and next are their arrows, narrow ones, so the four controls fit the width of a side card;
   only where even that is too much do they wrap. */
.pager.compact {
  margin: 0;
}

.pager.compact [data-page] :deep(.p-button-label) {
  display: none;
}

.pager.compact [data-page] {
  width: 2rem;
  padding-inline: 0;
}

/* As tall as every control of a touch screen, so as wide. */
@media (pointer: coarse) {
  .pager.compact [data-page] {
    width: 2.75rem;
  }
}

.sorter {
  display: none;
  align-items: center;
  gap: 0.25rem;
}

.sort-only {
  display: none;
}

/* The card layout of a narrow page (style.css) has no column headings. */
@container view (max-width: 45rem) {
  .sorter {
    display: flex;
  }

  .sort-only {
    display: flex;
  }
}

/* A phone-wide heading row: the sort on a line of its own, then size, page and the arrows sharing one line from the
   left, the menus giving up width, so no arrow is left alone on a line. */
@container view (max-width: 45rem) {
  .pager.compact {
    justify-content: flex-start;
    width: 100%;
  }

  .pager.compact .sorter {
    flex: 1 1 100%;
  }

  .pager.compact > :deep(.p-select) {
    flex: 1 1 0;
    min-width: 0;
  }

  /* The page size is short; the page menu takes what is left, so its "of N" is not cut first. */
  .pager.compact > :deep([data-page-size]) {
    flex: 0 1 auto;
  }

  .pager.compact :deep(.p-select-label) {
    padding-inline: 0.625rem 0.25rem;
  }

  .pager.compact :deep(.p-select-dropdown) {
    width: 2rem;
  }
}
</style>
