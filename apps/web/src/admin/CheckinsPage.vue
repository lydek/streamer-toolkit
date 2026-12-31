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
        <td :data-label="t('checkin.page.cols.last')">{{ v.last_check_in === today ? t('checkin.page.today') : (v.last_check_in ?? t('checkin.page.never')) }}</td>
        <td class="end">
        <!-- Always open: the last check-in date may be an imported one, which never blocks the day (docs/modules/checkin.md);
             the Host answers a repeat with 已經打過卡. -->
        <Button
          :label="t('checkin.page.registerToday')"
          size="small"
          severity="secondary"
          :disabled="busy"
          @click="register(v)"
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
        </td>
      </tr>
      </tbody>
    </table>
    </div>
    </SkipList>

    <CheckinCalendar ref="calendar" :today="today" @saved="load" />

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
import Menu from 'openvue/menu'
import { useToast } from 'openvue/usetoast'
import { computed, onBeforeUnmount, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import ListBar from './ListBar.vue'
import LoadFailed from './LoadFailed.vue'
import AppDialog from './AppDialog.vue'
import { ApiError, type Schemas, api, client } from './api'
import CheckinCalendar from './CheckinCalendar.vue'
import CheckinDeductions from './CheckinDeductions.vue'
import CheckinImport from './CheckinImport.vue'
import { type CheckinSort, DEFAULT_SORT, SORT_COLUMNS, businessDay, changesCheckins, localDate, viewerQuery } from './checkins'
import SortTh from './SortTh.vue'
import SkipList from './SkipList.vue'
import TablePager from './TablePager.vue'
import { DEFAULT_PAGE_SIZE, sortQuery } from './tableSort'
import FullPage from './FullPage.vue'
import { keepFocusWhile } from './page'
import ViewerAvatar from './ViewerAvatar.vue'
import { TOAST_MS, errorToast, infoToast, successToast } from './toasts'
import { latestOnly } from './latest'
import { useLiveEvents } from './liveState'
import { useSteadyRows } from './steadyRows'
import { useThrottled } from './viewHelpers'
import { WS_RETRY_MS } from '../overlay/socket'
import limits from '../api/limits.json'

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

const loadPage = latestOnly(
  () =>
    api(
      client.GET('/api/admin/checkin/viewers', { params: { query: { ...viewerQuery(applied.value, pageIndex.value, size.value), ...sortQuery(sort.value, DEFAULT_SORT) } } }),
    ),
  (result) => {
    page.value = result
    // The newest read's answer, so the query as it is now.
    view.value = JSON.stringify([applied.value, pageIndex.value, size.value, sort.value])
    failed.value = ''
    rejected.value = false
  },
  (e) => {
    rejected.value = e instanceof ApiError && e.code === 'checkin.invalid_query'
    failed.value = e instanceof ApiError ? errorMessage(e.code) : t('checkin.page.loadFailed')
  },
)
function load() {
  void loadToday()
  return loadPage()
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
  turn(0)
}

function resize(to: number) {
  size.value = to
  turn(0)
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

/** The page may stay open past the day's end. */
function refreshToday() {
  const now = currentDay()
  if (now === today.value) return
  today.value = now
  void loadToday()
}

async function register(v: Schemas['CheckinViewer']) {
  busy.value = true
  refreshToday()
  try {
    // No day: the Host judges which one is today.
    const { added } = await api(
      client.POST('/api/admin/checkin/viewers/{id}/check-ins', {
        params: { path: { id: v.id } },
        body: { dates: [] },
      }),
    )
    const shown = { name: v.user_name, date: today.value }
    toast.add(added ? successToast(t('checkin.page.registered', shown)) : { ...infoToast(t('checkin.page.already', shown)), life: TOAST_MS.notice })
    await load()
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  } finally {
    busy.value = false
  }
}

const calendar = useTemplateRef<InstanceType<typeof CheckinCalendar>>('calendar')
function openCalendar(v: Schemas['CheckinViewer']) {
  refreshToday()
  calendar.value?.open(v)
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
// 「今天」 in the list is the business day from the start, not only once a button is pressed.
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
// Many check in at once as a stream starts: read again at most once a second, always after the last one.
const changes = ref(0)
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (changesCheckins(msg)) changes.value++
})
watch(useThrottled(() => changes.value, 1000), () => {
  void load()
  calendar.value?.refresh()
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

@container view (max-width: 40rem) {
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

/* Stacked below the search box. */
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
    min-width: 8.5rem;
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

/* A card cell has less room: the dots wrap inside it, and the count stays on the row. */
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

/* A narrow page: the global card layout (style.css), the viewer one value among the others, under its column's name. */
@container view (max-width: 45rem) {
  .card {
    overflow-x: visible;
  }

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

/* 登記今天 and the three icons. */
.fixed-cols thead th:nth-child(6) {
  width: 15rem;
}
</style>
