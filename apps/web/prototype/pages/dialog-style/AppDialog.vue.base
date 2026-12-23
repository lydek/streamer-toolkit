<template>
  <!-- A modal edit dialog. Esc closes it; a click on the backdrop does not (as the prototype), so a stray click never
       drops what was typed. `close` is emitted after focus went back to the opener. Attributes (class,
       aria-labelledby) go to the <dialog>. `.self`: a cancelled file picker inside fires a `cancel` that bubbles here. -->
  <dialog ref="el" @cancel.self.prevent="close()" @close="onClose">
    <slot />
  </dialog>
</template>

<script setup lang="ts">
import { ref } from 'vue'

const emit = defineEmits<{ close: [] }>()
const el = ref<HTMLDialogElement>()
let opener: Element | null = null
let opened = 0

/** Opens with an empty `returnValue`, and remembers what had focus to give it back on close. */
function open() {
  opened++
  opener = document.activeElement
  el.value!.returnValue = ''
  el.value!.showModal()
}

function close(returnValue?: string) {
  el.value?.close(returnValue)
}

/** Whether the dialog is still on screen as it was opened now, for what finishes after a request. */
function session() {
  const mine = opened
  return () => mine === opened && !!el.value?.open
}

function onClose() {
  if (opener?.isConnected && opener instanceof HTMLElement) opener.focus()
  opener = null
  emit('close')
}

defineExpose({
  open,
  close,
  session,
  get isOpen() {
    return el.value?.open ?? false
  },
  get returnValue() {
    return el.value?.returnValue ?? ''
  },
})
</script>
