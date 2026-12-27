<!-- A column heading that sorts its table. The icon and `aria-sort` say how; no extra text. -->
<template>
  <th scope="col" :aria-sort="active ? (sort.order === 'asc' ? 'ascending' : 'descending') : undefined">
    <button type="button" class="sort-th" :class="{ active }" @click="press">
      <slot /><i :class="['pi', icon]" aria-hidden="true"></i>
    </button>
  </th>
</template>

<script setup lang="ts" generic="C extends string">
import { computed } from 'vue'
import { showRowsUnderBar } from './stickyBar'
import { type SortOrder, type TableSort, nextSort } from './tableSort'

const props = withDefaults(defineProps<{ column: C; sort: TableSort<C>; first?: SortOrder }>(), { first: 'asc' })
const emit = defineEmits<{ sort: [TableSort<C>] }>()

function press() {
  emit('sort', nextSort(props.sort, props.column, props.first))
  // As the pager does: the first rows of the new order are not left above the pinned bar.
  const bar = document.querySelector<HTMLElement>('main .list-bar')
  if (bar) showRowsUnderBar(bar)
}

const active = computed(() => props.sort.by === props.column)
const icon = computed(() => (!active.value ? 'pi-sort-alt' : props.sort.order === 'asc' ? 'pi-sort-amount-up' : 'pi-sort-amount-down'))
</script>

<style scoped>
.sort-th {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  min-height: 0;
  margin: -0.25rem;
  padding: 0.25rem;
  border: 0;
  border-radius: 4px;
  background: none;
  color: inherit;
  font: inherit;
  text-align: inherit;
  cursor: pointer;
}

/* As tall as every control on a touch screen (style.css). */
@media (pointer: coarse) {
  .sort-th {
    min-height: 2.75rem;
  }
}

.sort-th:hover,
.sort-th.active {
  color: var(--p-text-color);
}

.sort-th .pi {
  font-size: 0.75rem;
}

/* The other columns show that they sort only once the pointer or the focus is on them, so the row stays quiet. */
.sort-th:not(.active) .pi {
  opacity: 0.45;
}
</style>
