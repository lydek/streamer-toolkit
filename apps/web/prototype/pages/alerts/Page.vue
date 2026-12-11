<template>
  <FullPage tile="alerts" overlay="alerts">
    <!-- 樣板: the first of the alerts pages (每種事件 and 最近事件 are their own pages). -->
    <TemplatePicker overlay="alerts" :ids="BUILT_IN" :label="(id) => t(`alerts.templates.${id}`)" :start="start" />

    <section class="words" aria-labelledby="alert-words">
      <div class="words-head">
        <h2 id="alert-words">{{ t('alerts.wordsHeading') }}</h2>
        <span>{{ t('alerts.wordsNote') }}</span>
      </div>
      <div class="card">
        <FormRow v-for="(w, kind) in WORDS.alerts" :key="kind" :label="w.label" :input-id="`aw-${kind}`" top>
          <VarInput
            :id="`aw-${kind}`"
            :model-value="typed[kind] ?? words.alerts[kind] ?? ''"
            :chips="w.fields.map(fieldLabel)"
            :names="w.fields"
            :placeholder="w.text"
            maxlength="100"
            @update:model-value="typed[kind] = $event"
            @commit="save(kind, w.label)"
          />
        </FormRow>
      </div>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import { useToast } from 'openvue/usetoast'
import { reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Incoming } from '../../../src/overlay/chat/chat'
import type { Schemas } from '../../../src/admin/api'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { successToast } from '../../../src/admin/toasts'
import TemplatePicker from '../../../src/admin/TemplatePicker.vue'
import { WORDS, fieldLabel } from '../template-editor/model'
import { words } from '../template-editor/store'
import VarInput from '../template-editor/VarInput.vue'

// Keys of a full record, so a template added to the Host's list fails the typecheck until it is listed here.
const BUILT_IN = Object.keys({ default: 0, banner: 0, text: 0 } satisfies Record<Schemas['AlertTemplate'], 0>)

const { t } = useI18n()
const toast = useToast()

// The wording is shared with the template editor; a field saves when it is left or on Enter.
const typed = reactive<Record<string, string>>({})
function save(kind: string, label: string) {
  // Enter saves and then blur saves again: the second call has no draft left.
  if (typed[kind] === undefined) return
  const value = typed[kind].trim()
  if (value) words.alerts[kind] = value
  else delete words.alerts[kind]
  delete typed[kind]
  toast.add(successToast(t('alerts.wordsSaved', { label })))
}

/** The old file's sample, a new subscriber, which a preview plays over and over; live alerts take its place. */
const start = (): Incoming[] => [
  { type: 'snapshot', version: 1, seq: 0, payload: { 'chat.removed': [], 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'chat.text_size': [] } },
  {
    id: 'sample',
    type: 'alert',
    version: 1,
    seq: 0,
    occurredAt: new Date(0).toISOString(),
    source: 'simulation',
    payload: {
      kind: 'subscribe',
      userId: 'sample',
      userLogin: 'kai_0921',
      userName: '阿凱',
      tier: 1,
      durationMs: 4000,
      sound: { kind: 'built_in', volume: 100 },
    },
  },
]
</script>

<style scoped>
.words {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  margin-top: 1.5rem;
}

.words-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.5rem 0.75rem;
}

.words h2 {
  margin: 0;
}

.words-head span {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.card {
  padding: 0.5rem 1rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
  background: var(--p-content-background);
}

/* The old file's text boxes stop at 20rem. */
.card :deep(.var-input) {
  max-width: 20rem;
}
</style>
