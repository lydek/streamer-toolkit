<template>
  <!-- Whether 練唱台 is connected, linking to its page. -->
  <RouterLink to="/singing-booth" class="booth-status" data-booth-status>
    <span class="dot" :class="connected ? 'on' : 'off'" aria-hidden="true"></span>{{ t(connected ? 'singingBooth.connected' : 'singingBooth.off') }}
  </RouterLink>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

defineProps<{ connected: boolean }>()
const { t } = useI18n()
</script>

<style scoped>
/* As the OBS status beside it. */
.booth-status {
  display: inline-flex;
  gap: 0.375rem;
  align-items: center;
  padding: 0.25rem 0.625rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 999px;
  color: var(--p-text-color);
  font-size: 0.875rem;
  text-decoration: none;
}

.booth-status:hover {
  border-color: var(--p-primary-color);
}

.dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
}

.on {
  background: var(--p-green-400);
}

.off {
  background: var(--p-surface-500);
}
</style>
