<template>
  <!-- A tab's waiting items: the number for the eye, a phrase for screen readers; nothing when there are none. `say`:
       another phrase, shown on hover too, where the number is not about the tab it sits on. -->
  <template v-if="n > 0">
    <span class="pending-count" aria-hidden="true" :title="say">{{ badgeText(n) }}</span>
    <span class="sr-only">{{ say ?? t('nav.pending', { n }) }}</span>
  </template>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { badgeText } from './units'

defineProps<{ n: number; say?: string }>()
const { t } = useI18n()
</script>

<style scoped>
.pending-count {
  min-width: 1.25rem;
  margin-left: 0.25rem;
  padding: 0 0.375rem;
  border-radius: 999px;
  background: var(--p-primary-color);
  color: var(--p-primary-contrast-color);
  font-size: 0.6875rem;
  font-weight: 700;
  line-height: 1.25rem;
  text-align: center;
}
</style>
