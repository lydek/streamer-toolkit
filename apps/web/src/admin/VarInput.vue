<template>
  <!-- A text field; while it has focus, chips insert a variable and a line shows what the text says.
       Backspace after a variable removes it whole. `commit` fires on Enter and on leaving, when the text changed. -->
  <div class="var-input" @focusin="enter" @focusout="leave">
    <InputText
      ref="field"
      v-model="model"
      v-bind="$attrs"
      class="text"
      :aria-describedby="describedBy"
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
      <p :id="warnId" class="warn" aria-live="polite">{{ warn }}</p>
      <p class="full" role="status">{{ full }}</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import InputText from 'openvue/inputtext'
import { computed, onBeforeUnmount, onMounted, ref, useAttrs, useId, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatList } from '../format'
import { BRACED, insertSpot, typeInto } from './insertSpot'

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
const pattern = computed(() => (props.hash ? /#([^#\s]+)#/g : BRACED))
const accepted = (n: string) => props.chips.includes(n) || !!props.names?.includes(n)

const pieces = computed(() => {
  const text = model.value || String(attrs.placeholder ?? '')
  const out: { text: string; name?: string; ok?: boolean }[] = []
  let i = 0
  for (const m of text.matchAll(pattern.value)) {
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

const max = computed(() => Number(attrs.maxlength ?? Infinity))
/** The text an insert did not fit into; typing anything lets go of it. */
const refused = ref<string>()
const full = computed(() => (model.value.length >= max.value || refused.value === model.value ? t('varInput.full', { max: max.value }) : ''))

const warnId = useId()
/** The warning too, while it says something, beside whatever the page already described the field with. */
const describedBy = computed(() => [attrs['aria-describedby'], open.value && warn.value ? warnId : ''].filter(Boolean).join(' ') || undefined)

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
  if (!pressing) return hide()
  const released = new AbortController()
  const release = () => {
    released.abort()
    setTimeout(hide)
  }
  for (const type of RELEASES) document.addEventListener(type, release, { capture: true, signal: released.signal })
}
let pressing = false
const press = (e: Event) => (pressing = e.type === 'pointerdown')
/** A drag or a scroll that begins with the press cancels it. */
const RELEASES = ['pointerup', 'pointercancel']
const PRESSES = ['pointerdown', ...RELEASES]
onMounted(() => PRESSES.forEach((type) => document.addEventListener(type, press, true)))
onBeforeUnmount(() => PRESSES.forEach((type) => document.removeEventListener(type, press, true)))
function commit() {
  if (model.value === before) return
  before = model.value
  emit('commit')
}

function put(text: string, from: number, to: number) {
  if (model.value.length - (to - from) + text.length > max.value) return void (refused.value = model.value)
  typeInto(field.value!, from, to, text)
}
function insert(n: string) {
  const end = model.value.length
  put(wrap(n), ...insertSpot(model.value, field.value?.selectionStart ?? end, field.value?.selectionEnd ?? end, pattern.value))
}
function erase(e: KeyboardEvent) {
  const f = field.value!
  const at = f.selectionStart
  if (e.isComposing || e.keyCode === 229 || e.ctrlKey || e.altKey || e.metaKey || at === null || at !== f.selectionEnd) return
  const m = (props.hash ? /#([^#\s]+)#$/ : /\{([^{}]+)\}$/).exec(model.value.slice(0, at))
  if (!m || !accepted(m[1]!)) return
  e.preventDefault()
  put('', at - m[0].length, at)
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

.full {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.full:empty,
.warn:empty {
  display: none;
}
</style>
