<template>
  <!-- What the last profile switch did, with 復原 (home and 設定 › 設定檔). -->
  <div v-if="profiles.done" class="pf-done" role="status">
    <i class="pi pi-check" aria-hidden="true"></i>
    <span>{{ profiles.done }}</span>
    <Button :label="t('appBar.undo')" text size="small" @click="undoProfile(); emit('closed')" />
    <Button icon="pi pi-times" text rounded size="small" :aria-label="t('app.close')" @click="profiles.done = ''; emit('closed')" />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useI18n } from 'vue-i18n'
import { profiles, undoProfile } from './profiles'

const { t } = useI18n()
const emit = defineEmits<{ closed: [] }>()
</script>

<style scoped>
.pf-done {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
  padding: 0.5rem 0.75rem;
  border-radius: 6px;
  background: color-mix(in srgb, var(--p-primary-color) 14%, var(--p-surface-900));
}

.pf-done > span {
  flex: 1 1 12rem;
  min-width: 0;
}
</style>
