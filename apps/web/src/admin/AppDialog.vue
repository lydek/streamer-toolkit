<template>
  <!-- A modal edit dialog. Esc closes it; a click on the backdrop does not (as the prototype), so a stray click never
       drops what was typed. `close` is emitted after focus went back to the opener. Attributes (class,
       aria-labelledby) go to the <dialog>. `.self`: a cancelled file picker inside fires a `cancel` that bubbles here. -->
  <dialog ref="el" @cancel.self.prevent="close()" @close="onClose" @focusout="onFocusOut">
    <slot />
  </dialog>
</template>

<script setup lang="ts">
import { nextTick, ref } from 'vue'

const emit = defineEmits<{ close: [] }>()
const el = ref<HTMLDialogElement>()
let opener: Element | null = null
let opened = 0

/** Opens with an empty `returnValue`, and remembers what had focus to give it back on close. */
function open() {
  opened++
  // Opened again while open: the focus is inside the dialog, and closing still returns it to the first opener.
  if (!el.value!.open) opener = document.activeElement
  el.value!.returnValue = ''
  el.value!.showModal()
  void nextTick(focusInside)
}

const FIRST =
  'input:not([type=hidden]):not(:disabled), button:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])'

/** The first match that is not inside a nested dialog (a closed one holds buttons that cannot take focus yet). */
function ownFirst(d: HTMLElement, selector: string) {
  return [...d.querySelectorAll<HTMLElement>(selector)].find((e) => e.closest('dialog') === d)
}

/**
 * Focus lands inside the dialog: an `autofocus` element, else the first control. The browser leaves it on the page when
 * the content renders late.
 */
function focusInside() {
  const d = el.value
  if (!d?.open) return
  const now = document.activeElement
  if (now && now !== document.body && now !== d && d.contains(now)) return
  const target = ownFirst(d, '[autofocus]') ?? ownFirst(d, FIRST)
  target?.focus()
}

/**
 * The focused control was removed while the dialog stays open (a confirmation that replaces the form): focus stays in the
 * dialog, on its `autofocus` element or the dialog itself, never on a button the page did not choose.
 */
function onFocusOut(event: FocusEvent) {
  // A click on an empty part of the dialog also blurs, but the control is still there: nothing was removed.
  const gone = event.target as Element
  if (event.relatedTarget) return
  void nextTick(() => {
    // jsdom has no `checkVisibility`.
    if (gone.isConnected && (gone.checkVisibility?.() ?? true)) return
    const d = el.value
    if (!d?.open || (document.activeElement && document.activeElement !== document.body && document.activeElement.isConnected)) return
    const target = ownFirst(d, '[autofocus]') ?? d
    if (!target.hasAttribute('tabindex') && target === d) d.tabIndex = -1
    target.focus()
  })
}

/** When the opener is gone (a deleted row or button), focus would fall to BODY: the page heading takes it. */
function focusPage() {
  // Opened again meanwhile: the focus is where that put it.
  if (el.value?.open) return
  // A browser drops the focus of a hidden or removed element only on its next frame, so "lost" includes still sitting in
  // the closed dialog.
  const now = document.activeElement as HTMLElement | null
  // An opener greyed while its action runs is still there: the page hands its focus on (keepFocus).
  if (now && now !== document.body && now.isConnected && !el.value?.contains(now)) return
  const page = document.querySelector<HTMLElement>('main h1') ?? document.querySelector<HTMLElement>('main')
  if (!page) return
  if (!page.hasAttribute('tabindex')) page.tabIndex = -1
  page.focus({ preventScroll: true })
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
  // After the close handler: it may be what removes the opener.
  void nextTick(focusPage)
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
