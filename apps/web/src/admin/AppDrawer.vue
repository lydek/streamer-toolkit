<template>
  <!-- Wider than 900px: a non-modal aside beside the tiles. Otherwise a modal bottom sheet. Teleport moves the same
       content between them, so inputs, component state and listeners survive (see drawer.ts for usage). -->
  <aside ref="aside" class="drawer-aside" :hidden="!isOpen || modal" :aria-labelledby="titleId" />
  <dialog
    ref="dialog"
    class="drawer-dialog"
    :aria-labelledby="titleId"
    @cancel.self.prevent="close"
    @close="onDialogClose"
    @pointerdown="onPointerdown"
    @click="onClick"
  />
  <Teleport v-if="isOpen && mounted" :to="(modal ? dialog : aside)!">
    <div :id="drawerId(id)" ref="content" class="drawer-content">
      <header class="drawer-header">
        <span class="drawer-icon kind-icon" aria-hidden="true"><i :class="look.icon"></i></span>
        <h2 :id="titleId">{{ title }}</h2>
        <Button data-drawer-close icon="pi pi-times" text :aria-label="t('drawer.close')" autofocus @click="close" />
      </header>
      <div v-if="$slots.actions" class="drawer-actions"><slot name="actions" /></div>
      <section v-if="$slots.now || error" :aria-labelledby="`${titleId}-now`">
        <h3 :id="`${titleId}-now`">{{ t('drawer.now') }}</h3>
        <p v-if="error" role="alert">{{ error }}</p>
        <slot name="now" />
      </section>
      <section v-if="$slots.settings" :aria-labelledby="`${titleId}-settings`">
        <h3 :id="`${titleId}-settings`">{{ t('drawer.settings') }}</h3>
        <slot name="settings" />
      </section>
      <!-- Below 現在, with no heading of its own (the simulate forms). -->
      <slot name="after" />
      <!-- Stays at the bottom while the content above scrolls, so a button's result shows wherever the button is. -->
      <div v-if="notice || hasOverlay || fullPage" ref="end" class="drawer-end">
        <p v-if="notice" class="drawer-notice" :role="notice.error ? 'alert' : 'status'">{{ notice.text }}</p>
        <footer v-if="hasOverlay || fullPage" class="drawer-foot">
          <RouterLink v-if="hasOverlay" to="/obs-sources"><i class="pi pi-clone" aria-hidden="true"></i>{{ t('pages.obsSources.name') }}</RouterLink>
          <RouterLink v-if="fullPage" class="full-page" :to="fullPage">{{ t('drawer.fullPage') }}<i class="pi pi-arrow-right" aria-hidden="true"></i></RouterLink>
        </footer>
      </div>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, inject, nextTick, onMounted, onUnmounted, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { RouteLocationRaw } from 'vue-router'
import { drawerId, useDrawer } from './drawer'
import { HOME_DRAWER } from './homeDrawer'
import { TILES } from './tiles'

const props = defineProps<{ id: string; title: string; fullPage?: RouteLocationRaw }>()
// The home page's result of the last action in its open drawer.
const notice = inject(HOME_DRAWER, undefined)?.notice

// The tile's icon; the connections drawer has no tile.
const look = computed(() => TILES.find((tile) => tile.id === props.id) ?? { icon: 'pi pi-link' })
// The drawers of features with an overlay link to the OBS sources page.
const OVERLAY_DRAWERS = ['alerts', 'bgm', 'chat', 'checkin', 'counter', 'credits', 'polls', 'screen-tools', 'shoutouts', 'songs', 'sound']
const hasOverlay = computed(() => OVERLAY_DRAWERS.includes(props.id))

const { t } = useI18n()
const { current, error, close } = useDrawer()
const titleId = useId()
const aside = ref<HTMLElement>()
const dialog = ref<HTMLDialogElement>()
const content = ref<HTMLElement>()
const end = ref<HTMLElement>()
const mounted = ref(false)
const isOpen = computed(() => current.value === props.id)
let pressedBackdrop = false
// Set before every close() this component makes, so the close event it fires is not taken for the user's.
let closingDialog = false

const query = window.matchMedia('(max-width: 900px)')
const modal = ref(query.matches)
const onQuery = (e: MediaQueryListEvent) => (modal.value = e.matches)

function openDialog() {
  if (dialog.value && !dialog.value.open) dialog.value.showModal()
}

function closeDialog() {
  if (!dialog.value?.open) return
  closingDialog = true
  dialog.value.close()
}

// The content fills the dialog box, so a target of the dialog itself is its backdrop. Both ends of the click
// must be there: a text selection dragged out of the content must not close it.
function onPointerdown(e: PointerEvent) {
  pressedBackdrop = e.target === dialog.value
}

function onClick(e: MouseEvent) {
  if (pressedBackdrop && e.target === dialog.value) close()
}

// The aside is sticky, so its button is on screen already; scrolling to it would take the page back up.
function focusClose() {
  content.value?.querySelector<HTMLElement>('[data-drawer-close]')?.focus({ preventScroll: true })
}

// A close request the dialog handled itself (e.g. a second Esc with no click in between skips `cancel`).
async function onDialogClose() {
  if (closingDialog) return void (closingDialog = false)
  if (isOpen.value && !(await close()) && isOpen.value && modal.value) openDialog()
}

