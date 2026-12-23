<!-- A list row's delete: pressed, it asks first. 確定刪除 never sits where the trash can was, and the next row, once it
     moves up, only shows its own trash can, so a double press deletes nothing. The keyboard lands on
     取消 for the same reason: Enter held down or pressed twice asks and takes it back. -->
<template>
  <span class="delete" :role="asking ? 'group' : undefined" :aria-label="asking ? label : undefined" @keydown.esc="escape">
    <template v-if="asking">
      <Button :label="t('deleteButton.confirm')" severity="danger" size="small" :disabled="disabled" @click="secondPress($event) || confirm()" />
      <Button ref="cancelButton" :label="t('deleteButton.cancel')" severity="secondary" size="small" @click="close" />
    </template>
    <Button v-else ref="trash" icon="pi pi-trash" text severity="danger" :aria-label="label" :disabled="disabled" @click="ask" />
  </span>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { keepFocus, secondPress } from './page'

/** `label` names what goes, e.g. 「刪除：{name}」; `disabled` while it is on its way. */
const props = defineProps<{ label: string; disabled?: boolean }>()
const emit = defineEmits<{ delete: [] }>()
const { t } = useI18n()
const asking = ref(false)
const trash = ref<{ $el: HTMLElement }>()
const cancelButton = ref<{ $el: HTMLElement }>()

function ask() {
  asking.value = true
  void keepFocus(() => cancelButton.value?.$el)
}
function close() {
  asking.value = false
  void keepFocus(() => trash.value?.$el)
}
/** Takes back only the question: a drawer or dialog around it stays open. */
function escape(e: KeyboardEvent) {
  if (!asking.value) return
  e.preventDefault()
  e.stopPropagation()
  close()
}
function confirm() {
  // A second press before it is redrawn.
  if (!asking.value) return
  close()
  sent = true
  emit('delete')
}
// Disabled meanwhile, the trash can lost the focus: refused, it is still here and gets it back.
let sent = false
watch(
  () => props.disabled,
  (on) => {
    if (on || !sent) return
    sent = false
    void keepFocus(() => trash.value?.$el)
  },
)
</script>

<style scoped>
.delete {
  display: inline-flex;
  gap: 0.25rem;
}
</style>
