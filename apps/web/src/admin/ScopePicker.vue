<template>
  <!-- The Twitch permission list, before every sign-in: Twitch's consent page cannot untick a scope, so it is picked
       here (docs/decisions.md Twitch scope). Opened through scopes.ts (signIn / requestScopes). -->
  <AppDialog ref="dialog" class="sheet scope-picker" aria-labelledby="scope-picker-title" @close="finish">
    <h2 id="scope-picker-title">{{ t('features.scopes.pickTitle') }}</h2>
    <p>{{ t(signedIn ? 'settings.scopePicker.text' : 'features.scopes.pickText') }}</p>
    <!-- Drawn only while open, so its labels never add to the page's own. -->
    <ScopeChecks v-if="open" ref="list" v-model="ticked" class="picks" :class="{ 'at-end': listAtEnd }" @scroll.passive="checkListEnd" />
    <div class="buttons sheet-actions">
      <Button :label="t('twitch.cancel')" text @click="dialog!.close()" />
      <Button :label="t(signedIn ? 'features.scopes.grant' : 'features.scopes.signIn')" icon="pi pi-sign-in" autofocus @click="confirm" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from './AppDialog.vue'
import { useModules } from './features'
import ScopeChecks from './ScopeChecks.vue'
import { twitchOverview } from './status'
import { chosen, clearPicking, picking, scopeChoices, usualTicks } from './scopes'
import { infoToast } from './toasts'

const { t } = useI18n()
const toast = useToast()
const { modules } = useModules()
const dialog = ref<InstanceType<typeof AppDialog>>()
const ticked = ref<string[]>([])
const open = ref(false)
const signedIn = computed(() => twitchOverview.value?.status.state === 'signed_in')
let confirmed = false

// The list scrolls in a short window; a fade at its bottom says there is more until the end is reached. A closed
// dialog measures nothing, so it is checked once open (and on scroll and resize).
const list = ref<InstanceType<typeof ScopeChecks>>()
const listAtEnd = ref(true)
function checkListEnd() {
  const el = list.value?.$el as HTMLElement | undefined
  listAtEnd.value = !el || el.scrollTop + el.clientHeight >= el.scrollHeight - 1
}
window.addEventListener('resize', checkListEnd)
onBeforeUnmount(() => window.removeEventListener('resize', checkListEnd))

watch(picking, (p) => {
  if (!p) return
  ticked.value = usualTicks(modules.value ?? [], p.pre, p.changes)
  confirmed = false
  open.value = true
  dialog.value?.open()
  void nextTick(() => {
    checkListEnd()
    // The row the opener asks for may be far down a short window: bring it into view.
    const asked = scopeChoices().find((f) => f.scopes.some((s) => p.pre.includes(s)))
    if (asked) list.value?.$el.querySelector(`[data-feature="${asked.id}"]`)?.scrollIntoView({ block: 'nearest' })
  })
})

function confirm() {
  confirmed = true
  dialog.value?.close()
}

function finish() {
  open.value = false
  const p = picking.value
  clearPicking()
  if (!p) return
  if (!confirmed) return p.done(undefined)
  const wanted = chosen(ticked.value, modules.value ?? [])
  // Exactly what is granted already, none of it given up, and nothing waits to be switched on: a new sign-in would ask
  // Twitch for the same again.
  const granted = twitchOverview.value?.scopes ?? []
  const held = scopeChoices().flatMap((f) => f.scopes).filter((s) => granted.includes(s))
  const same = wanted.scopes.every((s) => granted.includes(s)) && held.every((s) => wanted.scopes.includes(s))
  if (signedIn.value && !wanted.enable.length && same) {
    toast.add(infoToast(t('settings.scopePicker.alreadyGranted')))
    return p.done(undefined)
  }
  p.done(wanted)
}
</script>

<style scoped>
.scope-picker {
  width: min(36rem, calc(100vw - 2rem));
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
  background: var(--p-content-background);
  color: var(--p-text-color);
}

.scope-picker[open] {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.scope-picker::backdrop {
  background: rgb(0 0 0 / 0.6);
}

h2,
p {
  margin: 0;
}

.picks {
  max-height: min(28rem, 60vh);
  overflow-y: auto;
  mask-image: linear-gradient(to bottom, #000 calc(100% - 2rem), transparent);
}

.picks.at-end {
  mask-image: none;
}

.scope-picker .sheet-actions {
  padding-top: 0.75rem;
  border-top: 1px solid var(--p-content-border-color);
}
</style>
