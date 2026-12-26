<template>
  <FullPage tile="checkin" overlay="checkin" :status="counts || undefined">
    <!-- Narrow: 隱藏畫面卡片 stays, the other two go in the ⋮ menu, so the header keeps to one line. -->
    <template #actions>
      <Button :label="t('checkin.push.hide')" icon="pi pi-eye-slash" severity="secondary" @click="hideCard" />
      <Button class="wide-only" :label="t('checkin.deduct.log')" icon="pi pi-history" severity="secondary" @click="historyEl?.open()" />
      <Button class="wide-only" :label="t('checkin.import.heading')" icon="pi pi-upload" severity="secondary" @click="openImport" />
      <Button
        ref="moreButton"
        class="narrow-only"
        icon="pi pi-ellipsis-v"
        text
        rounded
        :aria-label="t('checkin.page.more')"
        aria-haspopup="true"
        aria-controls="checkin-more"
        @click="moreMenu?.toggle($event)"
      />
      <Menu id="checkin-more" ref="moreMenu" :model="moreItems" popup />
    </template>
    <p v-if="page?.failed_writes" role="alert" class="banner error page">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>{{ t('checkin.page.writeFailed', { n: page.failed_writes }) }}</span>
    </p>
    <!-- Always in the DOM, so screen readers announce changes to the counts the header shows. -->
    <p role="status" class="counts">{{ counts }}</p>
    <ListBar>
    <form class="filters" :aria-label="t('checkin.page.filters')" @submit.prevent="apply">
      <div class="field grow">
        <label for="cf-search">{{ t('checkin.page.search') }}</label>
        <InputText id="cf-search" v-model="search" :placeholder="t('checkin.page.searchHint')" autocomplete="off" />
      </div>
      <div class="buttons">
        <Button type="submit" :label="t('checkin.page.apply')" icon="pi pi-search" />
      </div>
    </form>
    <TablePager v-if="page" :page="pageIndex" :size="size" :total="page.total" :sort="sort" :columns="sortColumns" @page="turn" @size="resize" @sort="resort" />
    </ListBar>
    <LoadFailed v-if="failed" :message="failed" :retryable="!rejected" @retry="load" />
    <p v-else-if="!page">{{ t('app.loading') }}</p>
    <p v-else-if="!shown.length">{{ applied ? t('redemption.noMatch') : t('checkin.page.empty') }}</p>
    <SkipList v-else :rows="shown.length">
    <div class="tbl-wrap card">
    <table class="fixed-cols table viewers">
      <thead>
        <tr>
          <SortTh column="viewer" :sort="sort" @sort="resort">{{ t('checkin.page.cols.viewer') }}</SortTh>
          <SortTh column="total" first="desc" class="num" :sort="sort" @sort="resort">{{ t('checkin.page.cols.total') }}</SortTh>
          <SortTh column="available" first="desc" class="num" :sort="sort" @sort="resort">{{ t('checkin.page.cols.available') }}</SortTh>
          <th scope="col">{{ t('checkin.page.cols.card') }}</th>
          <SortTh column="last" first="desc" :sort="sort" @sort="resort">{{ t('checkin.page.cols.last') }}</SortTh>
          <th scope="col"><span class="sr-only">{{ t('checkin.page.cols.actions') }}</span></th>
        </tr>
      </thead>
      <tbody v-on="on">
      <tr v-for="v in shown" :key="v.id">
        <th scope="row" class="who" :data-label="t('checkin.page.cols.viewer')">
          <span class="viewer">
            <ViewerAvatar class="avatar" :name="v.user_name" />
            <span class="name">
              {{ v.user_name }} <span v-if="v.user_name.toLowerCase() !== v.user_login.toLowerCase()" class="login">{{ v.user_login }}</span>
            </span>
          </span>
        </th>
        <td class="num" :data-label="t('checkin.page.cols.total')">{{ t('checkin.page.times', { n: v.total }) }}</td>
        <td class="num" :data-label="t('checkin.page.cols.available')">{{ v.available }}</td>
        <td class="stamps" :data-label="t('checkin.page.cols.card')">
          <!-- The card from the lifetime count (docs/modules/checkin.md): dots up to 20 slots, a bar above. -->
          <span class="card-progress">
            <span v-if="v.card_slots <= DOT_LIMIT" class="dots" :style="{ '--per-row': Math.min(v.card_slots, 10) }" aria-hidden="true">
              <i v-for="n in v.card_slots" :key="n" :class="{ on: n <= v.stamps }"></i>
            </span>
            <span v-else class="bar" aria-hidden="true"><i :style="{ width: `${(v.stamps / v.card_slots) * 100}%` }"></i></span>
            {{ v.stamps }}/{{ v.card_slots }}
          </span>
        </td>
        <td :data-label="t('checkin.page.cols.last')">{{ v.last_check_in ? lastDay(v.last_check_in) : t('checkin.page.never') }}</td>
        <td class="end">
        <Button
          icon="pi pi-desktop"
          size="small"
          text
          :title="t('checkin.push.show')"
          :aria-label="t('checkin.push.showFor', { name: v.user_name })"
          @click="pushCard(v)"
        />
        <Button
          icon="pi pi-minus-circle"
          size="small"
          text
          :disabled="!v.available"
          :title="t('checkin.deduct.open')"
          :aria-label="t('checkin.deduct.for', { name: v.user_name })"
          @click="openDeduct(v)"
        />
        <Button
          icon="pi pi-calendar-plus"
          size="small"
          text
          :title="t('checkin.backfill.open')"
          :aria-label="t('checkin.backfill.for', { name: v.user_name })"
          aria-haspopup="dialog"
          @click="openCalendar(v)"
        />
        </td>
      </tr>
      </tbody>
    </table>
    </div>
    </SkipList>
    <!-- One calendar for every row: the viewer's days marked, past days picked to register at once. The picker keeps Esc
         to itself while a day has the focus. -->
    <AppDialog ref="calendar" class="sheet backfill" aria-labelledby="backfill-title" @close="calViewer = undefined">
      <div v-if="calViewer" @keydown.esc.capture="calendar?.close()">
        <h2 id="backfill-title">{{ t('checkin.backfill.for', { name: calViewer.user_name }) }}</h2>
        <DatePicker ref="picker" :model-value="picked" inline selection-mode="multiple" :max-date="maxDay" :disabled-dates="checkedDates" @update:model-value="pick">
          <template #date="{ date: d }">
            <span :class="{ checked: isChecked(d) }" :title="isChecked(d) ? t('checkin.backfill.checked') : undefined">{{ d.day }}</span>
          </template>
        </DatePicker>
        <div class="sheet-actions">
          <Button :label="t('checkin.deduct.cancel')" text @click="calendar?.close()" />
          <Button
            :label="picked.length ? t('checkin.backfill.register', { n: picked.length }) : t('checkin.backfill.pick')"
            icon="pi pi-check"
            :disabled="busy || !picked.length"
            @click="registerPicked"
          />
        </div>
      </div>
    </AppDialog>

    <!-- 異動紀錄 opens from the page's header; closing it returns focus to that button (the browser's dialog). -->
    <AppDialog ref="historyEl" class="sheet history" aria-labelledby="deductions-heading">
      <CheckinDeductions ref="log" />
      <div class="sheet-actions">
        <Button :label="t('checkin.import.close')" text autofocus @click="historyEl?.close()" />
      </div>
    </AppDialog>
    <!-- 扣印章: empty each time it opens; Esc or 取消 sends nothing. -->
    <AppDialog ref="deductEl" class="sheet deduct" aria-labelledby="deduct-title" @close="deducting = undefined">
      <form v-if="deducting" class="stack" @submit.prevent="deduct(deducting)">
        <h2 id="deduct-title">{{ t('checkin.deduct.for', { name: deducting.user_name }) }}</h2>
        <p>{{ t('checkin.deduct.available', { n: deducting.available }) }}</p>
        <label for="deduct-amount">{{ t('checkin.deduct.amount') }}</label>
        <InputNumber
          v-model="amount"
          input-id="deduct-amount"
          :min="1"
          :max="deducting.available"
          :max-fraction-digits="0"
          :allow-empty="false"
          :use-grouping="false"
        />
        <label for="deduct-reason">{{ t('checkin.deduct.reason') }}</label>
        <InputText id="deduct-reason" v-model="reason" :maxlength="limits.checkin.deductReasonMax" autocomplete="off" />
        <div class="buttons sheet-actions">
          <Button :label="t('checkin.deduct.cancel')" text @click="deductEl?.close()" />
          <Button type="submit" :label="t('checkin.deduct.confirm')" :disabled="busy || !deducting.available" />
        </div>
      </form>
    </AppDialog>

    <!-- A fresh import each time it opens; Esc or 關閉 cancels it. -->
    <AppDialog ref="importEl" class="sheet import" aria-labelledby="checkin-import" @close="importing = false">
      <CheckinImport v-if="importing" :on-imported="imported" />
      <div class="sheet-actions">
        <Button :label="t('checkin.import.close')" text @click="importEl?.close()" />
      </div>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import DatePicker from 'openvue/datepicker'
