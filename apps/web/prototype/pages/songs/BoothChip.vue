<template>
  <!-- A request's accompaniment in 練唱台; a missing or failed one is a button that prepares it. -->
  <button
    v-if="preparable(state)"
    type="button"
    class="bt"
    :class="LOOK[state]"
    :aria-label="t('singingBooth.prepareLabel', { title, state: t(`singingBooth.state.${state}`) })"
    :disabled="disabled"
    :data-booth-state="state"
    @click="emit('prepare')"
  >
    {{ t(`singingBooth.state.${state}`) }}
  </button>
  <span v-else class="bt" :class="LOOK[state]" :data-booth-state="state">
    <i v-if="state === 'preparing'" class="pi pi-spin pi-spinner" aria-hidden="true"></i>{{ t(`singingBooth.state.${state}`) }}
  </span>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { type BoothState, preparable } from '../../../src/admin/singingBooth'

defineProps<{ state: BoothState; title: string; disabled?: boolean }>()
const emit = defineEmits<{ prepare: [] }>()
const { t } = useI18n()

const LOOK: Record<BoothState, string> = {
  ready: 'tint-green',
  preparing: 'tint-blue',
  failed: 'tint-red',
  missing: 'tint-muted',
  no_link: 'none',
}
</script>

<style scoped>
.bt {
  display: inline-flex;
  flex-shrink: 0;
  align-items: center;
  gap: 0.375rem;
  padding: 0.125rem 0.625rem;
  border: 0;
  border-radius: 999px;
  font: inherit;
  font-size: 0.8125rem;
  white-space: nowrap;
}

/* The old prototype's note mark; a chip that carries its own icon has none. */
.bt::before {
  content: '\266B';
}

.bt:has(.pi)::before {
  content: none;
}

/* The button chip is as tall as the app's small buttons; the status chips beside it are not controls. */
button.bt {
  min-height: 2rem;
  padding-inline: 0.75rem;
  cursor: pointer;
}

button.bt:hover:not(:disabled) {
  filter: brightness(1.2);
}

button.bt:disabled {
  cursor: default;
  opacity: 0.6;
}

.none {
  background: transparent;
  color: var(--p-text-muted-color);
}
</style>
