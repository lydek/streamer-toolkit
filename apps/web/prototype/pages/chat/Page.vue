<template>
  <FullPage tile="chat">
    <ChatPreview />
    <!-- As the old prototype: the OBS chip ends the templates' own heading row (the picker has no slot for it). -->
    <Teleport defer to=".preview-section .head">
      <ObsStatusLink overlay="/overlay/chat/" />
    </Teleport>
    <section class="events" aria-labelledby="chat-events">
      <div class="head">
        <h2 id="chat-events">{{ t('chat.events.heading') }}</h2>
        <span>{{ t('chat.events.hint') }}</span>
      </div>
      <FormPanel>
        <FormRow v-for="(w, kind) in WORDS.chat" :key="kind" :label="w.label" :input-id="`cw-${kind}`">
          <span class="word">
            <VarInput
              :id="`cw-${kind}`"
              :model-value="typed[kind] ?? words.chat[kind] ?? ''"
              :chips="w.fields.map(fieldLabel)"
              :names="w.fields"
              :placeholder="w.text"
              maxlength="100"
              @update:model-value="typed[kind] = $event"
              @commit="saved(kind, w.label)"
            />
            <ToggleSwitch v-model="chatEvents[kind]" :aria-label="t('chat.events.show', { name: w.label })" @update:model-value="(on: boolean) => switched(w.label, on)" />
          </span>
        </FormRow>
      </FormPanel>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import FullPage from '../../../src/admin/FullPage.vue'
import ChatPreview from '../../../src/admin/ChatPreview.vue'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import { successToast } from '../../../src/admin/toasts'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { reactive } from 'vue'
import { useI18n } from 'vue-i18n'
// The event lines have no contract yet. The template editor keeps them, so the two screens stay in step.
import { WORDS, fieldLabel } from '../template-editor/model'
import { chatEvents, words } from '../template-editor/store'
import VarInput from '../template-editor/VarInput.vue'

const { t } = useI18n()
const toast = useToast()
// A line saves when it is left or on Enter, as on the alerts page.
const typed = reactive<Record<string, string>>({})
function saved(kind: string, name: string) {
  if (typed[kind] === undefined) return
  const value = typed[kind].trim()
  if (value) words.chat[kind] = value
  else delete words.chat[kind]
  delete typed[kind]
  toast.add(successToast(t('chat.events.saved', { name })))
}
const switched = (name: string, on: boolean) => toast.add(successToast(t(on ? 'chat.events.switchedOn' : 'chat.events.switchedOff', { name })))
</script>

<style scoped>
.events {
  max-width: 60rem;
  margin-top: 1.5rem;
}

.head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.25rem 0.75rem;
  margin-bottom: 0.5rem;
}

.head h2 {
  margin: 0;
  font-size: 1.125rem;
}

.head span {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.word {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.word input {
  width: 20rem;
  min-width: 0;
  max-width: 100%;
}
</style>
