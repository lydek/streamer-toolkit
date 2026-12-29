<template>
  <!-- 試試看: what the chat would get, filled in by the Host; nothing is sent, no cooldown is taken. -->
  <div class="try">
    <div class="inputs">
      <template v-if="command">
        <label>
          <span>{{ t('bot.try.viewer') }}</span>
          <InputText v-model="viewer" data-try="viewer" :maxlength="limits.twitch.loginMax" @keydown.enter.prevent="run" />
        </label>
        <label>
          <span>{{ t('bot.try.args') }}</span>
          <InputText v-model="args" data-try="args" :maxlength="limits.chat.messageMax" @keydown.enter.prevent="run" />
        </label>
      </template>
      <Button type="button" data-try="run" icon="pi pi-play" :label="t('bot.try.run')" severity="secondary" :disabled="!template.trim()" @click="run" />
    </div>
    <p class="out" role="status">{{ result }}</p>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { tryMessage, tryError } from './botVars'
import limits from '../api/limits.json'

const props = defineProps<{
  template: string
  /** A command reply: with a sample viewer and what they type after the command. */
  command?: boolean
}>()
const { t } = useI18n()
const viewer = ref(t('bot.try.sampleViewer'))
const args = ref('')
const result = ref('')
let latest = 0

// A result is only shown for what it was filled in from.
watch([() => props.template, viewer, args], () => {
  result.value = ''
  latest++
})

async function run() {
  if (!props.template.trim()) return
  const turn = ++latest
  const sample = props.command ? { viewer: viewer.value.trim() || t('bot.try.sampleViewer'), args: args.value } : {}
  const shown = await tryMessage({ template: props.template, ...sample }).then((r) => r.text ?? t('bot.try.nothing'), tryError)
  if (turn === latest) result.value = shown
}
</script>

<style scoped>
.try {
  display: grid;
  gap: 0.5rem;
}

.inputs {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 0.5rem;
}

label {
  display: grid;
  flex: 1 1 8rem;
  gap: 0.25rem;
  min-width: 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

label .p-inputtext {
  width: 100%;
}

.out {
  margin: 0;
  padding: 0.5rem 0.75rem;
  border-radius: var(--p-border-radius-md);
  background: var(--p-surface-800);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.out:empty {
  padding: 0;
}
</style>
