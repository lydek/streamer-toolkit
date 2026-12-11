<template>
  <!-- Asked before something that cannot be taken back (a deleted message, a timeout, a ban): FeatureConfirm with the
       focus on 取消, so a stray Enter confirms nothing, and the confirming button in the danger colour. A cancel gives the
       focus back to what opened it (AppDialog). -->
  <AppDialog ref="el" class="sheet confirm" aria-labelledby="danger-confirm-title" @close="onClose">
    <h2 id="danger-confirm-title">{{ shown?.title }}</h2>
    <p>{{ shown?.text }}</p>
    <div class="buttons sheet-actions">
      <Button :label="shown?.ok" severity="danger" @click="el?.close('ok')" />
      <Button :label="t('features.cancel')" text autofocus @click="el?.close()" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'

const { t } = useI18n()
const el = ref<InstanceType<typeof AppDialog>>()
const shown = ref<{ title: string; text: string; ok: string; then: () => void }>()

/** Shows `c`; `then` runs once it is confirmed. */
function ask(c: { title: string; text: string; ok: string; then: () => void }) {
  shown.value = c
  el.value?.open()
}
function onClose() {
  if (el.value?.returnValue === 'ok') shown.value?.then()
}
defineExpose({ ask })
</script>

<style scoped>
.confirm {
  max-width: min(28rem, calc(100vw - 2rem));
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
  background: var(--p-content-background);
  color: var(--p-text-color);
}

.confirm[open] {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.confirm::backdrop {
  background: rgb(0 0 0 / 0.6);
}

.confirm h2,
.confirm p {
  margin: 0;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}
</style>
