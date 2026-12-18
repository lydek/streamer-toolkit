<template>
  <!-- The pinned message above a chat list (chat log page, docked panel). Viewer input only ever goes in as text. -->
  <div v-if="pinned" class="pinned" data-pinned>
    <i class="pi pi-thumbtack" aria-hidden="true"></i>
    <!-- The whole text stays in the title when a long one is cut. -->
    <span class="text" :title="pinned.text ?? undefined"
      ><b>{{ t('chat.pinned') }}</b
      >{{ t('app.colon') }}{{ pinned.text ?? t('chat.pinnedUnavailable') }}</span
    >
    <Button :label="t('chat.unpin')" text size="small" @click="unpin(pinned.messageId)" />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useI18n } from 'vue-i18n'
import type { Schemas } from './api'
import { useChatPin } from './chatPin'

defineProps<{ pinned: Schemas['PinnedMessage'] | null }>()
const { t } = useI18n()
const { unpin } = useChatPin()
</script>

<style scoped>
.pinned {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  padding: 0.5rem 1rem;
  border-bottom: 1px solid var(--p-surface-800);
  background: color-mix(in srgb, var(--p-primary-color) 12%, transparent);
  font-size: 0.875rem;
}

.pinned > i {
  color: var(--p-primary-color);
}

.text {
  display: -webkit-box;
  flex: 1;
  min-width: 0;
  overflow: hidden;
  overflow-wrap: anywhere;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 3;
  line-clamp: 3;
}

.pinned :deep(.p-button) {
  flex: none;
}
</style>
