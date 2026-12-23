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

/** Opens with an empty `returnValue`, and remembers what had focus to give it back on close. */
function open() {
  opener = document.activeElement
  el.value!.returnValue = ''
  el.value!.showModal()
}

function close(returnValue?: string) {
  el.value?.close(returnValue)
}

function onClose() {
  if (opener?.isConnected && opener instanceof HTMLElement) opener.focus()
  opener = null
  emit('close')
}

defineExpose({
  open,
  close,
  get isOpen() {
    return el.value?.open ?? false
  },
  get returnValue() {
    return el.value?.returnValue ?? ''
  },
})
</script>
