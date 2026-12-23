<template>
  <!-- One thank-you or welcome message: ▶ shows it filled in as a toast, and what would not be replaced is listed; ↺ puts
       back the default (its placeholder), and keeps its place when hidden so every row's ▶ lines up. -->
  <div class="greet-field">
    <div class="line">
      <InputText :id="id" v-model="model" :aria-label="t('bot.greetings.field', { name: label })" :maxlength="limits.chat.messageMax" :placeholder="placeholder" @focus="emit('focus')" @change="emit('change')" />
      <Button type="button" icon="pi pi-play" text :data-try="id" :aria-label="t('bot.try.row', { name: label })" :title="t('bot.try.run')" @click="run" />
      <Button
        type="button"
        icon="pi pi-undo"
        text
        :class="{ unchanged: model === placeholder }"
        :aria-hidden="model === placeholder || undefined"
        :tabindex="model === placeholder ? -1 : undefined"
        :aria-label="t('bot.greetings.resetFor', { name: label })"
        :title="t('bot.greetings.reset')"
        @click="reset"
      />
    </div>
    <BotReplyCheck :message="sample" />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import BotReplyCheck from '../../../src/admin/BotReplyCheck.vue'
import { tryError, tryMessage } from '../../../src/admin/botVars'
import { errorToast, infoToast, warnToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'

const props = defineProps<{
  id: string
  /** Which message this is, for the ▶'s name. */
  label: string
  placeholder: string
  /** The sample bits, or raid viewers; absent for an event without a number. */
  amount?: number
}>()
const model = defineModel<string>({ required: true })
const emit = defineEmits<{ focus: []; change: [] }>()
const { t } = useI18n()
const toast = useToast()
const sample = computed(() => ({ template: model.value, viewer: t('bot.try.sampleViewer'), amount: props.amount }))

function reset() {
  model.value = props.placeholder
  emit('change')
  // The pressed button hides itself.
  document.getElementById(props.id)?.focus()
}

async function run() {
  try {
    const r = await tryMessage(sample.value)
    toast.add((r.left.length ? warnToast : infoToast)(r.text ?? t('bot.try.nothing')))
  } catch (e) {
    toast.add(errorToast(tryError(e)))
  }
}
</script>

<style scoped>
.greet-field {
  display: grid;
  gap: 0.25rem;
  min-width: 0;
}

.line {
  display: flex;
  align-items: center;
  gap: 0.25rem;
}

.unchanged {
  visibility: hidden;
}

.line .p-inputtext {
  flex: 1;
  min-width: 0;
  max-width: 20rem;
}
</style>
