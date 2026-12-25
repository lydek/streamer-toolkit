<template>
  <!-- The Twitch permission list, before every sign-in: Twitch's consent page cannot untick a scope, so it is picked
       here (docs/decisions.md Twitch scope). Opened through scopes.ts (signIn / requestScopes). -->
  <AppDialog ref="dialog" class="sheet scope-picker" aria-labelledby="scope-picker-title" @close="finish">
    <h2 id="scope-picker-title">{{ t('features.scopes.pickTitle') }}</h2>
    <p>{{ t(signedIn ? 'settings.scopePicker.text' : 'features.scopes.pickText') }}</p>
    <!-- Drawn only while open, so its labels never add to the page's own. -->
    <ul v-if="open" ref="list" class="pick" :class="{ 'at-end': listAtEnd }" @scroll.passive="checkListEnd">
      <li>
        <Checkbox :model-value="true" binary disabled input-id="scope-base" />
        <label for="scope-base">
          <span>{{ t('features.scopes.base') }}</span>
          <code>{{ BASE_SCOPES.join('、') }}</code>
        </label>
      </li>
      <li v-for="f in rows" :key="f.id" :data-feature="f.id">
        <Checkbox v-model="ticked" :value="f.id" :input-id="`scope-${f.id}`" />
        <label :for="`scope-${f.id}`">
          <span>{{ t(`features.${f.id}.name`) }}</span>
          <small>{{ t(`features.${f.id}.desc`) }}</small>
          <code>{{ formatList(f.scopes) }}</code>
        </label>
      </li>
    </ul>
    <div class="buttons sheet-actions">
      <Button :label="t('twitch.cancel')" text @click="dialog!.close()" />
      <Button :label="t(signedIn ? 'features.scopes.grant' : 'features.scopes.signIn')" icon="pi pi-sign-in" autofocus @click="confirm" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatList } from '../../../src/format'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { SCOPE_ROWS, isOn, sharesPinScope, useModules } from '../../../src/admin/features'
import { twitchOverview } from '../../../src/admin/status'
import { clearPicking, picking } from '../../../src/admin/scopes'
import { showUnbuilt } from '../../../src/admin/tabs'
import { infoToast } from '../../../src/admin/toasts'
import { BASE_SCOPES, grantWhenSignedIn, isGranted } from './baseScopes'

const { t } = useI18n()
const toast = useToast()
const { modules } = useModules()
const dialog = ref<InstanceType<typeof AppDialog>>()
const ticked = ref<string[]>([])
const open = ref(false)
const signedIn = computed(() => twitchOverview.value?.status.state === 'signed_in')
// Features not built yet are left out (dev mode lists them), so no scope shows up on a row nobody can tick.
const rows = SCOPE_ROWS.filter((f) => f.module || f.optional || showUnbuilt())
let confirmed = false

// The list scrolls in a short window; a fade at its bottom says there is more until the end is reached. A closed
// dialog measures nothing, so it is checked once open (and on scroll and resize).
const list = ref<HTMLElement>()
const listAtEnd = ref(true)
function checkListEnd() {
  const el = list.value
  listAtEnd.value = !el || el.scrollTop + el.clientHeight >= el.scrollHeight - 1
}
window.addEventListener('resize', checkListEnd)
onBeforeUnmount(() => window.removeEventListener('resize', checkListEnd))

// Ticked: what is granted, what the opener asks for, and features already on that still wait for their scope. A feature
// sharing 置頂's permission is ticked only when on or switched on by the opener.
watch(picking, (p) => {
  if (!p) return
  ticked.value = rows.filter(
    (f) =>
      isOn(f, modules.value ?? []) ||
      p.changes.some((c) => c.id === f.module) ||
      (!sharesPinScope(f) && (f.scopes.every(isGranted) || f.scopes.some((s) => p.pre.includes(s)))),
  ).map((f) => f.id)
  confirmed = false
  open.value = true
  dialog.value?.open()
  void nextTick(() => {
    checkListEnd()
    // The row the opener asks for may be far down a short window: bring it into view.
    const asked = rows.find((f) => f.scopes.some((s) => p.pre.includes(s)))
    if (asked) list.value?.querySelector(`[data-feature="${asked.id}"]`)?.scrollIntoView({ block: 'nearest' })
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
  const chosen = rows.filter((f) => ticked.value.includes(f.id))
  const scopes = [...new Set(chosen.flatMap((f) => f.scopes))]
  // A ticked feature that is off turns on once granted; one not built yet has no switch.
  const enable = chosen.filter((f) => f.module && !isOn(f, modules.value ?? [])).map((f) => f.module!)
  // Everything ticked is granted already and nothing waits to be switched on: a new sign-in would ask Twitch for the same again.
  if (signedIn.value && !enable.length && scopes.every((s) => isGranted(s))) {
    toast.add(infoToast(t('settings.scopePicker.alreadyGranted')))
    return p.done(undefined)
  }
  // shortcut: the sign-in ends a few seconds later and then grants these in the settings lists (see baseScopes.ts);
  // strip this line when the page moves back to the app.
  grantWhenSignedIn(scopes)
  p.done({ scopes, enable })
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

.pick {
  display: grid;
  gap: 0.25rem;
  max-height: min(28rem, 60vh);
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
  mask-image: linear-gradient(to bottom, #000 calc(100% - 2rem), transparent);
}

.pick.at-end {
  mask-image: none;
}

.scope-picker .sheet-actions {
  padding-top: 0.75rem;
  border-top: 1px solid var(--p-content-border-color);
}

.pick li {
  display: flex;
  gap: 0.75rem;
  align-items: flex-start;
  padding: 0.375rem 0.25rem;
}

.pick label {
  display: grid;
  gap: 0.125rem;
  min-width: 0;
}

.pick small,
.pick code {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.pick code {
  overflow-wrap: anywhere;
}
</style>
