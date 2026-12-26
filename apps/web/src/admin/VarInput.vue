<template>
  <!-- A text field; while it has focus, chips insert a variable and a line shows what the text says.
       Backspace after a variable removes it whole. `commit` fires on Enter and on leaving, when the text changed. -->
  <div class="var-input" @focusin="enter" @focusout="leave">
    <InputText
      ref="field"
      v-model="model"
      v-bind="$attrs"
      class="text"
      autocomplete="off"
      @keydown.enter="commit"
      @keydown.backspace="erase"
    />
    <div v-if="open" class="pop">
      <div class="chips" role="group" :aria-label="t('varInput.insert')">
        <button v-for="n in chips" :key="n" type="button" class="var" :title="t('varInput.insertOne', { name: wrap(n) })" @mousedown.prevent @click="insert(n)">{{ n }}</button>
      </div>
      <p class="prev" :class="{ muted: !model }" aria-hidden="true">
        <template v-for="(p, i) in pieces" :key="i"><span v-if="p.name !== undefined" class="var" :class="{ bad: !p.ok }">{{ p.ok ? p.name : p.text }}</span><template v-else>{{ p.text }}</template></template>
      </p>
      <p class="warn" aria-live="polite">{{ warn }}</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import InputText from 'openvue/inputtext'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useAttrs, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatList } from '../format'

defineOptions({ inheritAttrs: false })
/** `chips` are the names offered; `names` other spellings accepted. `hash` writes #name# (check-in card) instead of {name}. */
const props = defineProps<{ chips: string[]; names?: string[]; hash?: boolean }>()
const emit = defineEmits<{ commit: [] }>()
const model = defineModel<string>({ required: true })
const attrs = useAttrs()
const { t } = useI18n()

const box = useTemplateRef<{ $el: HTMLInputElement }>('field')
const field = computed(() => box.value?.$el)
const open = ref(false)
let before = ''
const wrap = (n: string) => (props.hash ? `#${n}#` : `{${n}}`)
const accepted = (n: string) => props.chips.includes(n) || !!props.names?.includes(n)

const pieces = computed(() => {
  const text = model.value || String(attrs.placeholder ?? '')
  const out: { text: string; name?: string; ok?: boolean }[] = []
  let i = 0
  for (const m of text.matchAll(props.hash ? /#([^#\s]+)#/g : /\{([^{}]+)\}/g)) {
    if (m.index > i) out.push({ text: text.slice(i, m.index) })
    out.push({ text: m[0], name: m[1], ok: accepted(m[1]!) })
    i = m.index + m[0].length
  }
  out.push({ text: text.slice(i) })
  return out
})
const warn = computed(() => {
  const bad = [...new Set(pieces.value.filter((p) => p.name !== undefined && !p.ok).map((p) => p.text))]
  return bad.length ? t('varInput.unknown', { names: formatList(bad) }) : ''
})

function enter() {
  if (!open.value) before = model.value
  open.value = true
}
function leave(e: FocusEvent) {
  const el = e.currentTarget as HTMLElement
  if (el.contains(e.relatedTarget as Node | null)) return
  commit()
  const hide = () => {
    if (!el.contains(document.activeElement)) open.value = false
  }
  // A press elsewhere blurs the field first: closing at once would move what is below before the release,
  // and the click would miss.
  if (pressing) document.addEventListener('pointerup', () => setTimeout(hide), { once: true, capture: true })
  else hide()
}
let pressing = false
const press = (e: Event) => (pressing = e.type === 'pointerdown')
const PRESSES = ['pointerdown', 'pointerup', 'pointercancel']
onMounted(() => PRESSES.forEach((type) => document.addEventListener(type, press, true)))
onBeforeUnmount(() => PRESSES.forEach((type) => document.removeEventListener(type, press, true)))
function commit() {
  if (model.value === before) return
  before = model.value
  emit('commit')
}

async function put(text: string, from: number, to: number) {
  const max = Number(attrs.maxlength ?? Infinity)
  const next = model.value.slice(0, from) + text + model.value.slice(to)
  if (next.length > max) return
  model.value = next
  await nextTick()
  field.value?.focus()
  field.value?.setSelectionRange(from + text.length, from + text.length)
}
const insert = (n: string) => void put(wrap(n), field.value?.selectionStart ?? model.value.length, field.value?.selectionEnd ?? model.value.length)
function erase(e: KeyboardEvent) {
  const f = field.value!
  const at = f.selectionStart
  if (e.isComposing || e.ctrlKey || e.altKey || at === null || at !== f.selectionEnd) return
  const m = (props.hash ? /#([^#\s]+)#$/ : /\{([^{}]+)\}$/).exec(model.value.slice(0, at))
  if (!m || !accepted(m[1]!)) return
  e.preventDefault()
  void put('', at - m[0].length, at)
}
</script>

<style scoped>
.var-input {
  min-width: 0;
}

.text {
  width: 100%;
}

.pop {
  display: grid;
  gap: 0.25rem;
  margin-top: 0.375rem;
}

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.var {
  padding: 0 0.375rem;
  border: 1px solid var(--p-primary-color);
  border-radius: 4px;
  background: transparent;
  color: var(--p-primary-color);
  font: inherit;
  font-size: 0.8125rem;
}

button.var {
  cursor: pointer;
}

.var.bad {
  border-color: var(--p-red-400);
  color: var(--p-red-400);
}

p {
  margin: 0;
  overflow-wrap: anywhere;
}

.muted {
  color: var(--p-text-muted-color);
}

.warn {
  color: var(--p-red-400);
  font-size: 0.8125rem;
}

.warn:empty {
  display: none;
}
</style>
