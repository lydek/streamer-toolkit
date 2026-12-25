<template>
  <!-- A question before something happens. `danger` is for what cannot be taken back, or stops what is running (a deletion,
       a sign-out): the focus is on 取消 then, so a stray Enter confirms nothing. A cancel gives the focus back to what opened
       it (AppDialog). -->
  <AppDialog ref="el" class="sheet confirm" :aria-labelledby="titleId" @close="onClose">
    <h2 :id="titleId">{{ shown?.title }}</h2>
    <p>{{ shown?.text }}</p>
    <ul v-if="shown?.lines?.length">
      <li v-for="line in shown.lines" :key="line">{{ line }}</li>
    </ul>
    <div class="buttons sheet-actions">
      <Button :label="t('features.cancel')" text :autofocus="danger" @click="el?.close()" />
      <Button :label="shown?.ok" :severity="danger ? 'danger' : undefined" :autofocus="!danger" @click="el?.close('ok')" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from './AppDialog.vue'

export interface Confirm {
  title: string
  text: string
  /** What else to know, one point each. */
  lines?: string[]
  ok: string
}

defineProps<{ danger?: boolean }>()
const emit = defineEmits<{ cancel: [] }>()
const { t } = useI18n()
const titleId = useId()
const el = ref<InstanceType<typeof AppDialog>>()
const shown = ref<Confirm & { then: () => void }>()

/** Shows `c`; `then` runs once it is confirmed, and a cancel emits `cancel`. */
function ask(c: Confirm & { then: () => void }) {
  shown.value = c
  el.value?.open()
}
function onClose() {
  if (el.value?.returnValue === 'ok') shown.value?.then()
  else emit('cancel')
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
.confirm p,
.confirm ul {
  margin: 0;
}
</style>
