<template>
  <!-- Under a drawer's list that shows only its first DRAWER_ROWS: the way to the rest, or how many where no page has them. -->
  <p v-if="total > DRAWER_ROWS" class="drawer-more">
    <RouterLink v-if="to" :to="to">{{ t('drawer.showAll', { n: total }) }}</RouterLink>
    <span v-else>+{{ total - DRAWER_ROWS }}</span>
  </p>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { DRAWER_ROWS } from './drawer'

defineProps<{ total: number; to?: string }>()
const { t } = useI18n()
</script>

<style scoped>
.drawer-more {
  margin: 0.5rem 0 0;
  font-size: 0.875rem;
  color: var(--p-text-muted-color);
}
</style>
