<template>
  <!-- Fits the window below 600px instead of the default 25rem width. -->
  <!-- OpenVue autofocuses a toast's close button, which takes the focus a deleted row or replaced form left behind. -->
  <Toast
    position="bottom-right"
    :breakpoints="{ '600px': { width: 'calc(100vw - 2.5rem)' } }"
    :close-button-props="{ autofocus: false }"
    :pt="{ root: { popover: 'manual' } }"
  />
</template>

<script setup lang="ts">
import Toast from 'openvue/toast'
import { nextTick, onBeforeUnmount, onMounted } from 'vue'

// A modal <dialog> is in the browser's top layer, above any z-index. The toasts are a popover there too, shown again
// whenever a toast or a dialog arrives, since the one shown last is on top. They stay put when the dialog closes.
// A modal dialog still makes them inert, so while one is open they can be read but not clicked.
let observer: MutationObserver | undefined

onMounted(async () => {
  await nextTick() // OpenVue teleports the toast container to <body> one tick after mounting.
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
onBeforeUnmount(() => observer?.disconnect())
</script>
