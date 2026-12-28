<template>
  <!-- 聊天機器人 › 自動感謝與歡迎: one message per event, each switched on its own; saved as it changes. -->
  <FullPage>
    <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="load" />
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
                  :label="t(`bot.greetings.bits.spoken.${tier}`)"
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
              :label="spoken(row)"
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
                size="small"
                :aria-label="t('bot.greetings.returning.how')"
                aria-describedby="greet-returning-hint"
                @update:model-value="(m: string) => { g!.returning.post = m === 'say'; save() }"
              />
              <label class="days">
                {{ t('bot.greetings.returning.after') }}
                <span class="unit-field">
                  <NumberBox
                    v-model="g.returning.days"
                    :min="1"
                    :max="limits.bot.returnDaysMax"
                    :max-fraction-digits="0"
                    :use-grouping="false"
                    :aria-label="t('bot.greetings.returning.daysLabel')"
                    @blur="save"
                  />
                  <span>{{ t('bot.greetings.returning.days') }}</span>
                </span>
              </label>
            </template>
          </div>
          <ToggleSwitch
            :model-value="switchOf(row).enabled"
            :aria-label="t('bot.greetings.enabled', { name: row === 'sub' ? spoken(row) : name(row) })"
            @update:model-value="(on: boolean) => { switchOf(row).enabled = on; save() }"
          />
        </div>
        <template v-if="row === 'returning'" #hint><span id="greet-returning-hint">{{ t('bot.greetings.returning.hint') }}</span></template>
      </FormRow>
    </FormPanel>
  </FullPage>
</template>

<script setup lang="ts">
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
import LoadFailed from './LoadFailed.vue'
import NumberBox from './NumberBox.vue'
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
// 訂閱、續訂 is just 訂閱 in its fields' names.
const spoken = (row: string) => (row === 'sub' ? t('bot.greetings.sub.short') : name(row))
const key = (row: Row) => (row === 'firstChat' ? 'first_chat' : row)
/** The row's message and switch (bits has three messages, under the same switch). */
const message = (row: Exclude<Row, 'bits'>) => g.value![key(row) as Exclude<keyof Greetings, 'bits'>]
const switchOf = (row: Row) => g.value![key(row)]

const reason = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

async function load() {
  try {
    g.value = await api(client.GET('/api/admin/bot/greetings'))
    loadFailed.value = ''
  } catch (e) {
    loadFailed.value = reason(e)
  }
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
    toast.add(errorToast(reason(e)))
    const now = await api(client.GET('/api/admin/bot/greetings')).catch(() => undefined)
    if (now) g.value = { ...now, ...changedSince(JSON.parse(sent) as Greetings, g.value) }
  }
}

void load()
</script>

<style scoped>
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

/* The days box keeps its own 5rem. */
.fields :deep(.p-inputtext:not(.p-inputnumber-input)) {
  width: 100%;
}

.fields > .p-selectbutton {
  justify-self: start;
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

/* The tier's name and its field together as wide as the other rows' fields, so every ▶ lines up. */
.tier :deep(.line .p-inputtext) {
  max-width: calc(20rem - 6.5rem);
}

.tier label {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.days {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* The returning row's note sits under its name, and the rows stack at 900px. */
/* The field spans both rows: the second takes the extra height, so the note stays under the name. */
.greetings :deep(.form-row.top) {
  grid-template-rows: auto 1fr;
}

.greetings :deep(.form-row.top .label) {
  grid-area: 1 / 1;
}

.greetings :deep(.form-row.top .field) {
  grid-area: 1 / 2 / span 2;
}

.greetings :deep(.form-row.top .hint) {
  grid-area: 2 / 1;
  align-self: start;
}

@media (max-width: 600px) {
  .tier {
    grid-template-columns: minmax(0, 1fr);
    gap: 0.25rem;
  }

  .tier :deep(.line .p-inputtext) {
    max-width: 20rem;
  }
}

/* Stacked, the switch sits beside its row's name, so the field has the whole line. `!important`: the component writes
   `position: relative` on the element. */
@media (max-width: 900px) {
  .fields {
    min-width: 0;
  }

  .greet > .p-toggleswitch {
    position: absolute !important;
    top: 0.5rem;
    right: 0;
  }

  .greetings :deep(.form-row.top) {
    position: relative;
    grid-template-columns: minmax(0, 1fr);
  }

  .greetings :deep(.form-row.top .label) {
    padding: 0 3.5rem 0 0;
  }

  .greetings :deep(.form-row.top .field) {
    grid-area: 3 / 1;
  }
}
</style>