function onKeydown(e: KeyboardEvent) {
  // Components that handle Esc themselves (an open Select) prevent the default; leave that Esc to them. An open
  // dialog takes it too, but closes only after this keydown.
  if (e.key === 'Escape' && !e.defaultPrevented && isOpen.value && !modal.value && !document.querySelector('dialog[open]')) close()
}

// `mounted` too: the home page mounts a drawer that is already open.
watch(
  () => mounted.value && isOpen.value,
  (open) => {
    if (!open) return closeDialog()
    if (modal.value) openDialog()
    focusClose()
  },
  { flush: 'post' },
)

// Runs before the Teleport moves: record focus and scroll positions, which moving DOM nodes resets.
watch(modal, async (toModal) => {
  if (!isOpen.value || !content.value) return
  const root = content.value
  const focused = root.contains(document.activeElement) ? (document.activeElement as HTMLElement) : null
  const scrolled = [root, ...root.querySelectorAll<HTMLElement>('*')]
    .filter((el) => el.scrollTop > 0)
    .map((el) => [el, el.scrollTop] as const)
  await nextTick()
  if (toModal) openDialog()
  else closeDialog()
  for (const [el, top] of scrolled) el.scrollTop = top
  focused?.focus({ preventScroll: true })
})

// Notifications sit above it, however many lines it takes (style.css).
watch(end, (el, _, onCleanup) => {
  if (!el || typeof ResizeObserver === 'undefined') return
  const observer = new ResizeObserver(() => document.documentElement.style.setProperty('--drawer-end-h', `${el.offsetHeight}px`))
  observer.observe(el)
  onCleanup(() => observer.disconnect())
})

onMounted(() => {
  mounted.value = true
  query.addEventListener('change', onQuery)
  document.addEventListener('keydown', onKeydown)
})
onUnmounted(() => {
  query.removeEventListener('change', onQuery)
  document.removeEventListener('keydown', onKeydown)
})
</script>

<style scoped>
.drawer-aside {
  flex: none;
  width: 380px;
  position: sticky;
  top: var(--appbar-h, 0px);
  /* Full height whatever the content, so the footer stays on the same line. */
  height: calc(100vh - var(--appbar-h, 0px));
  display: flex;
  border-left: 1px solid var(--p-surface-700);
  background: var(--p-surface-900);
}

.drawer-aside[hidden] {
  display: none;
}

/* Fades in from the right while the tiles beside it slide to their new places (HomeView). */
@media (prefers-reduced-motion: no-preference) {
  .drawer-aside {
    transition: opacity 0.2s ease-out, translate 0.2s ease-out;
  }

  @starting-style {
    .drawer-aside {
      opacity: 0;
      translate: 1.5rem 0;
    }
  }
}

/* A bottom sheet (the modal form is only used up to 900px). */
.drawer-dialog {
  margin: auto 0 0;
  padding: 0;
  width: 100%;
  max-width: 100%;
  max-height: 75vh;
  border: none;
  border-top: 1px solid var(--p-surface-700);
  border-radius: 6px 6px 0 0;
  background: var(--p-surface-900);
  color: inherit;
}

.drawer-dialog[open] {
  display: flex;
}

.drawer-dialog::backdrop {
  background: rgb(0 0 0 / 0.6);
}

.drawer-content {
  flex: 1;
  overflow-y: auto;
  padding: 1rem;
  display: flex;
  flex-direction: column;
  gap: 1rem;
  /* A field scrolled or tabbed to stops clear of the sticky header and footer, not under them. */
  scroll-padding-block: 4rem var(--drawer-end-h, 4rem);
}

/* The title and close button stay put while the drawer's content scrolls (it sits in the content's padding). */
.drawer-header {
  position: sticky;
  top: -1rem;
  z-index: 1;
  display: flex;
  align-items: center;
  gap: 0.75rem;
  margin: -1rem -1rem 0;
  padding: 1rem 1rem 0.5rem;
  background: var(--p-surface-900);
}

.drawer-header .p-button {
  flex: none;
}

.drawer-icon {
  display: grid;
  flex: none;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 6px;
}

.drawer-end {
  position: sticky;
  bottom: -1rem;
  z-index: 1;
  margin: auto -1rem -1rem;
  padding: 0.5rem 1rem calc(1rem + env(safe-area-inset-bottom));
  border-top: 1px solid var(--p-surface-800);
  background: var(--p-surface-900);
}

.drawer-notice {
  margin: 0;
  padding-block: 0.25rem;
  overflow-wrap: anywhere;
}

.drawer-foot {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1rem;
}

.drawer-foot a {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  min-height: 2.5rem;
  padding: 0 0.75rem;
  border-radius: var(--p-button-border-radius);
  color: var(--p-button-text-primary-color);
  font-weight: var(--p-button-label-font-weight);
  text-decoration: none;
  transition: background var(--p-button-transition-duration);
}

@media (pointer: coarse) {
  .drawer-foot a {
    min-height: 2.75rem;
  }
}

/* The close button's text style, on a link. */
.drawer-foot a:hover {
  background: var(--p-button-text-primary-hover-background);
}

.drawer-foot a:active {
  background: var(--p-button-text-primary-active-background);
}

.drawer-foot .full-page {
  margin-left: auto;
}

.drawer-header h2 {
  margin: 0 auto 0 0;
}

.drawer-content h3 {
  margin: 0;
  font-size: 1rem;
}

.drawer-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

/* A form beside the buttons gives way to the drawer's width instead of widening it (large text, a long choice). */
.drawer-actions > :deep(*) {
  min-width: 0;
  max-width: 100%;
}
</style>
