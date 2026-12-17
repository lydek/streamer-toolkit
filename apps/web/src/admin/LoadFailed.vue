<!-- A list that could not be read: why, and a way to ask again. Shown in place of the list, never beside an "empty" notice. -->
<template>
  <p role="alert" class="load-failed">
    <span>{{ message }}</span>
    <Button v-if="retryable" :label="t('loadFailed.retry')" icon="pi pi-refresh" text size="small" @click="emit('retry')" />
  </p>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useI18n } from 'vue-i18n'

/** `retryable` is false when asking again would give the same answer, e.g. a filter the Host refused. */
withDefaults(defineProps<{ message: string; retryable?: boolean }>(), { retryable: true })
const emit = defineEmits<{ retry: [] }>()
const { t } = useI18n()
</script>

<style scoped>
.load-failed {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
  margin: 0;
}
</style>
