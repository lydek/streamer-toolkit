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
      :title="zhToken(v)"
      :data-var="v"
      :disabled="usable && !usable.includes(v)"
      @mousedown.prevent
      @click="insert(v)"
    />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useI18n } from 'vue-i18n'
import type { BotVar } from '../../../src/admin/botVars'

const props = defineProps<{
  vars: readonly BotVar[]
  /** The id of the input or textarea the chips insert into. */
  field: string
  /** The ones that field can use; the others are disabled. */
  usable?: readonly BotVar[]
}>()

const { t } = useI18n()
// The samples in Chinese too; the chip's own name is the variable's Chinese name.
const ZH_SAMPLES: Partial<Record<BotVar, string>> = { random: '1-100', pick: '甲|乙', count: '名稱' }
const zhName = (v: BotVar) => t(`bot.vars.${v}`)
const zhToken = (v: BotVar) => '{' + zhName(v) + (ZH_SAMPLES[v] ? ':' + ZH_SAMPLES[v] : '') + '}'

/** Replaces the field's selection (or puts it at the caret), then selects the sample part for typing over. */
function insert(v: BotVar) {
  const el = document.getElementById(props.field) as HTMLInputElement | HTMLTextAreaElement | null
  if (!el) return
  const text = zhToken(v)
  const start = el.selectionStart ?? el.value.length
  const end = el.selectionEnd ?? start
  if (el.maxLength >= 0 && el.value.length - (end - start) + text.length > el.maxLength) return
  el.setRangeText(text, start, end, 'end')
  el.focus()
  const sample = ZH_SAMPLES[v]
  const at = start + zhName(v).length + 2
  if (sample) el.setSelectionRange(at, at + sample.length)
  // `input` updates the model; `change` is what saves a field that saves as it changes.
  el.dispatchEvent(new Event('input'))
  el.dispatchEvent(new Event('change'))
}
</script>

<style scoped>
.var-bar {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  margin-top: 0.375rem;
}
</style>