import Menu from 'openvue/menu'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import ListBar from '../../../src/admin/ListBar.vue'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import CheckinDeductions from '../../../src/admin/CheckinDeductions.vue'
import CheckinImport from '../../../src/admin/CheckinImport.vue'
import { type CheckinSort, DEFAULT_SORT, SORT_COLUMNS, businessDay, changesCheckins, localDate, viewerQuery } from '../../../src/admin/checkins'
import { keepFocusWhile } from '../../../src/admin/page'
import SortTh from '../../../src/admin/SortTh.vue'
import SkipList from '../../../src/admin/SkipList.vue'
import { DEFAULT_PAGE_SIZE, sortQuery } from '../../../src/admin/tableSort'
import TablePager from '../../../src/admin/TablePager.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'
import { TOAST_MS, errorToast, infoToast, successToast } from '../../../src/admin/toasts'
import { useLiveEvents } from '../../../src/admin/liveState'
import { useSteadyRows } from '../../../src/admin/steadyRows'
import { WS_RETRY_MS } from '../../../src/overlay/socket'
import limits from '../../../src/api/limits.json'
import { daysOf, iso } from './days'

const { t } = useI18n()
const toast = useToast()

const importEl = ref<InstanceType<typeof AppDialog>>()
const importing = ref(false)
function openImport() {
  importing.value = true
  importEl.value?.open()
}
/** `shown`: its dialog is still open; one opened since is another import. */
function imported(shown: boolean) {
  if (shown) importEl.value?.close()
  void load()
}

