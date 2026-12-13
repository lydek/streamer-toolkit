<template>
  <!-- 設定 › 快速鍵: global shortcuts that work in other windows too. -->
  <p v-if="!view" class="muted">{{ loadText }}</p>
  <FormPanel v-else>
    <FormRow :label="t('hotkeys.global')" label-id="hk-global" end>
      <ToggleSwitch :model-value="view.enabled" :aria-label="t('hotkeys.toggle')" :disabled="saving" :pt="{ input: { 'aria-describedby': 'hk-global-hint' } }" @update:model-value="(on: boolean) => save({ enabled: on })" />
      <template #hint><span id="hk-global-hint">{{ t('hotkeys.globalHint') }}</span></template>
    </FormRow>
    <p v-if="!view.bindings.length" class="muted">{{ t('hotkeys.empty') }}</p>
    <ul v-else class="keys" :class="{ off: !view.enabled }" :aria-label="t('hotkeys.list')">
      <li v-for="(k, i) in view.bindings" :key="k.id">
        <span class="what">
          {{ hotkeyLabel(t, k.action) }}
          <button v-if="featureOff(k)" type="button" class="tag-pill link" :aria-label="t('hotkeys.featureOffLabel', { name: hotkeyLabel(t, k.action) })" @click="goFeature(k)">
            {{ t('hotkeys.featureOff') }}
          </button>
          <span v-else-if="k.taken" class="tag-pill">{{ t('hotkeys.takenElsewhere') }}</span>
          <small v-if="k.failed">
            <span class="copyable">{{ t('hotkeys.failedBecause', { reason: errorMessage(k.failed) }) }}</span>
            <RouterLink v-if="k.failed === 'obs.not_connected'" to="/settings/connections#obs">{{ t('hotkeys.toConnections') }}</RouterLink>
          </small>
        </span>
        <KeyCombo :combo="k.combo" />
        <span class="acts">
          <Button :label="t('hotkeys.change')" text size="small" data-hk-edit :disabled="saving" :aria-label="t('hotkeys.changeLabel', { name: hotkeyLabel(t, k.action) })" @click="dialog?.open(k)" />
          <Button icon="pi pi-trash" text :disabled="saving" :aria-label="t('hotkeys.deleteLabel', { name: hotkeyLabel(t, k.action) })" @click="remove(k, i)" />
        </span>
      </li>
    </ul>
    <template #foot>
      <Button ref="addButton" :label="t('hotkeys.add')" icon="pi pi-plus" text :disabled="saving" @click="add" />
    </template>
  </FormPanel>
  <HotkeyDialog ref="dialog" :taken="view?.bindings ?? []" :scenes="scenes" @save="saved" />
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { FEATURES, useModules } from './features'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import HotkeyDialog from './HotkeyDialog.vue'
import { ACTION_MODULE, type Hotkey, type HotkeyAction, hotkeyLabel } from './hotkeys'
import KeyCombo from './KeyCombo.vue'
import { errorToast, infoToast, successToast } from './toasts'

const props = defineProps<{ shown: boolean; loadText: string; scenes?: string[] }>()

const { t } = useI18n()
const toast = useToast()
const router = useRouter()
const { modules } = useModules()
const view = ref<Schemas['HotkeysView']>()
const saving = ref(false)
const dialog = ref<InstanceType<typeof HotkeyDialog>>()
const addButton = ref<{ $el: HTMLElement }>()

const off = (module: string) => modules.value?.find((m) => m.id === module)?.enabled === false
const featureOff = (k: Hotkey) => off(ACTION_MODULE[k.action.kind])
const goFeature = (k: Hotkey) =>
  router.push({ path: '/settings/features', hash: `#feat-${FEATURES.find((f) => f.module === ACTION_MODULE[k.action.kind])?.id}` })

const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))

// A read that started before a save answers with the old list.
let version = 0
async function load() {
  const read = version
  const now = await api(client.GET('/api/admin/hotkeys'))
  if (read === version) view.value = now
}

// Which shortcuts are taken or failed changes with presses and the desktop app, which push nothing.
let timer: number | undefined
watch(
  () => props.shown,
  (shown) => {
    window.clearInterval(timer)
    if (!shown) return
    void load().catch(() => {})
    timer = window.setInterval(() => void load().catch(() => {}), 2000)
  },
  { immediate: true },
)
onBeforeUnmount(() => window.clearInterval(timer))

const stored = (k: Hotkey) => ({ id: k.id, combo: k.combo, action: k.action })

/** Saves the whole list; `true` when the Host took it. */
async function save(change: Partial<Schemas['HotkeysBody']>): Promise<boolean> {
  if (!view.value || saving.value) return false
  saving.value = true
  version++
  try {
    view.value = await api(client.PUT('/api/admin/hotkeys', { body: { enabled: view.value.enabled, bindings: view.value.bindings.map(stored), ...change } }))
    return true
  } catch (e) {
    report(e)
    return false
  } finally {
    version++
    saving.value = false
  }
}

function add() {
  if (Object.values(ACTION_MODULE).every(off)) {
    toast.add(infoToast(t('hotkeys.noFeature')))
    return
  }
  dialog.value?.open()
}

const editButtons = () => document.querySelectorAll<HTMLElement>('[data-hk-edit]')

async function saved(entry: Hotkey | undefined, combo: string, action: HotkeyAction) {
  const list = view.value?.bindings.map(stored) ?? []
  const at = entry ? list.findIndex((k) => k.id === entry.id) : -1
  if (at < 0) list.push({ id: '', combo, action })
  else list[at] = { ...list[at], combo }
  if (!(await save({ bindings: list }))) return
  toast.add(successToast(t('hotkeys.saved')))
  await nextTick()
  editButtons()[at < 0 ? list.length - 1 : at]?.focus()
}

async function remove(k: Hotkey, i: number) {
  const name = hotkeyLabel(t, k.action)
  if (!(await save({ bindings: view.value!.bindings.filter((b) => b.id !== k.id).map(stored) }))) return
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
  /* The keys column has one width for every row, so the combinations start at the same edge. */
  grid-template-columns: minmax(10rem, 1fr) 13rem 7rem;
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
  min-height: 0;
  border: 0;
  font: inherit;
  font-size: 0.75em;
  text-decoration: underline;
  cursor: pointer;
}

.acts {
  display: inline-flex;
  align-items: center;
}

@container (max-width: 24rem) {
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
