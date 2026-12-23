<template>
  <p v-if="!loaded">{{ t(loadFailed ? 'home.loadFailed' : 'app.loading') }}</p>
  <FormPanel v-else class="rules-panel">
    <FormRow :label="t('settings.checkin.command')" input-id="checkin-command">
      <div class="command">
        <span aria-hidden="true">!</span>
        <InputText
          id="checkin-command"
          v-model="command.value.value"
          autocomplete="off"
          @keydown.enter="commitCommand"
          @blur="commitCommand"
        />
      </div>
    </FormRow>
    <FormRow :label="t('commands.allowed.label')" label-id="checkin-allowed-label">
      <Select
        v-model="allowed.value.value"
        input-id="checkin-allowed"
        :options="allowedOptions"
        option-label="label"
        option-value="value"
        aria-labelledby="checkin-allowed-label"
        @update:model-value="allowed.commit()"
      />
    </FormRow>
    <FormRow :label="t('settings.checkin.reward')" label-id="checkin-reward-label">
      <Select
        v-model="reward.value.value"
        input-id="checkin-reward"
        :options="rewardOptions"
        :filter="rewardOptions.length > 15"
        option-label="label"
        option-value="value"
        aria-labelledby="checkin-reward-label"
        :pt="{ label: { 'aria-describedby': rewardError ? 'checkin-reward-error' : undefined } }"
        @update:model-value="reward.commit()"
      />
      <template v-if="rewardError" #hint>
        <span id="checkin-reward-error">{{ rewardError }}</span>
      </template>
    </FormRow>
    <FormRow :label="t('settings.checkin.cardSlots')" input-id="checkin-slots">
      <InputText
        id="checkin-slots"
        v-model="slots.value.value"
        inputmode="numeric"
        autocomplete="off"
        @keydown.enter="slots.commit()"
        @blur="slots.commit()"
      />
    </FormRow>
    <slot name="sounds" />
    <details class="more">
      <summary>{{ t('settings.checkin.advanced') }}</summary>
      <FormRow :label="t('settings.checkin.timeZone')" label-id="checkin-zone-label">
        <Select
          v-model="zone.value.value"
          input-id="checkin-zone"
          :options="zones"
          filter
          aria-labelledby="checkin-zone-label"
          @update:model-value="zone.commit()"
        />
      </FormRow>
      <FormRow :label="t('settings.checkin.resetHour')" label-id="checkin-hour-label">
        <Select
          v-model="hour.value.value"
          input-id="checkin-hour"
          :options="hours"
          option-label="label"
          option-value="value"
          aria-labelledby="checkin-hour-label"
          @update:model-value="hour.commit()"
        />
      </FormRow>
    </details>
  </FormPanel>
</template>

<script setup lang="ts">
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import { useDrawerSetting } from '../../../src/admin/drawer'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import limits from '../../../src/api/limits.json'

// Applied at once like the other settings; PUT takes all four values, so saves run one at a time from the last
// saved settings and two fields committed in a row never undo each other.
const { t } = useI18n()
const emit = defineEmits<{ error: [unknown] }>()

const loaded = ref(false)
const loadFailed = ref(false)
let saved: Schemas['CheckinSettingsBody'] = {
  command: '',
  allowed: 'everyone',
  time_zone: '',
  reset_hour: 0,
  card_slots: 0,
  reward_id: null,
}
let queue: Promise<unknown> = Promise.resolve()
function put(patch: Partial<Schemas['CheckinSettingsBody']>) {
  const run = queue.then(async () => {
    saved = await api(client.PUT('/api/admin/checkin/settings', { body: { ...saved, ...patch } }))
  })
  queue = run.catch(() => {})
  return run
}

