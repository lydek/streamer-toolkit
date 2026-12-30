<template>
  <!-- 設定 › 快速鍵: global shortcuts that work in other windows too. -->
  <p v-if="!view" class="muted">{{ loadText }}</p>
  <FormPanel v-else :heading="t('hotkeys.list')">
    <template #aside>
      <Button ref="addButton" :label="t('hotkeys.add')" icon="pi pi-plus" :disabled="saving" @click="found?.reveal(), add()" />
    </template>
    <FormRow :label="t('hotkeys.global')" label-id="hk-global" end>
      <ToggleSwitch :model-value="switches.of('all', view.enabled)" :aria-label="t('hotkeys.toggle')" :disabled="saving" :pt="{ input: { 'aria-describedby': 'hk-global-hint' } }" @update:model-value="(on: boolean) => switches.click('all', on, () => save({ enabled: on }))" />
      <template #hint><span id="hk-global-hint">{{ t('hotkeys.globalHint') }}</span></template>
    </FormRow>
    <ShownList skip ref="found" v-slot="{ items }" :items="rows" :label="t('shownList.search.hotkeys')" :text="(row) => row.name">
    <ul class="keys" :class="{ off: !view.enabled }" :aria-label="t('hotkeys.list')">
      <li v-for="(row, i) in items" :key="row.id">
        <span class="what">
          {{ row.name }}
          <button v-if="row.hotkey && featureOff(row.hotkey)" type="button" class="tag-pill link" :aria-label="t('hotkeys.featureOffLabel', { name: row.name })" @click="goFeature(row.hotkey)">
            {{ t('hotkeys.featureOff') }}
          </button>
          <span v-else-if="row.taken" class="tag-pill">{{ t('hotkeys.takenElsewhere') }}</span>
          <small v-if="row.missing">{{ errorMessage(row.missing) }}</small>
          <small v-else-if="row.hotkey?.failed">
            <span class="copyable">{{ t('hotkeys.failedBecause', { reason: errorMessage(row.hotkey.failed) }) }}</span>
            <RouterLink v-if="row.hotkey.failed === 'obs.not_connected'" to="/settings/connections#obs">{{ t('hotkeys.toConnections') }}</RouterLink>
          </small>
        </span>
        <KeyCombo :combo="row.combo" />
        <span class="acts">
          <Button class="change" :label="t('hotkeys.change')" text size="small" :data-hk-edit="row.id" :disabled="saving" :aria-label="t('hotkeys.changeLabel', { name: row.name })" @click="dialog?.open(row)" />
          <!-- The unlock row cannot go; its hidden button keeps the columns in line. -->
          <DeleteButton
            :class="{ gone: !row.hotkey }"
            :disabled="saving || !row.hotkey"
            :aria-hidden="!row.hotkey || undefined"
            :label="t('hotkeys.deleteLabel', { name: row.name })"
            @delete="row.hotkey && remove(row.hotkey, i)"
          />
        </span>
      </li>
    </ul>
    </ShownList>
  </FormPanel>
  <HotkeyDialog ref="dialog" :used="rows" :scenes="scenes" :targets="targets" @save="saved" />
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, ref, watch, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from './ShownList.vue'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import { FEATURES, useModules } from './features'
import DeleteButton from './DeleteButton.vue'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import HotkeyDialog from './HotkeyDialog.vue'
import { ACTION_MODULE, type Hotkey, type HotkeyAction, type Keys, UNLOCK, hotkeyLabel, missingTarget, storedHotkey, unlockKeys, useHotkeyTargets, useHotkeys } from './hotkeys'
import KeyCombo from './KeyCombo.vue'
import { errorToast, infoToast, successToast } from './toasts'
import { keepFocusWhile } from './page'
import { useSwitchValues } from './switchValues'

const props = defineProps<{ shown: boolean; loadText: string; scenes?: string[] }>()

const { t } = useI18n()
const found = useTemplateRef<{ reveal: (match?: (row: { id: string }) => boolean) => void }>('found')
const toast = useToast()
const router = useRouter()
const { modules } = useModules()
const { view, saving, load, save } = useHotkeys()
keepFocusWhile(() => saving.value)
const switches = useSwitchValues()
const { targets, load: loadTargets } = useHotkeyTargets()
const dialog = ref<InstanceType<typeof HotkeyDialog>>()
const addButton = ref<{ $el: HTMLElement }>()

/** The shortcuts, then the pinned chat window's unlock keys (no `hotkey`). */
const rows = computed<(Keys & { taken: boolean; hotkey?: Hotkey; missing?: string })[]>(() => {
  if (!view.value) return []
  return [
    ...view.value.bindings.map((k) => ({
      id: k.id,
      combo: k.combo,
      name: hotkeyLabel(t, k.action, targets.value),
      taken: k.taken,
      hotkey: k,
      missing: missingTarget(k.action, targets.value),
    })),
    { ...unlockKeys(t, view.value), taken: view.value.unlock.taken },
  ]
})

