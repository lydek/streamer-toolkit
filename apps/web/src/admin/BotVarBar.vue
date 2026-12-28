<template>
  <!-- The variables a bot message can use there: the chips show the Chinese name and put that form at the caret
       (the Host takes it as well as the English one, docs/modules/chat-bot.md), as the defaults are written.
       Outlined with a plus, so the row reads as "insert", not as tabs. -->
  <div class="var-bar" role="group" :aria-label="t('bot.vars.insert')">
    <Button
      v-for="v in vars"
      :key="v"
      type="button"
      size="small"
      outlined
      icon="pi pi-plus"
      :label="t(`bot.vars.${v}`)"
      :title="token(v)"
      :data-var="v"
      :disabled="usable && !usable.includes(v)"
      v-bind="v === 'count' ? { popovertarget: menu } : {}"
      @mousedown.prevent
      @click="v === 'count' || insert(v)"
    />
    <!-- 計數 names a counter: picked from the ones there are, not typed. -->
    <div v-if="vars.includes('count')" :id="menu" ref="panel" v-bind="{ popover: 'auto' }" class="counter-menu" @toggle="opened">
      <!-- Enter takes the first match, and never submits the form the bar is in. -->
      <InputText
        v-model="query"
        type="search"
        autofocus
        autocomplete="off"
        :aria-label="t('bot.vars.searchCounters')"
        :placeholder="t('bot.vars.searchCounters')"
        @keydown.enter="takeFirst"
      />
      <div class="names">
        <button v-for="name in found" :key="name" type="button" @click="choose(name)">{{ name }}</button>
        <p v-if="names && !found.length">{{ t(names.length ? 'bot.vars.noMatch' : 'bot.vars.noCounters') }}</p>
      </div>
      <span v-if="inDialog" class="to-counters">{{ t('bot.vars.toCounters') }}</span>
      <RouterLink v-else to="/counters">{{ t('bot.vars.toCounters') }}</RouterLink>
    </div>
    <small class="full" role="status">{{ full ? t('varInput.full', { max: full }) : '' }}</small>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { computed, ref, useId, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { type BotVar, VAR_NAMES, VAR_SAMPLES, token } from './botVars'
import { counterNames, readCounterNames } from './counterNames'
import { insertSpot, typeInto } from './insertSpot'

const props = defineProps<{
  vars: readonly BotVar[]
  /** The id of the input or textarea the chips insert into. */
  field: string
  /** The ones that field can use; the others are disabled. */
  usable?: readonly BotVar[]
  /** In a dialog a link would leave the page and drop what is typed: it only says where to go. */
  inDialog?: boolean
}>()

const { t } = useI18n()
/** The limit a variable did not fit under, when nothing around the field has said so. */
const full = ref(0)

const menu = useId()
// A brace in a name would end the variable early.
const names = computed(() => counterNames.value?.filter((name) => !/[{}]/.test(name)))
const query = ref<string | undefined>('')
const found = computed(() => (names.value ?? []).filter((name) => name.toLowerCase().includes((query.value ?? '').trim().toLowerCase())))
const panel = useTemplateRef<HTMLElement>('panel')

async function opened(e: Event) {
  if ((e as ToggleEvent).newState === 'closed') return
  query.value = ''
  await readCounterNames()
}

function takeFirst(e: KeyboardEvent) {
  // This Enter picks the input method's word.
  if (e.isComposing) return
  e.preventDefault()
  if (found.value.length) choose(found.value[0]!)
}

function choose(name: string) {
  panel.value?.hidePopover?.()
  insert('count', name)
}

/** Replaces the field's selection (or puts it at the caret), never inside another variable, then selects the sample part
    for typing over. `value` is one already picked, which goes in as it is. */
function insert(v: BotVar, value?: string) {
  const el = document.getElementById(props.field) as HTMLInputElement | HTMLTextAreaElement | null
  if (!el) return
  const text = value === undefined ? token(v) : `{${VAR_NAMES[v]}:${value}}`
  const caret = el.selectionStart ?? el.value.length
  const [start, end] = insertSpot(el.value, caret, el.selectionEnd ?? caret)
  full.value = 0
  if (el.maxLength >= 0 && el.value.length - (end - start) + text.length > el.maxLength) {
    if (el.dispatchEvent(new Event('field-full', { bubbles: true, cancelable: true }))) full.value = el.maxLength
    el.addEventListener('input', () => (full.value = 0), { once: true })
    return
  }
  typeInto(el, start, end, text)
  const sample = value === undefined && VAR_SAMPLES[v]
  // Right before the closing brace.
  const at = start + text.length - 1
  if (sample) el.setSelectionRange(at - sample.length, at)
  // `change` is what saves a field that saves as it changes.
  el.addEventListener('input', saveUndone)
  el.dispatchEvent(new Event('change'))
}

/** Undone back to what was loaded, the browser fires no `change` on leaving, and the variable would stay saved. */
function saveUndone(e: Event) {
  if ((e as InputEvent).inputType?.startsWith('history')) e.target!.dispatchEvent(new Event('change'))
}
</script>

<style scoped>
.var-bar {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  margin-top: 0.375rem;
}

.full {
  flex-basis: 100%;
  color: var(--p-text-muted-color);
}

.full:empty {
  display: none;
}

/* By the chip that opens it, where the browser places a popover so; flipped up when there is no room below. One size
   however many counters are found, the search above and the link to make one always in sight. */
.counter-menu {
  inset: auto;
  position-area: block-end span-inline-end;
  position-try-fallbacks: flip-block, flip-inline, flip-block flip-inline;
  margin: 0.25rem 0;
  width: min(18rem, calc(100vw - 2rem));
  height: min(18rem, 50dvh);
  padding: 0.5rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
  background: var(--p-content-background);
  color: var(--p-text-color);
  box-shadow: 0 0.5rem 2rem rgb(0 0 0 / 0.5);
}

/* A phone has no room beside the chip either way, and the browser then keeps the panel half outside. */
@media (max-width: 480px) {
  .counter-menu {
    inset: 0;
    position-area: none;
    margin: auto;
  }
}

.counter-menu:popover-open {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

.names {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
}

.names > *,
.counter-menu a {
  display: block;
  width: 100%;
  margin: 0;
  padding: 0.5rem 0.75rem;
  border: 0;
  border-radius: var(--p-content-border-radius);
  background: none;
  color: inherit;
  font: inherit;
  text-align: start;
  overflow-wrap: anywhere;
}

.names > button:hover,
.counter-menu a:hover {
  background: var(--p-content-hover-background);
}

.names > p {
  color: var(--p-text-muted-color);
}

.counter-menu a,
.to-counters {
  border-top: 1px solid var(--p-content-border-color);
  border-radius: 0;
}

.to-counters {
  padding: 0.5rem 0.75rem;
  color: var(--p-text-muted-color);
}
</style>
