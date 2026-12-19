<template>
  <div class="break-layout">
    <FormPanel class="break-panel">
      <FormRow :label="t('screenTools.break.text')" input-id="break-text">
        <InputText
          id="break-text"
          v-model="text.value.value"
          :maxlength="limits.breakCard.textMax"
          :disabled="!card"
          @keydown.enter="text.commit()"
          @blur="text.commit()"
        />
      </FormRow>
      <FormRow :label="t('screenTools.break.countdown')" label-id="break-mode-label">
        <SelectButton
          v-model="mode.value.value"
          :options="MODES"
          :option-label="(m: Mode) => t(`screenTools.break.modes.${m}`)"
          :allow-empty="false"
          aria-labelledby="break-mode-label"
          :disabled="!card"
          @change="mode.commit()"
        />
      </FormRow>
      <FormRow v-if="mode.value.value === 'minutes'" :label="t('screenTools.break.minutes')" input-id="break-minutes">
        <InputNumber
          v-model="minutes.value.value"
          input-id="break-minutes"
          :min="1"
          :max="limits.breakCard.minutesMax"
          :max-fraction-digits="0"
          :allow-empty="false"
          :use-grouping="false"
          :disabled="!card"
          @keydown.enter="minutes.commit()"
          @blur="minutes.commit()"
        />
      </FormRow>
      <FormRow v-else :label="t('screenTools.break.until')" input-id="break-until">
        <!-- 24-hour text: a native time input shows 上午/下午 on a Chinese Windows. -->
        <InputMask
          id="break-until"
          v-model="until.value.value"
          mask="99:99"
          placeholder="20:00"
          inputmode="numeric"
          :disabled="!card"
          @keydown.enter="until.commit()"
          @blur="until.commit()"
        />
      </FormRow>
      <FormRow :label="t('screenTools.break.endText')" input-id="break-end-text">
        <InputText
          id="break-end-text"
          v-model="endText.value.value"
          :maxlength="limits.breakCard.textMax"
          :disabled="!card"
          @keydown.enter="endText.commit()"
          @blur="endText.commit()"
        />
      </FormRow>
      <template #foot>
        <div class="actions">
          <Button :label="t('screenTools.break.hide')" text :disabled="!card?.shown" @click="hide" />
          <Button :label="t('screenTools.break.show')" :disabled="!card" @click="show" />
        </div>
      </template>
    </FormPanel>

    <section :aria-label="t('screenTools.break.preview')" class="preview">
      <div class="card">
        <i class="pi pi-moon" aria-hidden="true"></i>
        <b v-if="(card?.shown ? card.text : text.value.value)">{{ card?.shown ? card.text : text.value.value }}</b>
        <output>{{ previewNumber }}</output>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputMask from 'openvue/inputmask'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import SelectButton from 'openvue/selectbutton'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useToast } from 'openvue/usetoast'
import { infoToast } from '../../../src/admin/toasts'
import { countdownText } from '../../../src/clock'
import { type BreakCard, breakLeftMs } from '../../../src/overlay/break/breakCard'
import { type Schemas, api, client } from '../../../src/admin/api'
import { settingQueue, useDrawerSetting } from '../../../src/admin/drawer'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import { countdownOf, hideBreak, showBreak } from '../../../src/admin/screenTools'
import limits from '../../../src/api/limits.json'

type Mode = BreakCard['mode']
const MODES: Mode[] = ['minutes', 'until']

const props = defineProps<{
  /** The latest `screen.break`; `undefined` until the live connection has it. */
  card?: BreakCard
}>()
const emit = defineEmits<{ error: [unknown] }>()
const { t } = useI18n()
const toast = useToast()

const now = ref(Date.now())
const ticker = setInterval(() => (now.value = Date.now()), 500)
onBeforeUnmount(() => clearInterval(ticker))
// A tick up to 500 ms old would count a card that just arrived past its length (10:01 before 10:00).
watch(
  () => props.card,
  () => (now.value = Date.now()),
)

