<template>
  <!-- Back-fills one viewer's check-ins: the days that have one are ringed, the others are picked and registered at once.
       The picker keeps Esc to itself while a day has the focus. -->
  <AppDialog ref="dialog" class="sheet backfill" aria-labelledby="backfill-title" @close="viewer = undefined">
    <div v-if="viewer" @keydown.esc.capture="dialog?.close()">
      <h2 id="backfill-title">{{ t('checkin.backfill.for', { name: viewer.user_name }) }}</h2>
      <DatePicker
        v-if="days"
        ref="picker"
        :model-value="picked"
        inline
        append-to="self"
        selection-mode="multiple"
        :min-date="firstDay"
        :max-date="lastDay"
        :disabled-dates="[...days].map(noon)"
        @update:model-value="pick"
      >
        <template #date="{ date: d }">
          <span :class="{ checked: isChecked(d) }" :title="isChecked(d) ? t('checkin.backfill.checked') : undefined">{{ d.day }}</span>
        </template>
      </DatePicker>
      <LoadFailed v-else-if="failed" :message="failed" @retry="load" />
      <p v-else>{{ t('app.loading') }}</p>
      <div class="sheet-actions">
        <Button :label="t('checkin.deduct.cancel')" text @click="dialog?.close()" />
        <Button
          :label="picked.length ? t('checkin.backfill.register', { n: picked.length }) : t('checkin.backfill.pick')"
          icon="pi pi-check"
          :disabled="busy || !picked.length"
          @click="register"
        />
      </div>
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import DatePicker from 'openvue/datepicker'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatList } from '../format'
import { errorMessage } from '../i18n'
import limits from '../api/limits.json'
import AppDialog from './AppDialog.vue'
import LoadFailed from './LoadFailed.vue'
import { ApiError, type Schemas, api, client } from './api'
import { localDate } from './checkins'
import { latestOnly } from './latest'
import { keepFocusWhile } from './page'
import { TOAST_MS, errorToast, infoToast, successToast } from './toasts'

/** `today`: the business day in force, the last one that can be picked. */
const props = defineProps<{ today: string }>()
const emit = defineEmits<{ saved: [] }>()

const { t } = useI18n()
const toast = useToast()
const dialog = useTemplateRef<InstanceType<typeof AppDialog>>('dialog')
const picker = useTemplateRef<{ currentMonth: number; currentYear: number }>('picker')
const viewer = shallowRef<Schemas['CheckinViewer']>()
/** The business days with a check-in; unknown until read. */
const days = shallowRef<Set<string>>()
const failed = ref('')
const picked = ref<Date[]>([])
const busy = ref(false)
keepFocusWhile(() => busy.value)

// Noon, so no change of clocks moves a day.
const noon = (day: string) => new Date(`${day}T12:00:00`)
// The same objects from one drawing to the next: the picker leaves the month on screen whenever it is given new ones.
const firstDay = noon(limits.checkin.firstDay)
const lastDay = computed(() => noon(props.today))
const isChecked = (d: { day: number; month: number; year: number }) => !!days.value?.has(localDate(new Date(d.year, d.month, d.day)))

const read = latestOnly(
  () => api(client.GET('/api/admin/checkin/viewers/{id}/check-ins', { params: { path: { id: viewer.value!.id } } })),
  (result) => {
    days.value = new Set(result.days)
    // One recorded meanwhile (in chat, on another page) can no longer be picked.
    if (picked.value.some((d) => days.value!.has(localDate(d)))) picked.value = picked.value.filter((d) => !days.value!.has(localDate(d)))
  },
  (e) => (failed.value = e instanceof ApiError ? errorMessage(e.code) : t('checkin.page.loadFailed')),
)
function load() {
  failed.value = ''
  return read()
}

function open(v: Schemas['CheckinViewer']) {
  viewer.value = v
  days.value = undefined
  picked.value = []
  dialog.value?.open()
  void load()
}
/** Check-ins changed: the days again, while it is open. */
const refresh = () => void (viewer.value && load())

// Whenever the days picked or the last day change, the picker goes to another month: back to the month on screen.
// shortcut: writes the DatePicker's own state (OpenVue 1.x has no prop for the month), try this calendar after each upgrade.
watch([picked, lastDay], async () => {
  const el = picker.value
  if (!el) return
  const { currentMonth, currentYear } = el
  await nextTick()
  Object.assign(el, { currentMonth, currentYear })
})

// Multiple selection only ever gives an array; the picker's type covers its other modes too.
const pick = (v: unknown) => (picked.value = Array.isArray(v) ? v.filter((d): d is Date => d instanceof Date) : [])

async function register() {
  const v = viewer.value
  if (!v || busy.value) return
  busy.value = true
  // The calendar can be closed and opened for another viewer meanwhile.
  const same = dialog.value!.session()
  const dates = picked.value.map((d) => localDate(d)).sort()
  try {
    const { added } = await api(client.POST('/api/admin/checkin/viewers/{id}/check-ins', { params: { path: { id: v.id } }, body: { dates } }))
    toast.add(
      added
        ? successToast(t('checkin.backfill.done', { name: v.user_name, n: added }))
        : { ...infoToast(t('checkin.page.already', { name: v.user_name, date: formatList(dates) })), life: TOAST_MS.notice },
    )
    if (same()) dialog.value?.close()
    emit('saved')
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  } finally {
    busy.value = false
  }
}

defineExpose({ open, refresh })
</script>

<style scoped>
/* The seven columns share the dialog's width, so large text on a phone does not push it out. */
.backfill {
  max-width: 24rem;
}

.backfill :deep(.p-datepicker),
.backfill :deep(.p-datepicker-day-view) {
  width: 100%;
}

.backfill :deep(.p-datepicker-day-view) {
  table-layout: fixed;
}

.backfill :deep(:is(.p-datepicker-day-cell, .p-datepicker-weekday-cell)) {
  padding-inline: 1px;
}

.backfill :deep(.p-datepicker-day) {
  width: min(100%, 2.25rem);
  height: auto;
  aspect-ratio: 1;
  margin-inline: auto;
  padding: 0;
  line-height: 1;
}

.backfill :deep(.p-datepicker-title button) {
  white-space: nowrap;
}

/* A day already recorded: not pickable, and ringed so it reads as done, not as out of range. */
.backfill .checked {
  display: inline-grid;
  place-items: center;
  width: 100%;
  height: 100%;
  border: 2px solid var(--p-primary-color);
  border-radius: 50%;
  color: var(--p-text-color);
}
</style>