const search = ref('')
/** The search of the list shown; the form applies on submit. */
const applied = ref('')
const today = ref(localDate())
const pageIndex = ref(0)
const size = ref(DEFAULT_PAGE_SIZE)
const sort = shallowRef(DEFAULT_SORT)
const sortColumns = computed(() => SORT_COLUMNS.map((c) => ({ ...c, label: t(`checkin.page.cols.${c.value}`) })))
const page = shallowRef<Schemas['CheckinViewerPage']>()
/** What `page` answers. */
const view = ref('')
// A check-in reorders the viewers: that waits while the list is in use, so a press never reaches another one.
const { rows: shown, on } = useSteadyRows(() => page.value?.items ?? [], (v) => v.id, { view: () => view.value })
const failed = ref('')
// A filter the Host refused is answered the same again: the streamer changes it instead.
const rejected = ref(false)
const busy = ref(false)
keepFocusWhile(() => busy.value)
// The viewer whose deduction form is open.
const deductEl = ref<InstanceType<typeof AppDialog>>()
const deducting = ref<Schemas['CheckinViewer']>()
const amount = ref(1)
const reason = ref('')
const log = ref<InstanceType<typeof CheckinDeductions>>()
const historyEl = ref<InstanceType<typeof AppDialog>>()
const moreMenu = ref<InstanceType<typeof Menu>>()
const moreButton = useTemplateRef<{ $el: HTMLElement }>('moreButton')
/** Focus ⋮ first: the dialog gives focus back to what had it, and a clicked menu item is gone by then. */
const fromMore = (open: () => void) => () => {
  moreButton.value?.$el.focus()
  open()
}
const moreItems = computed(() => [
  { label: t('checkin.deduct.log'), icon: 'pi pi-history', command: fromMore(() => historyEl.value?.open()) },
  { label: t('checkin.import.heading'), icon: 'pi pi-upload', command: fromMore(openImport) },
])
/** Up to this many slots the card shows a dot each; more show a bar (docs/modules/checkin.md allows 1–100). */
const DOT_LIMIT = 20