const off = (module: string) => modules.value?.find((m) => m.id === module)?.enabled === false
const featureOff = (k: Hotkey) => off(ACTION_MODULE[k.action.kind])
const goFeature = (k: Hotkey) =>
  router.push({ path: '/settings/features', hash: `#feat-${FEATURES.find((f) => f.module === ACTION_MODULE[k.action.kind])?.id}` })

// Which shortcuts are taken or failed changes with presses and the desktop app, which push nothing.
let timer: number | undefined
watch(
  () => props.shown,
  (shown) => {
    window.clearInterval(timer)
    if (!shown) return
    void load().catch(() => {})
    void loadTargets()
    timer = window.setInterval(() => document.hidden || void load().catch(() => {}), 2000)
  },
  { immediate: true },
)
onBeforeUnmount(() => window.clearInterval(timer))

function add() {
  if (Object.values(ACTION_MODULE).every(off)) {
    toast.add(infoToast(t('hotkeys.noFeature')))
    return
  }
  dialog.value?.open()
}

const editButtons = () => document.querySelectorAll<HTMLElement>('[data-hk-edit]')

async function saved(id: string | undefined, combo: string, action: HotkeyAction) {
  const list = view.value?.bindings.map(storedHotkey) ?? []
  const at = list.findIndex((k) => k.id === id)
  if (id === undefined) list.push({ id: '', combo, action })
  else if (id !== UNLOCK) {
    // A switch may have read another list since the dialog was opened; with none at all, save() says why.
    if (at < 0 && view.value) return void toast.add(errorToast(t('hotkeys.gone')))
    if (at >= 0) list[at] = { ...list[at], combo }
  }
  if (!(await save(id === UNLOCK ? { unlock: combo } : { bindings: list }))) return
  toast.add(successToast(t('hotkeys.saved')))
  // A new one got its ID from the Host: it is the last binding, before the unlock row.
  const row = id === undefined ? rows.value[list.length - 1] : rows.value.find((r) => r.id === id)
  if (!row) return
  found.value?.reveal((r) => r.id === row.id)
  await nextTick()
  ;[...editButtons()].find((b) => b.dataset.hkEdit === row.id)?.focus()
}

async function remove(k: Hotkey, i: number) {
  const name = hotkeyLabel(t, k.action, targets.value)
  if (!(await save({ bindings: view.value!.bindings.filter((b) => b.id !== k.id).map(storedHotkey) }))) return
  toast.add(successToast(t('hotkeys.deleted', { name })))
  await nextTick()
  ;(editButtons()[i] ?? addButton.value?.$el)?.focus()
}
</script>

<style scoped>
.muted {
  color: var(--p-text-muted-color);
}

.keys {
  margin: 0;
  padding: 0;
  list-style: none;
}

.keys.off {
  opacity: 0.5;
}

.keys li {
  display: grid;
  /* The keys column has one width for every row, so the combinations start at the same edge. The last one grows while a
     row asks before it is deleted. */
  grid-template-columns: minmax(8rem, 1fr) 13rem minmax(7rem, auto);
  align-items: center;
  gap: 0.25rem 1rem;
  padding: 0.5rem 0;
  border-top: 1px solid var(--p-surface-800);
}

.what {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.5rem;
}

.what small {
  flex-basis: 100%;
  color: var(--p-red-400);
}

.link {
  position: relative;
  min-height: 0;
  border: 0;
  font: inherit;
  font-size: 0.75em;
  text-decoration: underline;
  cursor: pointer;
}

/* Drawn as a small pill: what takes a press reaches past it (as in style.css). */
.link::after {
  content: '';
  position: absolute;
  inset: 50% 0 auto;
  height: max(100%, 1.5rem);
  translate: 0 -50%;
}

@media (pointer: coarse) {
  .link::after {
    height: 2.75rem;
  }
}

.acts {
  display: inline-flex;
  align-items: center;
  /* The trash can's own height: the question's buttons are lower. */
  min-height: 2.4375rem;
}

/* Room for the question. Not `> :first-child`: after :has() that restyles every chat line whenever one comes in. */
.acts:has([role='group']) > .change {
  display: none;
}

/* Delete stands apart from the button before it, so a near miss does not land on it. */
.acts > :last-child {
  margin-inline-start: 12px;
}

.gone {
  visibility: hidden;
}

@container (max-width: 33rem) {
  .keys li {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .what {
    grid-column: 1 / -1;
  }
}

/* A narrow window: name, keys and buttons under one another; on a phone the buttons sit beside the keys. */
@media (max-width: 900px) {
  .keys li {
    grid-template-columns: minmax(0, 1fr);
    justify-items: start;
  }

  .what {
    grid-column: 1 / -1;
  }
}

@media (max-width: 600px) {
  .keys li {
    grid-template-columns: minmax(0, 1fr) auto;
  }
}
</style>
