<template>
  <button type="button" :class="['light', light.state]" :aria-label="t('app.labelled', { label: name, value: t(light.key) })">
    <span class="dot" aria-hidden="true"></span>
    <span>{{ name }}</span>
    <span class="light-text">{{ t(light.key) }}</span>
  </button>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import type { Light } from './status'

defineProps<{ name: string; light: Light }>()
const { t } = useI18n()
</script>

<style scoped>
/* A borderless pill with a colored dot (prototype .pill); the text says the state, so color is never the only cue. */
.light {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.375rem 0.75rem;
  border: 0;
  border-radius: 999px;
  background: var(--p-surface-900);
  color: inherit;
  font: inherit;
  font-size: 0.875rem;
  cursor: pointer;
}

.light:hover {
  background: var(--p-surface-800);
}

.dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
}

.connected .dot {
  background: var(--p-green-400);
}

.reconnecting .dot {
  background: var(--p-yellow-400);
}

.error .dot {
  background: var(--p-red-400);
}

.loading .dot {
  background: var(--p-surface-500);
}

/* Narrow widths keep the name and dot; the state stays in aria-label. */
@media (max-width: 599.98px) {
  .light-text {
    display: none;
  }
}
</style>