// Today's check-ins as the Host counts them (simulated ones left out); unknown until read, or while the read fails.
const todayCount = ref<number>()
let todayRequest = 0
async function loadToday() {
  const mine = ++todayRequest
  const count = await api(client.GET('/api/admin/checkin/today')).then((today) => today.count, () => undefined)
  if (mine === todayRequest) todayCount.value = count
}
const counts = computed(() => {
  if (!page.value) return ''
  // A search narrows the list, not "today": its count says so.
  const viewers = t(applied.value ? 'checkin.page.matched' : 'checkin.page.total', { n: page.value.total })
  return todayCount.value === undefined ? viewers : `${viewers} · ${t('checkin.page.todayCount', { n: todayCount.value })}`
})

let request = 0
/** Whether this answer was the one shown (a newer request or a failure leaves the page as it is). */
async function load() {
  void loadToday()
  const mine = ++request
  try {
    const result = await api(
      client.GET('/api/admin/checkin/viewers', { params: { query: { ...viewerQuery(applied.value, pageIndex.value, size.value), ...sortQuery(sort.value, DEFAULT_SORT) } } }),
    )
    // A slower earlier answer never replaces a newer one.
    if (mine !== request) return false
    page.value = result
    // The newest read's answer, so the query as it is now.
    view.value = JSON.stringify([applied.value, pageIndex.value, size.value, sort.value])
    failed.value = ''
    rejected.value = false
    return true
  } catch (e) {
    if (mine !== request) return false
    rejected.value = e instanceof ApiError && e.code === 'checkin.invalid_query'
    failed.value = e instanceof ApiError ? errorMessage(e.code) : t('checkin.page.loadFailed')
    return false
  }
}

function apply() {
  applied.value = search.value.trim()
  pageIndex.value = 0
  void load()
}

function turn(to: number) {
  pageIndex.value = to
  void load()
}

function resort(to: CheckinSort) {
  sort.value = to
  void turn(0)
}

function resize(to: number) {
  size.value = to
  void turn(0)
}

/** The check-in time zone and reset hour, so "today" is the business day; the local date until they are read. */
const zone = ref<{ time_zone: string; reset_hour: number }>()
function currentDay() {
  if (!zone.value) return localDate()
  try {
    return businessDay(zone.value.time_zone, zone.value.reset_hour)
  } catch {
    // A zone this browser does not know: the Host still judges the day.
    return localDate()
  }
}

/** The page may stay open past the day's end: a date left on today moves on with it. */
function refreshToday() {
  const now = currentDay()
  if (now === today.value) return
  today.value = now
  void loadToday()
}

const lastDay = (day: string) => (day === today.value ? t('checkin.page.today') : day.slice(5).replace('-', '/'))

// The back-fill calendar: one viewer at a time, the days already recorded marked and not pickable.
const calendar = useTemplateRef<InstanceType<typeof AppDialog>>('calendar')
const picker = useTemplateRef<{ currentMonth: number; currentYear: number }>('picker')
const calViewer = shallowRef<Schemas['CheckinViewer']>()
const picked = ref<Date[]>([])
const maxDay = computed(() => new Date(`${today.value}T23:59:59`))
const checkedDates = computed(() => (calViewer.value ? [...daysOf(calViewer.value)].map((d) => new Date(`${d}T12:00:00`)) : []))
const isChecked = (d: { day: number; month: number; year: number }) =>
  !!calViewer.value && daysOf(calViewer.value).has(iso(new Date(d.year, d.month, d.day)))

function openCalendar(v: Schemas['CheckinViewer']) {
  refreshToday()
  calViewer.value = v
  picked.value = []
  calendar.value?.open()
}

// Whenever the days change, the picker goes to the month of the first one: back to the month on screen.
// shortcut: writes the DatePicker's own state (OpenVue 1.x has no prop for the month); try this calendar after each upgrade.
watch(picked, async () => {
  const el = picker.value
  if (!el) return
  const { currentMonth, currentYear } = el
  await nextTick()
  Object.assign(el, { currentMonth, currentYear })
})

