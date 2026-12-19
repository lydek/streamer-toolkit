<template>
  <!-- A page's filters and its pager as one bar: on a wide window it stays pinned under the page's top, so changing a
       filter or turning the page never means scrolling back up (prototype). -->
  <div ref="root" class="list-bar" :class="{ pin: pinned }"><slot /></div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { holdBar, usePinTop } from './stickyBar'

// A bar taller than this (about two lines once wrapped) does not pin, as in ShownList; a margin each way keeps one near
// the limit from pinning and unpinning every frame (pinning pads it).
const TALL = 100
const TALL_MARGIN = 20

const root = ref<HTMLElement>()
const pinTop = usePinTop()
const tall = ref(false)
const pinned = computed(() => pinTop.value && !tall.value)
const watchHeight =
  typeof ResizeObserver === 'undefined'
    ? undefined
    : new ResizeObserver(() => {
        const h = root.value?.offsetHeight ?? 0
        tall.value = tall.value ? h > TALL - TALL_MARGIN : h > TALL + TALL_MARGIN
      })
onMounted(() => root.value && watchHeight?.observe(root.value))
onBeforeUnmount(() => watchHeight?.disconnect())
holdBar(root, pinned)
</script>

<style scoped>
.list-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 0.5rem 1rem;
}

/* The pager sits at the end of the first line; whatever else is in the bar (an open filter form) takes a line below. */
.list-bar > :deep(.pager) {
  flex: 0 1 auto;
  max-width: 100%;
  margin: 0 0 0 auto;
}

.list-bar > :deep(.filters) {
  flex: 1 1 auto;
  min-width: 0;
}

/* Wide enough for it on one line; a narrower card lets it scroll away as it always did. Solid, so the rows do not show
   through. */
@container view (min-width: 45rem) {
  .list-bar.pin {
    position: sticky;
    top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px));
    z-index: 4;
    padding-block: 0.5rem;
    background: var(--p-surface-950);
  }

  /* The tint and padding of a filter form are for a form on its own; in the bar the bar's rows carry it. */
  .list-bar.pin > :deep(form.filters:not(.open)) {
    margin-top: 0;
    padding: 0;
    background: none;
  }

  /* An open filter form is too tall to hold in view. */
  .list-bar.pin:has(:deep(.filters.open)) {
    position: static;
  }
}
</style>
