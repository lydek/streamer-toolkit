<template>
  <!-- The Twitch permission list, before every sign-in: Twitch's consent page cannot untick a scope, so it is picked
       here (docs/decisions.md Twitch scope). Opened through scopes.ts (signIn / requestScopes). -->
  <AppDialog ref="dialog" class="sheet scope-picker" aria-labelledby="scope-picker-title" @close="finish">
    <h2 id="scope-picker-title">{{ t('features.scopes.pickTitle') }}</h2>
    <p>{{ t('features.scopes.pickText') }}</p>
    <!-- Drawn only while open, so its labels never add to the page's own. -->
    <ul v-if="open" ref="list" class="pick" :class="{ 'at-end': listAtEnd }" @scroll.passive="checkListEnd">
      <li>
        <Checkbox :model-value="true" binary disabled input-id="scope-base" />
        <label for="scope-base">{{ t('features.scopes.base') }}</label>
      </li>
      <li v-for="f in rows" :key="f.id" :data-feature="f.id">
        <Checkbox v-model="ticked" :value="f.id" :input-id="`scope-${f.id}`" :disabled="!f.module && !f.optional" />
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
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from './AppDialog.vue'
import { SCOPE_ROWS, isOn, sharesPinScope, useModules } from './features'
import { twitchOverview } from './status'
import { clearPicking, picking } from './scopes'
import { showUnbuilt } from './tabs'
import { formatList } from '../format'

const { t } = useI18n()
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
  const granted = new Set(twitchOverview.value?.scopes ?? [])
  ticked.value = rows.filter(
    (f) =>
      isOn(f, modules.value ?? []) ||
      p.changes.some((c) => c.id === f.module) ||
      (!sharesPinScope(f) && (f.scopes.every((s) => granted.has(s)) || f.scopes.some((s) => p.pre.includes(s)))),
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
  p.done({
    scopes: [...new Set(chosen.flatMap((f) => f.scopes))],
    // A ticked feature that is off turns on once granted; one not built yet has no switch.
    enable: chosen.filter((f) => f.module && !isOn(f, modules.value ?? [])).map((f) => f.module!),
  })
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
