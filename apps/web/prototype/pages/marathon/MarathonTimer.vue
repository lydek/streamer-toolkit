<template>
  <FormPanel class="marathon-panel">
    <template #head>
      <div class="panel-header remaining">
        <span class="badge tint-primary" aria-hidden="true"><i class="pi pi-stopwatch"></i></span>
        <div class="title">
          <h2>{{ t('counter.marathon.heading') }}</h2>
          <!-- The page header already says what it does while it counts; another state says so here. -->
          <span v-if="status && stateKey !== 'counter.marathon.running'" class="state">{{ t(stateKey) }}</span>
        </div>
        <output class="clock">{{ status ? clockText(remaining) : t('app.loading') }}</output>
      </div>
    </template>

    <FormRow :label="t('counter.marathon.sub')" input-id="marathon-sub" end>
      <span class="unit-field">
        <span aria-hidden="true">＋</span>
        <InputNumber
          v-model="sub.value.value"
          input-id="marathon-sub"
          :min="0"
          :max="limits.marathon.minutesMax"
          :max-fraction-digits="0"
          :allow-empty="false"
          :use-grouping="false"
          :aria-label="t('counter.marathon.subMinutes')"
          :disabled="!status"
          @keydown.enter="sub.commit()"
          @blur="sub.commit()"
        />
        <span>{{ t('counter.marathon.minutesUnit') }}</span>
      </span>
    </FormRow>
    <FormRow :label="t('counter.marathon.bits')" input-id="marathon-bits" end>
      <span class="unit-field">
        <span aria-hidden="true">＋</span>
        <InputNumber
          v-model="bits.value.value"
          input-id="marathon-bits"
          :min="0"
          :max="limits.marathon.minutesMax"
          :max-fraction-digits="0"
          :allow-empty="false"
          :use-grouping="false"
          :aria-label="t('counter.marathon.bitsMinutes')"
          :disabled="!status"
          @keydown.enter="bits.commit()"
          @blur="bits.commit()"
        />
        <span>{{ t('counter.marathon.minutesUnit') }}</span>
      </span>
    </FormRow>
    <FormRow :label="t('counter.marathon.max')" input-id="marathon-hours" end>
      <span class="unit-field">
        <InputNumber
          v-model="hours.value.value"
          input-id="marathon-hours"
          :min="1"
          :max="limits.marathon.hoursMax"
          :max-fraction-digits="0"
          :allow-empty="false"
          :use-grouping="false"
          :aria-label="t('counter.marathon.maxHours')"
          :disabled="!status"
          @keydown.enter="hours.commit()"
          @blur="hours.commit()"
        />
        <span>{{ t('counter.marathon.hoursUnit') }}</span>
      </span>
    </FormRow>

    <template #foot>
      <Button
        :label="t(status?.paused ? 'counter.marathon.resume' : 'counter.marathon.pause')"
        :icon="status?.paused ? 'pi pi-play' : 'pi pi-pause'"
        severity="secondary"
        :disabled="!status"
        @click="pause(!status?.paused)"
      />
      <form class="add" @submit.prevent="add">
        <label for="marathon-add-minutes" class="sr-only">{{ t('counter.marathon.addMinutes') }}</label>
        <InputNumber
          v-model="addMinutes"
          input-id="marathon-add-minutes"
          :min="-limits.marathon.minutesMax"
          :max="limits.marathon.minutesMax"
          :max-fraction-digits="0"
          :use-grouping="false"
        />
        <span class="unit-text">{{ t('counter.marathon.minutesUnit') }}</span>
        <Button type="submit" :label="t('counter.marathon.add')" icon="pi pi-plus" severity="secondary" :disabled="!status || !addMinutes" />
      </form>
      <ObsStatusLink :label="t('counter.marathon.overlayName')" overlay="/overlay/marathon/" />
    </template>
  </FormPanel>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { remainingMs } from '../../../src/overlay/marathon/marathon'
import { type Schemas, api, client } from '../../../src/admin/api'
import { settingQueue, useDrawerSetting } from '../../../src/admin/drawer'
import FormPanel from '../../../src/admin/FormPanel.vue'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import { clockText } from '../../../src/clock'
import { useToast } from 'openvue/usetoast'
import { successToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'

const props = defineProps<{
  /** The latest `counter.marathon` event; `undefined` until the live connection has it. */
  event?: Schemas['MarathonEvent']
}>()
const emit = defineEmits<{ error: [unknown] }>()
const { t } = useI18n()

const status = computed(() => props.event?.payload)
const now = ref(Date.now())
const ticker = setInterval(() => (now.value = Date.now()), 500)
onBeforeUnmount(() => clearInterval(ticker))
const remaining = computed(() => (props.event ? remainingMs(props.event.payload, props.event.occurredAt, now.value) : 0))
const stateKey = computed(() => {
  const s = status.value
  if (s?.paused) return 'counter.marathon.paused'
  if (!s?.live) return 'counter.marathon.waiting'
  return s.running ? 'counter.marathon.running' : 'counter.marathon.done'
})

// The options as saved; PUT takes all three, so each save sends the others as they are now.
const subSaved = ref(0)
const bitsSaved = ref(0)
const hoursSaved = ref(24)
watch(
  status,
  (s) => {
    if (!s) return
    subSaved.value = s.subMinutes
    bitsSaved.value = s.bitsMinutes
    hoursSaved.value = s.maxHours
  },
  { immediate: true },
)
const saveOptions = (patch: Partial<Schemas['MarathonOptionsBody']>) =>
  api(
    client.PUT('/api/admin/counters/marathon/options', {
      body: { sub_minutes: subSaved.value, bits_minutes: bitsSaved.value, max_hours: hoursSaved.value, ...patch },
    }),
  )
const queue = settingQueue()
const sub = useDrawerSetting(subSaved, (v) => saveOptions({ sub_minutes: v }), queue)
const bits = useDrawerSetting(bitsSaved, (v) => saveOptions({ bits_minutes: v }), queue)
const hours = useDrawerSetting(hoursSaved, (v) => saveOptions({ max_hours: v }), queue)

async function pause(paused: boolean) {
  try {
    await api(client.POST('/api/admin/counters/marathon/pause', { body: { paused } }))
  } catch (e) {
    emit('error', e)
  }
}

const toast = useToast()
const addMinutes = ref<number | null>(10)
async function add() {
  if (!addMinutes.value) return
  try {
    const minutes = addMinutes.value
    await api(client.POST('/api/admin/counters/marathon/add', { body: { minutes } }))
    toast.add(successToast(t(minutes > 0 ? 'counter.marathon.added' : 'counter.marathon.removed', { n: Math.abs(minutes) })))
  } catch (e) {
    emit('error', e)
  }
}
</script>

<style scoped>
.marathon-panel {
  margin-top: 0.75rem;
}

.panel-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
  padding: 0.875rem 1rem;
  border-bottom: 1px solid var(--p-surface-800);
}

.badge {
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 6px;
  font-size: 1.0625rem;
}

.title h2 {
  margin: 0;
  font-size: 1.0625rem;
}

.state {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.clock {
  margin-left: auto;
  color: var(--p-primary-color);
  font-size: 1.75rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.add :deep(.p-inputnumber-input) {
  width: 4.5rem;
}

.add {
  flex-direction: row;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
  max-width: none;
}

.unit-text {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* Phones: a number sits under its label, as the old file. */
@media (max-width: 600px) {
  :deep(.form-row.end:has(.unit-field)) {
    grid-template-columns: minmax(0, 1fr);
  }

  :deep(.form-row.end:has(.unit-field) .field) {
    justify-self: start;
  }
}
</style>