const commandSaved = ref('')
const command = useDrawerSetting(commandSaved, (v) => put({ command: v }))
// The "!" is shown in front of the field, so a typed one is dropped (the Host drops it too).
function commitCommand() {
  command.value.value = command.value.value.trim().replace(/^!/, '')
  void command.commit()
}
const allowedSaved = ref<Schemas['Allowed']>('everyone')
const allowed = useDrawerSetting(allowedSaved, (v) => put({ allowed: v }))
const allowedOptions = computed(() =>
  (['everyone', 'subscriber', 'vip', 'moderator'] as const).map((value) => ({ value, label: t(`commands.allowed.${value}`) })),
)
// NONE = no reward (chat only); the Host takes null for it. Not '': OpenVue's Select shows '' as nothing picked.
const NONE = 'none'
const rewardSaved = ref(NONE)
const reward = useDrawerSetting(rewardSaved, (v) => put({ reward_id: v === NONE ? null : v }))
const rewards = ref<Schemas['Reward'][]>([])
const rewardError = ref('')
// The saved reward stays listed (by its ID) when Twitch cannot list the channel's rewards or it was deleted.
const rewardOptions = computed(() => {
  const options = [
    { value: NONE, label: t('settings.checkin.noReward') },
    ...rewards.value.map((r) => ({ value: r.id, label: r.title })),
  ]
  if (rewardSaved.value !== NONE && !rewards.value.some((r) => r.id === rewardSaved.value)) {
    options.push({ value: rewardSaved.value, label: rewardSaved.value })
  }
  return options
})
const zoneSaved = ref('')
const zone = useDrawerSetting(zoneSaved, (v) => put({ time_zone: v }))
const hourSaved = ref(0)
const hour = useDrawerSetting(hourSaved, (v) => put({ reset_hour: v }))
// Kept as text, the way the field holds it.
const slotsSaved = ref('')
const slots = useDrawerSetting(slotsSaved, (text) => {
  const n = Number(text)
  return Number.isInteger(n) && n >= 1 && n <= limits.checkin.cardSlotsMax
    ? put({ card_slots: n })
    : Promise.reject(new ApiError('checkin.invalid_settings'))
})

// What the page's preview shows, as typed: not only what was saved.
defineExpose({
  preview: computed(() => ({
    loaded: loaded.value,
    command: command.value.value.trim().replace(/^!/, ''),
    allowed: allowed.value.value,
    // One whose title is not known is left out, not shown by its ID.
    reward: rewards.value.find((r) => r.id === reward.value.value)?.title ?? null,
    slots: Number(slots.value.value),
  })),
})

const hours = Array.from({ length: 24 }, (_, h) => ({ value: h, label: `${String(h).padStart(2, '0')}:00` }))
// The browser's IANA list; the saved zone stays selectable even if this engine does not list it.
const zones = computed(() => {
  const list = Intl.supportedValuesOf('timeZone')
  return zoneSaved.value && !list.includes(zoneSaved.value) ? [zoneSaved.value, ...list] : list
})

onMounted(async () => {
  try {
    saved = await api(client.GET('/api/admin/checkin/settings'))
    commandSaved.value = saved.command
    allowedSaved.value = saved.allowed
    zoneSaved.value = saved.time_zone
    hourSaved.value = saved.reset_hour
    slotsSaved.value = String(saved.card_slots)
    rewardSaved.value = saved.reward_id ?? NONE
    loaded.value = true
  } catch (e) {
    loadFailed.value = true
    emit('error', e)
    return
  }
  try {
    rewards.value = await api(client.GET('/api/admin/checkin/rewards'))
  } catch (e) {
    rewardError.value = e instanceof ApiError ? errorMessage(e.code) : String(e)
  }
})
</script>

<style scoped>
.rules-panel {
  margin-top: 0.75rem;
}

/* The old file's boxed "!" joined to the field, and sound menus as wide as the other fields. */
.command {
  display: flex;
  max-width: min(20rem, 100%);
}

.command > span {
  display: flex;
  align-items: center;
  padding: 0 0.75rem;
  border: 1px solid var(--p-inputtext-border-color);
  border-right: 0;
  border-radius: var(--p-inputtext-border-radius) 0 0 var(--p-inputtext-border-radius);
  color: var(--p-text-muted-color);
}

.command :deep(.p-inputtext) {
  flex: 1;
  min-width: 0;
  border-radius: 0 var(--p-inputtext-border-radius) var(--p-inputtext-border-radius) 0;
}

.rules-panel :deep(.field .row > .p-select) {
  flex: 1;
}

/* Every box ends where the menus do: 20rem, as the other settings cards. */
.rules-panel :deep(.field .row) {
  max-width: min(20rem, 100%);
}

.more {
  padding: 0.625rem 0;
  border-top: 1px solid var(--p-surface-800);
}

.more summary {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  cursor: pointer;
}

/* The old file's rows stack by the window's width. */
@media (max-width: 900px) {
  :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
