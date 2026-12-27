<template>
  <!-- 新增／變更快速鍵. With `entry` it changes that row's keys; without it, it adds a shortcut. -->
  <AppDialog ref="dialog" class="sheet hotkey-dialog" aria-labelledby="hk-title" @close="closed" @keydown="capture" @keydown.escape.capture="escape">
    <h2 id="hk-title">{{ entry ? t('hotkeys.changeTitle', { name: entry.name }) : t('hotkeys.add') }}</h2>
    <div class="form-grid">
      <template v-if="!entry">
        <div class="field span2">
          <label for="hk-action">{{ t('hotkeys.action') }}</label>
          <Select v-model="kind" input-id="hk-action" :aria-label="t('hotkeys.action')" :options="kinds" option-label="label" option-value="value" option-disabled="off" append-to="self" />
        </div>
        <div v-if="group" class="field span2">
          <label for="hk-target">{{ t(`hotkeys.targets.${group}`) }}</label>
          <Select v-model="target" input-id="hk-target" :aria-label="t(`hotkeys.targets.${group}`)" :options="options" option-label="label" option-value="value" append-to="self" />
          <span v-if="group === 'scene' && !options.length" class="error">{{ errorMessage('obs.not_connected') }}</span>
          <span v-else-if="!options.length" class="error">{{ t('hotkeys.noTarget', { target: t(`hotkeys.targets.${group}`) }) }}</span>
        </div>
        <p v-if="kind === 'rewardsPause' || kind === 'rewardsResume'" class="span2 hint">{{ t('hotkeys.rewardNote') }}</p>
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
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { useModules } from './features'
import { ACTION_MODULE, type HotkeyAction, type Keys, TARGET_GROUP, type Targets, newAction } from './hotkeys'
import KeyCombo from './KeyCombo.vue'
import { comboOf, hasModifier, keyNames } from './keyNames'

const props = defineProps<{
  /** Every combination in use, to refuse another row's. */
  used: Keys[]
  /** OBS's scenes; none while it is not connected. */
  scenes?: string[]
  /** The modes, sounds and counters to pick from. */
  targets?: Targets
}>()
/** `action` is what a new shortcut does; a changed row keeps its own. */
const emit = defineEmits<{ save: [id: string | undefined, combo: string, action: HotkeyAction] }>()

const { t } = useI18n()
const { modules } = useModules()
const dialog = ref<InstanceType<typeof AppDialog>>()
const box = ref<HTMLButtonElement>()

const entry = ref<Keys>()
const kind = ref<HotkeyAction['kind']>('scene')
const target = ref<string>()
const combo = ref('')

const off = (module: string) => modules.value?.find((m) => m.id === module)?.enabled === false
const kinds = computed(() =>
  (Object.keys(ACTION_MODULE) as HotkeyAction['kind'][]).map((value) => {
    const closed = off(ACTION_MODULE[value])
    const name = t(`hotkeys.actions.${value}`, { target: t('hotkeys.targets.counter') })
    return { value, off: closed, label: closed ? t('hotkeys.actionOff', { action: name }) : name }
  }),
)

const group = computed(() => TARGET_GROUP[kind.value])
const options = computed(() => {
  if (group.value === 'scene') return (props.scenes ?? []).map((s) => ({ value: s, label: s }))
  return (group.value && props.targets?.[group.value]) || []
})
// Another action, or lists read after the dialog opened: pick the first one there is.
watch(options, (list) => {
  if (!list.some((o) => o.value === target.value)) target.value = list[0]?.value
})

const error = computed(() => {
  if (!combo.value) return ''
  if (!hasModifier(combo.value)) return t('hotkeys.needModifier')
  const other = props.used.find((k) => k.id !== entry.value?.id && k.combo === combo.value)
  return other ? t('hotkeys.usedBy', { name: other.name }) : ''
})
const ready = computed(() => !!combo.value && !error.value && (!!entry.value || !group.value || !!target.value))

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

function open(changing?: Keys) {
  entry.value = changing
  kind.value = kinds.value.find((a) => !a.off)?.value ?? 'scene'
  target.value = options.value[0]?.value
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
  const changing = entry.value?.id
  dialog.value?.close()
  emit('save', changing, combo.value, newAction(kind.value, target.value))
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

@media (pointer: coarse) {
  .capture {
    min-height: 2.75rem;
  }
}

.hint {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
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
