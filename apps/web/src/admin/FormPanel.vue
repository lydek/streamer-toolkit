<template>
  <!-- A label-left form on a tinted panel (prototype `.card > .rows`): FormRow children, one setting per row. -->
  <section class="form-panel" :class="{ fit }" :aria-labelledby="heading ? id : undefined">
    <slot name="head" />
    <div v-if="heading" class="panel-top">
      <component :is="top ? 'h2' : 'h3'" :id="id" class="panel-head">{{ heading }}</component>
      <!-- A short state at the far end of the heading line. -->
      <slot name="aside" />
    </div>
    <div class="rows"><slot /></div>
    <div v-if="$slots.foot" class="panel-foot"><slot name="foot" /></div>
  </section>
</template>

<script setup lang="ts">
import { useId } from 'vue'

defineProps<{
  heading?: string
  /** Directly under the page title, so an `h2`: no section heading stands between them. */
  top?: boolean
  /** A card of short label + control rows on its own: it ends at 36rem instead of spreading the controls across the
   * page (prototype `.card.fit`). Not for a panel beside a preview, which fills its column. */
  fit?: boolean
}>()
const id = useId()
</script>

<style scoped>
/* Its rows stack their label over the field when the panel itself is narrow (FormRow). */
.form-panel {
  container-type: inline-size;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.form-panel.fit {
  max-width: 36rem;
}

.panel-top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.25rem 0.75rem;
  padding: 0.75rem 1rem 0;
}

.panel-head {
  margin: 0;
  font-size: 1.0625rem;
}

/* The label column is as wide as the longest label (up to 12rem), not a fixed 12rem beside a two-word label; switch rows
   keep their own columns (FormRow). */
.rows {
  display: grid;
  grid-template-columns: fit-content(12rem) minmax(0, 1fr);
  column-gap: 1.5rem;
  padding: 0 1rem;
}

.rows > :deep(*) {
  grid-column: 1 / -1;
}

.rows > :deep(.form-row:not(.end)) {
  grid-template-columns: subgrid;
}

@container (max-width: 34rem) {
  .rows > :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }
}

.panel-foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  padding: 0.75rem 1rem;
  border-top: 1px solid var(--p-surface-800);
}

/* The card's actions sit at the right end, after any note (prototype). */
.panel-foot > :deep(.p-button:first-of-type) {
  margin-left: auto;
}
</style>