// Multiple selection only ever gives an array; the picker's type covers its other modes too.
const pick = (v: unknown) => (picked.value = Array.isArray(v) ? v.filter((d): d is Date => d instanceof Date) : [])

async function registerPicked() {
  const v = calViewer.value
  if (!v) return
  busy.value = true
  // The calendar can be closed and opened for another viewer meanwhile.
  const same = calendar.value!.session()
  const days = picked.value.map(iso).sort()
  let added = 0
  try {
    // One request a day, as the Host takes them; today goes without a date, as the chat command does.
    for (const day of days) {
      // The day may have turned over since it was picked: it is then a past one, sent with its date.
      refreshToday()
      const { result } = await api(
        client.POST('/api/admin/checkin/viewers/{id}/check-ins', {
          params: { path: { id: v.id } },
          body: { date: day === today.value ? null : day },
        }),
      )
      if (result === 'checked_in') added++
      // Saved: a retry after a later day fails sends only the rest.
      if (same()) picked.value = picked.value.filter((d) => iso(d) !== day)
    }
    toast.add(
      added
        ? successToast(t('checkin.backfill.done', { name: v.user_name, n: added }))
        : { ...infoToast(t('checkin.page.already', { name: v.user_name, date: days.join('、') })), life: TOAST_MS.notice },
    )
    if (same()) calendar.value?.close()
  } catch (e) {
    const reason = e instanceof ApiError ? errorMessage(e.code) : String(e)
    toast.add(errorToast(added ? t('checkin.backfill.partial', { n: added, reason }) : reason))
  } finally {
    busy.value = false
    await load()
  }
}

async function pushCard(v: Schemas['CheckinViewer']) {
  try {
    await api(client.POST('/api/admin/checkin/viewers/{id}/card', { params: { path: { id: v.id } } }))
    toast.add(successToast(t('checkin.push.queued', { name: v.user_name })))
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}

async function hideCard() {
  try {
    await api(client.POST('/api/admin/checkin/card/hide'))
    toast.add(infoToast(t('checkin.push.hidden')))
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}

function openDeduct(v: Schemas['CheckinViewer']) {
  deducting.value = v
  amount.value = 1
  reason.value = ''
  deductEl.value?.open()
}

async function deduct(v: Schemas['CheckinViewer']) {
  busy.value = true
  const n = amount.value
  // The form can be closed and opened for another viewer meanwhile.
  const same = deductEl.value!.session()
  try {
    const { available } = await api(
      client.POST('/api/admin/checkin/viewers/{id}/deductions', {
        params: { path: { id: v.id } },
        body: { amount: n, reason: reason.value },
      }),
    )
    if (same()) deductEl.value?.close()
    toast.add(successToast(t('checkin.deduct.done', { name: v.user_name, n, left: available })))
    await Promise.all([load(), log.value?.load()])
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
    // Another deduction may have spent them meanwhile: the open form takes the numbers as they are now.
    await load()
    const fresh = page.value?.items.find((x) => x.id === v.id)
    if (fresh && same()) {
      deducting.value = fresh
      amount.value = Math.max(1, Math.min(amount.value, fresh.available))
    }
  } finally {
    busy.value = false
  }
}

// Loaded right away, and again on every check-in and reconnect.
void load()
// The date picker's cap is the business day from the start, not only once a button is pressed.
api(client.GET('/api/admin/checkin/settings'))
  .then((s) => {
    zone.value = s
    refreshToday()
  })
  .catch(() => {})
window.addEventListener('focus', refreshToday)
document.addEventListener('visibilitychange', refreshToday)
onBeforeUnmount(() => {
  window.removeEventListener('focus', refreshToday)
  document.removeEventListener('visibilitychange', refreshToday)
})
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (changesCheckins(msg)) void load()
})
</script>

<style scoped>
.narrow-only {
  display: none;
}

/* The header's line shows the counts, so here they are only read out; a short window drops that line (FullPage.vue),
   and they show here again. */
