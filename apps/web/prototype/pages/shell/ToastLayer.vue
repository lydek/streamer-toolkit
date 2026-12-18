<template>
  <!-- Fits the window below 600px instead of the default 25rem width. -->
  <!-- OpenVue autofocuses a toast's close button, which takes the focus a deleted row or replaced form left behind. -->
  <Toast
    ref="toast"
    position="bottom-right"
    :breakpoints="{ '600px': { width: 'calc(100vw - 2.5rem)' } }"
    :close-button-props="{ autofocus: false }"
    :pt="{ root: { popover: 'manual' } }"
  >
    <!-- A title says what kind of message it is (完成、提示、注意、失敗), so the colour is not the only cue. -->
    <template #message="{ message }">
      <i :class="['p-toast-message-icon', ICONS[message.severity as keyof typeof ICONS]]" aria-hidden="true"></i>
      <div class="p-toast-message-text">
        <span class="p-toast-summary">{{ t(`appBar.toast.${message.severity}`) }}</span>
        <div class="p-toast-detail">{{ message.summary }}</div>
      </div>
    </template>
  </Toast>
</template>

<script setup lang="ts">
import Toast from 'openvue/toast'
import { nextTick, onBeforeUnmount, onMounted, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { cappedToasts, type ShownToast } from '../../../src/admin/toasts'

const { t } = useI18n()
// OpenVue's Toast keeps what it draws in `messages` and has no limit of its own.
// shortcut: this rewrites OpenVue's internal `messages`, which an upgrade may rename; ToastLayer.test.ts fails then,
// and the merge and cap move to a wrapper around `toast.add`.
const toast = useTemplateRef<{ messages: ShownToast[] }>('toast')
watch(
  () => toast.value?.messages,
  (list) => {
    if (!list) return
    const next = cappedToasts(list, (summary, n) => t('toast.times', { summary, n }))
    if (next !== list) toast.value!.messages = next
  },
  { flush: 'sync' },
)
const ICONS = {
  success: 'pi pi-check-circle',
  info: 'pi pi-info-circle',
  warn: 'pi pi-exclamation-triangle',
  error: 'pi pi-times-circle',
}

// A modal <dialog> is in the browser's top layer, above any z-index. The toasts are a popover there too, shown again
// whenever a toast or a dialog arrives, since the one shown last is on top. They stay put when the dialog closes.
// A modal dialog still makes them inert, so while one is open they can be read but not clicked.
let observer: MutationObserver | undefined
let gone = false

onMounted(async () => {
  await nextTick() // OpenVue teleports the toast container to <body> one tick after mounting.
  if (gone) return
  const layer = document.querySelector<HTMLElement>('.p-toast[popover]')
  if (!layer?.showPopover) return // jsdom has no popovers
  layer.showPopover()
  observer = new MutationObserver(() => {
    // Only a modal dialog covers them; re-showing otherwise would drop the focus on a toast's close button.
    if (!document.querySelector('dialog:modal')) return
    layer.hidePopover()
    layer.showPopover()
  })
  observer.observe(layer, { childList: true, subtree: true })
  observer.observe(document.body, { subtree: true, attributeFilter: ['open'] })
})
onBeforeUnmount(() => {
  gone = true
  observer?.disconnect()
})
</script>
