<template>
  <!-- 新增／變更快速鍵 (prototype dlg-hotkey). `label` names the shortcut to change (the always-on-top chat passes its
       unlock row); without it the dialog adds one. -->
  <AppDialog ref="dialog" class="sheet hotkey-dialog" aria-labelledby="hk-title" @close="closed" @keydown="capture" @keydown.escape.capture="escape">
    <h2 id="hk-title">{{ editing ? t('hotkeys.changeTitle', { name: hotkeyLabel(t, editing) }) : t('hotkeys.add') }}</h2>
    <div class="form-grid">
      <template v-if="!editing">
        <div class="field span2">
          <label for="hk-action">{{ t('hotkeys.action') }}</label>
          <Select v-model="action" input-id="hk-action" :aria-label="t('hotkeys.action')" :options="actions" option-label="label" option-value="value" option-disabled="off" append-to="self" />
        </div>
        <div v-if="targets" class="field span2">
          <label for="hk-target">{{ t(`hotkeys.targets.${targets.group}`) }}</label>
          <Select v-model="target" input-id="hk-target" :aria-label="t(`hotkeys.targets.${targets.group}`)" :options="targets.targets" append-to="self" />
        </div>
        <p v-if="action.startsWith('rewards')" class="span2 hint">{{ t('hotkeys.rewardNote') }}</p>
      </template>
      <div class="field span2">
        <label id="hk-key-label">{{ t('hotkeys.key') }}</label>
        <button id="hk-capture" ref="box" type="button" class="capture" :autofocus="!!editing" aria-labelledby="hk-key-label hk-capture" aria-describedby="hk-error">
          <KeyCombo v-if="combo" :combo="combo" />
          <template v-else>{{ t('hotkeys.press') }}</template>
        </button>
        <span id="hk-error" class="error" role="alert">{{ error }}</span>
        <span class="sr-only" role="status">{{ said }}</span>
      </div>
    </div>
    <div class="buttons sheet-actions">
      <Button :label="t('hotkeys.cancel')" severity="secondary" text @click="dialog?.close()" />
      <Button :label="t('hotkeys.save')" :disabled="!combo || !!error" @click="save" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { useModules } from '../../../src/admin/features'
import { successToast } from '../../../src/admin/toasts'
import KeyCombo from './KeyCombo.vue'
import { ACTIONS, type Action, type Hotkey, TARGETS, hotkeyLabel, hotkeys } from './hotkeys'

const props = defineProps<{ visible: boolean; label?: string; entry?: Hotkey }>()
const emit = defineEmits<{ 'update:visible': [boolean]; saved: [Hotkey] }>()

const { t } = useI18n()
const toast = useToast()
const { modules } = useModules()
const dialog = ref<InstanceType<typeof AppDialog>>()
const box = ref<HTMLButtonElement>()

const editing = ref<Hotkey>()
const action = ref<Action>('scene')
const target = ref<string>()
const combo = ref('')
const error = ref('')
const said = ref('')
let added: Hotkey | undefined
// A new row is announced once the dialog has given focus back, so the page can move focus to it.
function closed() {
  emit('update:visible', false)
  if (added) emit('saved', added)
  added = undefined
}

const off = (module: string) => modules.value?.find((m) => m.id === module)?.enabled === false
const actions = computed(() =>
  (Object.keys(ACTIONS) as Action[]).map((value) => {
    const closed = off(ACTIONS[value].module)
    const name = value.startsWith('counter') ? t(`hotkeys.actions.${value}`, { target: t('hotkeys.targets.counter') }) : t(`hotkeys.actions.${value}`)
    return { value, off: closed, label: closed ? t('hotkeys.actionOff', { action: name }) : name }
  }),
)
const targets = computed(() => {
  const found = ACTIONS[action.value]
  return 'group' in found ? { group: found.group, targets: TARGETS[found.group] } : undefined
})
watch(targets, (value) => (target.value = value?.targets[0]), { immediate: true })

function show() {
  // The unlock row is the only one changed from outside this folder, so an unknown label means it.
  editing.value = props.entry ?? (props.label ? (hotkeys.find((k) => hotkeyLabel(t, k) === props.label) ?? hotkeys.find((k) => k.action === 'unlock')) : undefined)
  action.value = actions.value.find((a) => !a.off)?.value ?? 'scene'
  combo.value = editing.value?.combo ?? ''
  error.value = said.value = ''
  dialog.value?.open()
}
const sync = () => {
  if (props.visible) show()
  else dialog.value?.close()
}
watch(() => props.visible, sync)
onMounted(sync)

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
    if (combo.value && !error.value) save()
    return
  }
  // Outside the key box only a real combination counts, so Enter and the arrows keep working on the lists and buttons.
  if (!inBox && !modified && !/^F(1[3-9]|2[0-4])$/.test(event.code)) return
  event.preventDefault()
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(event.key)) return
  const key = event.code.replace(/^(Key|Digit)/, '')
  const value = [event.ctrlKey && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift', event.metaKey && 'Win', key].filter(Boolean).join('+')
  const used = hotkeys.find((k) => k !== editing.value && k.combo === value)
  box.value?.focus()
  combo.value = value
  error.value =
    !modified && !/^F(1[3-9]|2[0-4])$/.test(key) ? t('hotkeys.needModifier') : used ? t('hotkeys.usedBy', { name: hotkeyLabel(t, used) }) : ''
  said.value = value.replaceAll('+', ' + ')
}

function save() {
  let saved = editing.value
  if (saved) {
    if (saved.combo !== combo.value) saved.taken = false
    saved.combo = combo.value
  } else {
    // New rows go before the fixed unlock row.
    hotkeys.splice(hotkeys.length - 1, 0, { action: action.value, target: target.value, combo: combo.value })
    saved = hotkeys[hotkeys.length - 2]
  }
  if (editing.value) emit('saved', saved)
  else added = saved
  dialog.value?.close()
  toast.add(successToast(t('hotkeys.saved')))
}
</script>

<style scoped>
.hotkey-dialog {
  width: min(27rem, calc(100vw - 2rem));
}

.hint {
  margin: 0;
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
