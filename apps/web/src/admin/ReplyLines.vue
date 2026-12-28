<template>
  <!-- A command's replies, one sentence a field: with more than one, each use answers with one of them at random. -->
  <div ref="root" class="reply-lines">
    <div class="list" :class="{ one: lines.length === 1 }">
      <div v-for="(line, i) in lines" :key="i" class="line">
        <span v-if="lines.length > 1" class="no" aria-hidden="true">{{ i + 1 }}</span>
        <VarBlocks :value="line" :known="known">
          <Textarea
            :id="lineId(i)"
            v-filled
            :model-value="line"
            :aria-label="i ? t('bot.commands.line', { n: i + 1 }) : undefined"
            :maxlength="max"
            rows="1"
            @update:model-value="set(i, $event)"
            @focus="emit('field', lineId(i))"
            @paste="paste($event, i)"
          />
        </VarBlocks>
        <Button
          v-if="lines.length > 1"
          type="button"
          class="remove"
          icon="pi pi-times"
          severity="secondary"
          text
          :aria-label="t('bot.commands.removeLine', { n: i + 1 })"
          @click="secondPress($event) || remove(i)"
        />
      </div>
    </div>
    <div class="foot">
      <Button type="button" class="add" icon="pi pi-plus" size="small" text :label="t('bot.commands.addLine')" :disabled="lines.length >= limits.bot.repliesMax" @click="add" />
      <!-- A removed sentence comes back where it was: the browser's own undo does not reach it. -->
      <Button v-if="removed && lines.length < limits.bot.repliesMax" type="button" class="undo" icon="pi pi-undo" size="small" text :label="t('bot.commands.undoRemove')" @click="restore" />
      <span role="status" class="left">{{ left ? t('bot.commands.pasteLeft', { n: left, max: limits.bot.repliesMax }) : '' }}</span>
      <span v-if="lines.length > 1">{{ t('bot.commands.oneOf', { count: lines.length }) }}</span>
    </div>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Textarea from 'openvue/textarea'
import { nextTick, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { secondPress } from './page'
import VarBlocks from './VarBlocks.vue'
import { vFilled } from './validity'
import limits from '../api/limits.json'

const props = defineProps<{ known: (inner: string) => boolean; max: number }>()
/** `field`: the id of the sentence now being typed in, where the variable chips insert. */
const emit = defineEmits<{ field: [id: string] }>()
const lines = defineModel<string[]>({ required: true })
const { t } = useI18n()
const root = useTemplateRef<HTMLElement>('root')

const lineId = (i: number) => (i ? `cmd-reply-${i}` : 'cmd-reply')
const set = (i: number, text: string | undefined) => (lines.value = lines.value.map((line, at) => (at === i ? (text ?? '') : line)))
const focus = (i: number) => void nextTick(() => root.value?.querySelectorAll('textarea')[i]?.focus())

function add() {
  // Read before it is set: the parent hands the longer list back only on its next render.
  const at = lines.value.length
  lines.value = [...lines.value, '']
  focus(at)
}

/** The last sentence removed that had words. The dialog may keep it: asking about a deletion takes this away and back. */
const removed = defineModel<{ at: number; text: string }>('removed')
/** Pasted sentences there was no room for: the list is full then, so said until one is removed. */
const left = ref(0)

function remove(i: number) {
  const text = lines.value[i]!
  if (text.trim()) removed.value = { at: i, text }
  lines.value = lines.value.filter((_, at) => at !== i)
  left.value = 0
  focus(Math.max(0, i - 1))
}

function restore() {
  const { at, text } = removed.value!
  const i = Math.min(at, lines.value.length)
  lines.value = [...lines.value.slice(0, i), text, ...lines.value.slice(i)]
  removed.value = undefined
  focus(i)
}

/** Several lines pasted into a field become a sentence each: into it if it is empty, else after it. */
function paste(e: ClipboardEvent, i: number) {
  const parts = (e.clipboardData?.getData('text') ?? '')
    .split('\n')
    .map((part) => part.trim())
    .filter(Boolean)
  if (parts.length < 2) return
  e.preventDefault()
  const empty = !lines.value[i]!.trim()
  const next = [...lines.value]
  // Only as many as there is room for: what is already written is never pushed out.
  // Cut by characters, as the Host counts, so an emoji is never cut in half.
  const room = limits.bot.repliesMax - next.length + (empty ? 1 : 0)
  const fitting = parts.slice(0, room).map((part) => [...part].slice(0, props.max).join(''))
  next.splice(empty ? i : i + 1, empty ? 1 : 0, ...fitting)
  lines.value = next
  left.value = parts.length - fitting.length
}
</script>
<style scoped>
.reply-lines {
  display: grid;
  gap: 0.375rem;
  min-width: 0;
}

/* One height however many sentences there are, so nothing below moves when one is added. */
.list {
  display: grid;
  align-content: start;
  gap: 0.375rem;
  height: min(13rem, 40dvh);
  overflow-y: auto;
  /* Room for a focused field's ring. */
  padding: 2px;
}

.list.one {
  align-content: stretch;
}

.line {
  display: flex;
  align-items: stretch;
  gap: 0.25rem;
}

.line > .full-note {
  flex: 1;
}

.no {
  min-width: 1.5rem;
  padding-top: 0.5rem;
  color: var(--p-text-muted-color);
  text-align: end;
  font-variant-numeric: tabular-nums;
}

.line:focus-within .no {
  color: var(--p-primary-color);
  font-weight: 700;
}

.remove {
  align-self: start;
}

/* A long sentence shows whole; a short one takes a line, so more of them are in sight. */
.line :deep(textarea) {
  field-sizing: content;
}

.one :deep(textarea) {
  height: 100%;
}

.foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.5rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
