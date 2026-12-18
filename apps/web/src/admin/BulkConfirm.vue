<template>
  <!-- A dialog, not a second press in place: a double click or a held Enter must not delete. The focus starts on 取消.
       Not drawn until asked for: its 刪除 would otherwise be on the page beside a row dialog's. -->
  <AppDialog v-if="asking" ref="dialog" class="sheet" :aria-labelledby="titleId" @close="asking = false">
    <h2 :id="titleId">{{ title }}</h2>
    <div class="buttons sheet-actions">
      <Button :label="confirmLabel" severity="danger" data-bulk-confirm :disabled="disabled" @click="confirm" />
      <Button :label="cancelLabel" text autofocus @click="dialog?.close()" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { nextTick, ref, useId, watch } from 'vue'
import AppDialog from './AppDialog.vue'

defineProps<{ title: string; confirmLabel: string; cancelLabel: string; disabled?: boolean }>()
const emit = defineEmits<{ confirm: [] }>()
/** True opens the dialog; setting it false closes it properly, so the focus goes back to the opener. */
const asking = defineModel<boolean>('asking', { required: true })
const dialog = ref<InstanceType<typeof AppDialog>>()
const titleId = useId()

watch(asking, async (on) => {
  if (!on) return dialog.value?.close()
  await nextTick()
  dialog.value?.open()
})

function confirm() {
  dialog.value?.close()
  emit('confirm')
}
</script>