// The settings as saved; PUT takes them all, so each save sends the others as they are now.
const saved = {
  text: ref(''),
  end_text: ref(''),
  mode: ref<Mode>('minutes'),
  minutes: ref(10),
  until_time: ref('20:00'),
}
watch(
  () => props.card,
  (c) => {
    if (!c) return
    saved.text.value = c.text
    saved.end_text.value = c.endText
    saved.mode.value = c.mode
    saved.minutes.value = c.minutes
    saved.until_time.value = c.untilTime
  },
  { immediate: true },
)
const body = (): Schemas['BreakSettingsBody'] => ({
  text: saved.text.value,
  end_text: saved.end_text.value,
  mode: saved.mode.value,
  minutes: saved.minutes.value,
  until_time: saved.until_time.value,
})
const save = (patch: Partial<Schemas['BreakSettingsBody']>) =>
  api(client.PUT('/api/admin/screen-tools/break', { body: { ...body(), ...patch } }))
const queue = settingQueue()
const text = useDrawerSetting(saved.text, (v) => save({ text: v }), queue)
const endText = useDrawerSetting(saved.end_text, (v) => save({ end_text: v }), queue)
const mode = useDrawerSetting(saved.mode, (v) => save({ mode: v }), queue)
const minutes = useDrawerSetting(saved.minutes, (v) => save({ minutes: v }), queue)
const until = useDrawerSetting(saved.until_time, (v) => save({ until_time: v }), queue)

const previewNumber = computed(() => {
  const c = props.card
  if (c?.shown) return breakLeftMs(c, now.value) > 0 ? countdownText(breakLeftMs(c, now.value)) : c.endText
  return mode.value.value === 'minutes' ? countdownText(minutes.value.value * 60_000) : until.value.value
})

async function show() {
  // Fields not yet committed (still focused) go first, so the card shows what is on screen.
  const ok = (await Promise.all([text, endText, mode, minutes, until].map((s) => s.commit()))).every(Boolean)
  if (!ok) return
  try {
    await showBreak(countdownOf({ mode: saved.mode.value, minutes: saved.minutes.value, untilTime: saved.until_time.value }))
    toast.add(infoToast(t('screenTools.breakStarted')))
  } catch (e) {
    emit('error', e)
  }
}

async function hide() {
  try {
    await hideBreak()
  } catch (e) {
    emit('error', e)
  }
}
</script>

<style scoped>
/* Two halves on a wide page, else the preview under the form (the single-file prototype's `.split`). */
.break-layout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 1.5rem;
  align-items: start;
}

.break-panel {
  width: 100%;
}

@container view (max-width: 64rem) {
  .break-layout {
    grid-template-columns: minmax(0, 1fr);
  }

  .break-panel {
    max-width: 36rem;
  }
}

@media (max-width: 1100px) {
  .break-layout {
    grid-template-columns: minmax(0, 1fr);
  }

  .break-panel {
    max-width: 36rem;
  }
}

.actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  margin-left: auto;
  gap: 0.5rem;
  width: 100%;
}

/* A stand-in for the OBS canvas, the card sized as the single-file prototype drew it. */
.preview {
  container-type: inline-size;
  display: grid;
  place-items: center;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: 4px;
  background: repeating-conic-gradient(var(--p-surface-800) 0% 25%, var(--p-surface-900) 0% 50%) 0 0 / 1.25rem 1.25rem;
}

.card {
  display: grid;
  justify-items: center;
  gap: 0.6cqw;
  padding: 2cqw 4cqw;
  border-radius: 1.5cqw;
  background: rgb(0 0 0 / 70%);
  color: #fff;
  font-size: 3.2cqw;
  white-space: nowrap;
}

.card .pi {
  color: #facc15;
  font-size: 3.6cqw;
}

.card output {
  font-size: 6cqw;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

/* As the single-file prototype, a narrow window puts each label over its field. */
@media (max-width: 900px) {
  :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }

  :deep(.form-row:not(.end) .hint) {
    grid-column: 1;
  }
}
</style>