@media (min-height: 760.02px) {
  .counts {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
}

@media (max-width: 600px) {
  .wide-only {
    display: none;
  }

  .narrow-only {
    display: inline-flex;
  }
}

.field :deep(.p-inputtext) {
  min-width: 10rem;
  max-width: 100%;
}

/* Stacked below the search box, as the old file. */
@container view (max-width: 45rem) {
  form.filters {
    flex-direction: column;
    align-items: stretch;
  }

  form.filters .grow {
    flex: none;
    max-width: none;
  }

  form.filters :deep(.p-inputtext) {
    width: 100%;
  }

  form.filters .buttons :deep(.p-button) {
    align-self: flex-start;
  }
}

/* A card holding the table, as the prototype; a table too wide for it scrolls sideways (style.css). */
.card {
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.viewers {
  width: 100%;
  border-collapse: collapse;
}

.viewers th,
.viewers td {
  padding: 0.5rem 0.75rem;
  border-bottom: 1px solid var(--p-content-border-color);
  text-align: start;
  white-space: nowrap;
}

.viewers thead th {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: 600;
}

.viewers tbody tr:last-child > * {
  border-bottom: 0;
}

.viewers .num {
  text-align: end;
  font-variant-numeric: tabular-nums;
}

.viewers .end {
  text-align: end;
}

/* Names wrap so the table is never wider than its card: a wider one scrolls sideways and its pinned column names are
   lost. A mid-width page also wraps the row's buttons. */
@container view not (max-width: 45rem) {
  .viewers .who,
  .viewers .who * {
    white-space: normal;
  }

  .viewers .name {
    min-width: 5rem;
  }

  .viewers thead th {
    white-space: normal;
  }
}

@container view (45rem < width <= 72rem) {
  .tbl-wrap > .viewers thead th,
  .tbl-wrap > .viewers tbody > tr > * {
    padding-inline: 0.5rem;
  }

  .viewers td.end {
    width: 8.5rem;
    /* Over style.css's one-line actions column. */
    white-space: normal !important;
  }
}

.who {
  font-weight: 400;
}

.viewer {
  display: flex;
  align-items: center;
  gap: 0.625rem;
}

.avatar {
  --avatar-size: 2rem;
}

.card-progress {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  font-variant-numeric: tabular-nums;
}

.dots {
  display: inline-flex;
  flex: none;
  flex-wrap: wrap;
  gap: 0.1875rem;
  /* Up to ten dots a row, whatever room the row leaves: a squeezed table must not stack them in one column. */
  width: calc(var(--per-row) * 0.8125rem - 0.1875rem);
}

/* A card cell has less room: the dots wrap inside it, as the old file, and the count stays on the row. */
@container view (max-width: 45rem) {
  .dots {
    flex: 0 1 auto;
    width: auto;
    min-width: 4.5rem;
    max-width: calc(var(--per-row) * 0.8125rem - 0.1875rem);
  }
}

.dots i {
  width: 0.625rem;
  height: 0.625rem;
  border-radius: 50%;
  background: var(--p-surface-600);
}

.dots i.on {
  background: var(--p-green-400);
}

.bar {
  display: block;
  width: 8rem;
  height: 0.5rem;
  overflow: hidden;
  border-radius: 999px;
  background: var(--p-surface-600);
}

@container view (max-width: 45rem) {
  .bar {
    flex: 0 1 8rem;
    width: auto;
    min-width: 2rem;
  }
}

.bar i {
  display: block;
  height: 100%;
  background: var(--p-green-400);
}

.name {
  font-weight: 600;
  overflow-wrap: anywhere;
}

.login {
  font-weight: 400;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

/* A narrow page: the global card layout (style.css); the viewer and a card of up to 100 slots take the row. */
@container view (max-width: 45rem) {
  .card {
    overflow-x: visible;
  }

  /* The viewer is one value among the others, under its column's name. */
  .table.viewers tbody .who {
    grid-column: auto;
  }

  .viewers .who::before {
    content: attr(data-label);
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
  }
}

.deduct :deep(.p-inputnumber-input) {
  width: 5rem;
}

.import {
  max-width: 36rem;
}

.deduct {
  max-width: 28rem;
}

/* The back-fill calendar's seven columns share the dialog's width, so large text on a phone does not push it out. */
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

.fixed-cols thead th:nth-child(2) {
  width: 7rem;
}

.fixed-cols thead th:nth-child(3) {
  width: 7rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 14rem;
}

.fixed-cols thead th:nth-child(5) {
  width: 8rem;
}

.fixed-cols thead th:nth-child(6) {
  width: 8.5rem;
}
</style>
