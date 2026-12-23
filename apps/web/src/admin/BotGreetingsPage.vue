<template>
  <!-- 聊天機器人 › 自動感謝與歡迎: one message per event, each switched on its own; saved as it changes. -->
  <FullPage>
    <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>
    <FormPanel v-if="g" class="greetings">
      <!-- One bar for the card: it inserts into the field focused last. -->
      <BotVarBar class="bar" :field="lastField" :vars="GREETING_VARS" :usable="usable" />
      <FormRow
        v-for="row in GREETINGS"
        :key="row"
        :label="name(row)"
        :input-id="row === 'bits' ? undefined : `greet-${row}`"
        :label-id="row === 'bits' ? 'greet-bits' : undefined"
        top
      >
        <div class="greet">
          <div class="fields">
            <div v-if="row === 'bits'" class="tiers" role="group" aria-labelledby="greet-bits">
              <div v-for="tier in TIERS" :key="tier" class="tier">
                <label :for="`greet-bits-${tier}`">{{ t(`bot.greetings.bits.tiers.${tier}`) }}</label>
                <BotGreetingField
                  :id="`greet-bits-${tier}`"
                  v-model="g.bits[TIER_KEYS[tier]]"
                  :label="`${name(row)} ${t(`bot.greetings.bits.tiers.${tier}`)}`"
                  :placeholder="t(`bot.greetings.bits.examples.${tier}`)"
                  :amount="SAMPLE_BITS[tier]"
                  @focus="lastField = `greet-bits-${tier}`"
                  @change="save"
                />
              </div>
            </div>
            <BotGreetingField
              v-else
              :id="`greet-${row}`"
              v-model="message(row).message"
              :label="name(row)"
              :placeholder="t(`bot.greetings.${row}.example`)"
              :amount="row === 'raid' ? SAMPLE_RAIDERS : undefined"
              @focus="lastField = `greet-${row}`"
              @change="save"
            />
            <template v-if="row === 'returning'">
              <SelectButton
                :model-value="g.returning.post ? 'say' : 'mark'"
                :options="RETURNING"
                :option-label="(m: string) => t(`bot.greetings.returning.modes.${m}`)"
                :allow-empty="false"
                :aria-label="t('bot.greetings.returning.how')"
                aria-describedby="greet-returning-hint"
                @update:model-value="(m: string) => { g!.returning.post = m === 'say'; save() }"
              />
              <label class="days">
                {{ t('bot.greetings.returning.after') }}
                <span class="unit-field">
                  <InputNumber
                    v-model="g.returning.days"
                    :min="1"
                    :max="limits.bot.returnDaysMax"
                    :max-fraction-digits="0"
                    :use-grouping="false"
                    :aria-label="t('bot.greetings.returning.after')"
                    @blur="save"
                  />
                  <span>{{ t('bot.greetings.returning.days') }}</span>
                </span>
              </label>
            </template>
          </div>
          <ToggleSwitch
            :model-value="switchOf(row).enabled"
            :aria-label="t('bot.greetings.enabled', { name: name(row) })"
            @update:model-value="(on: boolean) => { switchOf(row).enabled = on; save() }"
          />
        </div>
        <template v-if="row === 'returning'" #hint><span id="greet-returning-hint">{{ t('bot.greetings.returning.hint') }}</span></template>
      </FormRow>
    </FormPanel>
  </FullPage>
</template>

<script setup lang="ts">
import InputNumber from 'openvue/inputnumber'
import SelectButton from 'openvue/selectbutton'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import BotGreetingField from './BotGreetingField.vue'
import BotVarBar from './BotVarBar.vue'
import { type BotVar, GREETING_VARS } from './botVars'
import { changedSince } from './changedSince'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'
import { errorToast } from './toasts'
import limits from '../api/limits.json'

type Greetings = Schemas['BotGreetings']
type Row = (typeof GREETINGS)[number]
const GREETINGS = ['follow', 'firstChat', 'returning', 'sub', 'bits', 'raid'] as const
const TIERS = ['small', 'mid', 'big'] as const
const TIER_KEYS = { small: 'small', mid: 'medium', big: 'large' } as const
const RETURNING = ['mark', 'say']
// The numbers ▶ and the check fill `{amount}` with.
const SAMPLE_BITS = { small: 50, mid: 300, big: 1500 } as const
const SAMPLE_RAIDERS = 8

const { t } = useI18n()
const toast = useToast()
const g = ref<Greetings>()
const loadFailed = ref('')
const lastField = ref('greet-follow')
// Only cheers and raids carry a number.
const usable = computed<BotVar[]>(() => (/^greet-(bits-|raid$)/.test(lastField.value) ? ['user', 'amount'] : ['user']))

const name = (row: string) => t(`bot.greetings.${row}.name`)
const key = (row: Row) => (row === 'firstChat' ? 'first_chat' : row)
/** The row's message and switch (bits has three messages, under the same switch). */
const message = (row: Exclude<Row, 'bits'>) => g.value![key(row) as Exclude<keyof Greetings, 'bits'>]
const switchOf = (row: Row) => g.value![key(row)]

async function load() {
  g.value = await api(client.GET('/api/admin/bot/greetings'))
}

/** The last save; each one waits for it, so they reach the Host in order. */
let saving = Promise.resolve()

/** Saves every greeting, after any save still running; a refusal says why and puts back what is saved. */
function save() {
  // Also after one that threw, or no later save would run.
  saving = saving.then(saveNow, saveNow)
  return saving
}

async function saveNow() {
  // A number field settles its value just after it says it was left.
  await nextTick()
  if (!g.value) return
  const sent = JSON.stringify(g.value)
  // Changed while it was saving, or while the saved ones were read again: that stays, and its own save follows. The rest
  // of a refused one shows what is saved, or that save would send the refused change again.
  const same = () => JSON.stringify(g.value) === sent
  try {
    const saved = await api(client.PUT('/api/admin/bot/greetings', { body: g.value }))
    if (same()) g.value = saved
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
    const now = await api(client.GET('/api/admin/bot/greetings')).catch(() => undefined)
    if (now) g.value = { ...now, ...changedSince(JSON.parse(sent) as Greetings, g.value) }
  }
}

load().catch((e: unknown) => (loadFailed.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
</script>

<style scoped>
.greetings {
  max-width: 56rem;
}

.bar {
  margin: 0;
  padding-block: 0.25rem 0.75rem;
  border-bottom: 1px solid var(--p-surface-800);
}

.greet {
  display: flex;
  align-items: flex-start;
  gap: 1rem;
}

.fields {
  display: grid;
  flex: 1;
  gap: 0.5rem;
}

.fields :deep(.p-inputtext) {
  width: 100%;
}

.tiers {
  display: grid;
  gap: 0.5rem;
}

.tier {
  display: grid;
  grid-template-columns: 6rem minmax(0, 1fr);
  align-items: center;
  gap: 0.5rem;
}

.days {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
