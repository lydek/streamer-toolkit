<template>
  <!-- 新增／變更快速鍵. With `entry` it changes that shortcut's keys; without it, it adds one. -->
  <AppDialog ref="dialog" class="sheet hotkey-dialog" aria-labelledby="hk-title" @close="closed" @keydown="capture" @keydown.escape.capture="escape">
    <h2 id="hk-title">{{ entry ? t('hotkeys.changeTitle', { name: hotkeyLabel(t, entry.action) }) : t('hotkeys.add') }}</h2>
    <div class="form-grid">
      <template v-if="!entry">
        <div class="field span2">
          <label for="hk-action">{{ t('hotkeys.action') }}</label>
          <Select v-model="kind" input-id="hk-action" :aria-label="t('hotkeys.action')" :options="kinds" option-label="label" option-value="value" option-disabled="off" append-to="self" />
        </div>
        <div class="field span2">
          <label for="hk-target">{{ t('hotkeys.targets.scene') }}</label>
          <Select v-model="scene" input-id="hk-target" :aria-label="t('hotkeys.targets.scene')" :options="scenes ?? []" append-to="self" />
          <span v-if="!scenes?.length" class="error">{{ errorMessage('obs.not_connected') }}</span>
        </div>
      </template>
      <div class="field span2">
        <label id="hk-key-label">{{ t('hotkeys.key') }}</label>
        <button id="hk-capture" ref="box" type="button" class="capture" :autofocus="!!entry" aria-labelledby="hk-key-label hk-capture" aria-describedby="hk-error">
          <KeyCombo v-if="combo" :combo="combo" />
          <template v-else>{{ t('hotkeys.press') }}</template>
        </button>
        <span id="hk-error" class="error" role="alert">{{ error }}</span>
        <span class="sr-only" role="status">{{ keyNames(combo).join(' + ') }}</span>
      </div>
    </div>
    <div class="buttons sheet-actions">
      <Button :label="t('hotkeys.cancel')" severity="secondary" text @click="dialog?.close()" />
      <Button :label="t('hotkeys.save')" :disabled="!ready" @click="save" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import Select from 'openvue/select'
import { computed, onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { useModules } from './features'
import { ACTION_MODULE, type Hotkey, type HotkeyAction, hotkeyLabel } from './hotkeys'
import KeyCombo from './KeyCombo.vue'
import { comboOf, hasModifier, keyNames } from './keyNames'

const props = defineProps<{
  /** The other shortcuts, to refuse their keys. */
  taken: Hotkey[]
  /** OBS's scenes; none while it is not connected. */
  scenes?: string[]
}>()
const emit = defineEmits<{ save: [entry: Hotkey | undefined, combo: string, action: HotkeyAction] }>()

/** The pinned chat window's unlock keys (the Host refuses them too). */
const UNLOCK = 'Ctrl+Shift+KeyL'

const { t } = useI18n()
const { modules } = useModules()
const dialog = ref<InstanceType<typeof AppDialog>>()
const box = ref<HTMLButtonElement>()

const entry = ref<Hotkey>()
const kind = ref<HotkeyAction['kind']>('scene')
const scene = ref<string>()
const combo = ref('')

const off = (module: string) => modules.value?.find((m) => m.id === module)?.enabled === false
const kinds = computed(() =>
  (Object.keys(ACTION_MODULE) as HotkeyAction['kind'][]).map((value) => {
    const closed = off(ACTION_MODULE[value])
    const name = t(`hotkeys.actions.${value}`)
    return { value, off: closed, label: closed ? t('hotkeys.actionOff', { action: name }) : name }
  }),
)

const error = computed(() => {
  if (!combo.value) return ''
  if (!hasModifier(combo.value)) return t('hotkeys.needModifier')
  if (combo.value === UNLOCK) return t('hotkeys.usedBy', { name: t('hotkeys.actions.unlock') })
  const used = props.taken.find((k) => k.id !== entry.value?.id && k.combo === combo.value)
  return used ? t('hotkeys.usedBy', { name: hotkeyLabel(t, used.action) }) : ''
})
const ready = computed(() => !!combo.value && !error.value && (!!entry.value || !!scene.value))

// While the dialog is open the desktop app registers nothing, or a bound key would never reach it. It takes them back
// by itself if this is not renewed.
let renew: number | undefined
const listen = () => void invoke('capture_hotkeys', { on: true }).catch(() => {})
const renewIfFocused = () => document.hasFocus() && listen()
function stop() {
  if (renew === undefined) return
  window.clearInterval(renew)
  renew = undefined
  window.removeEventListener('focus', listen)
  void invoke('capture_hotkeys', { on: false }).catch(() => {})
}
onBeforeUnmount(stop)

function open(changing?: Hotkey) {
  entry.value = changing
  kind.value = kinds.value.find((a) => !a.off)?.value ?? 'scene'
  scene.value = props.scenes?.[0]
  combo.value = changing?.combo ?? ''
  stop()
  listen()
  renew = window.setInterval(renewIfFocused, 5000)
  window.addEventListener('focus', listen)
  dialog.value?.open()
}
defineExpose({ open })

const closed = () => stop()

// A closed openvue Select swallows Escape, so the dialog's own cancel never comes: close it before the Select sees it.
function escape(event: KeyboardEvent) {
  if ((event.target as HTMLElement).getAttribute('aria-expanded') === 'false') dialog.value?.close()
}

function capture(event: KeyboardEvent) {
  if (event.key === 'Tab' || event.key === 'Escape') return
  const inBox = event.target === box.value
  const modified = event.ctrlKey || event.altKey
  if (inBox && !modified && !event.shiftKey && (event.key === 'Enter' || event.key === ' ')) {
    event.preventDefault()
    if (!event.repeat && ready.value) save()
    return
  }
  // Outside the key box only a real combination counts, so Enter and the arrows keep working on the lists and buttons.
  if (!inBox && !modified && !/^F(1[3-9]|2[0-4])$/.test(event.code)) return
  event.preventDefault()
  const value = comboOf(event)
  if (!value) return
  box.value?.focus()
  combo.value = value
}

function save() {
  const action: HotkeyAction = entry.value?.action ?? { kind: kind.value, scene: scene.value! }
  const changing = entry.value
  dialog.value?.close()
  emit('save', changing, combo.value, action)
}
</script>

<style scoped>
.hotkey-dialog {
  width: min(27rem, calc(100vw - 2rem));
}

.capture {
  min-height: 2.5rem;
  border: 1px solid var(--p-surface-600);
  border-radius: 6px;
  background: none;
  color: inherit;
  font: inherit;
  cursor: pointer;
}

.error {
  color: var(--p-red-400);
  font-size: 0.8125rem;
}

.buttons {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 1rem;
}
</style>
