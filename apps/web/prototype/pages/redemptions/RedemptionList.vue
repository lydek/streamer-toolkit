<template>
  <!-- The full page's empty state takes the table's place, in its card (prototype .empty). -->
  <div v-if="!shown.length && layout === 'table'" class="tbl-wrap">
    <div ref="emptyText" class="empty" tabindex="-1">
      <i :class="['pi', emptyIcon ?? 'pi-gift']" aria-hidden="true"></i><b>{{ empty }}</b><slot name="empty" />
    </div>
  </div>
  <p v-else-if="!shown.length" ref="emptyText" tabindex="-1">{{ empty }}</p>
  <!-- Viewer and Twitch text only ever goes in as text ({{ }}), never as markup. -->
  <!-- One line each with its buttons (home's 還沒處理的兌換). -->
  <ul v-else-if="layout === 'rows'" class="rows" :data-list="listId" v-on="on">
    <li v-for="r in shown" :key="r.id" class="row" :data-record="r.id" tabindex="-1">
      <span class="row-text">{{ t(r.user_input ? 'redemption.lineWithInput' : 'redemption.line', { name: r.user_name, reward: r.reward_title, input: r.user_input }) }}</span>
      <RedemptionActions :record="r" :own="own" :can-manage="canManage" :busy="busy === r.twitch_id" @fulfil="set(r, 'fulfilled')" @refund="askRefund(r)" @grant="grant" />
      <p v-if="r.settle_error" class="settle-error">
        <i class="pi pi-exclamation-triangle" aria-hidden="true" />{{ t('redemption.settleFailed', { reason: errorMessage(r.settle_error) }) }}
      </p>
    </li>
  </ul>
  <!-- The full page: one row a record (prototype); narrow, each row is a card (style.css, data-label). -->
  <div v-else-if="layout === 'table'" class="tbl-wrap">
    <table class="fixed-cols table" :data-list="listId">
      <thead>
        <tr>
          <template v-for="c in COLUMNS" :key="c">
            <SortTh v-if="sort && sortable(c)" :column="sortable(c)!.value" :sort="sort" :first="sortable(c)!.first" :class="{ num: c === 'cost' }" @sort="(s) => emit('sort', s as RedemptionSort)">{{ t(`redemption.cols.${c}`) }}</SortTh>
            <th v-else scope="col" :class="{ num: c === 'cost' }">{{ t(`redemption.cols.${c}`) }}</th>
          </template>
          <th scope="col"><span class="sr-only">{{ t('redemption.cols.actions') }}</span></th>
        </tr>
      </thead>
      <tbody v-on="on">
        <tr v-for="r in shown" :key="r.id" :data-record="r.id" tabindex="-1">
          <td class="when" :data-label="t('redemption.cols.time')"><time :datetime="r.redeemed_at">{{ shortTime(r.redeemed_at) }}</time></td>
          <td :data-label="t('redemption.cols.viewer')"><span class="who"><ViewerAvatar :name="r.user_name" /><span class="name">{{ r.user_name }}</span></span></td>
          <td class="wrap" :data-label="t('redemption.cols.reward')">{{ r.reward_title }}</td>
          <td class="num" :data-label="t('redemption.cols.cost')">{{ t('redemption.cost', { n: r.reward_cost.toLocaleString('zh-TW') }) }}</td>
          <td class="note wrap" :data-label="t('redemption.cols.input')">{{ r.user_input }}</td>
          <td :data-label="t('redemption.cols.played')">
            <div class="parts">
              <template v-if="r.played?.length">
                <span v-for="(p, i) in r.played" :key="i" class="pill" :class="RESULT_TONE[p.result]">
                  <i :class="TONE_ICONS[RESULT_TONE[p.result]]" aria-hidden="true" />{{ tableEntry(p) }}
                </span>
              </template>
              <span v-else class="muted">{{ playedText(r) }}</span>
              <p v-if="r.settle_error && r.status === 'unfulfilled'" class="settle-error">
                <i class="pi pi-exclamation-triangle" aria-hidden="true" />{{ t('redemption.settleFailed', { reason: errorMessage(r.settle_error) }) }}
              </p>
            </div>
          </td>
          <td :data-label="t('redemption.cols.status')">
            <span class="status pill" :data-status="r.status"><i :class="ICONS[r.status]" aria-hidden="true" />{{ t(`redemption.status.${r.status}`) }}</span>
          </td>
          <td class="acts"><RedemptionActions table :record="r" :own="own" :can-manage="canManage" :busy="busy === r.twitch_id" @fulfil="set(r, 'fulfilled')" @refund="askRefund(r)" @grant="grant" /></td>
        </tr>
      </tbody>
    </table>
  </div>
  <ul v-else class="records" :data-list="listId" v-on="on">
    <li v-for="r in shown" :key="r.id" class="record" :data-record="r.id" tabindex="-1">
      <div class="head">
        <span class="name">{{ r.user_name }}</span>
        <span>{{ r.reward_title }}</span>
        <span class="cost">{{ t('redemption.cost', { n: r.reward_cost }) }}</span>
        <!-- Icon and text, so the status never depends on color alone. -->
        <span class="status" :data-status="r.status">
          <i :class="ICONS[r.status]" aria-hidden="true" />{{ t(`redemption.status.${r.status}`) }}
        </span>
      </div>
      <p v-if="r.user_input" class="input">{{ r.user_input }}</p>
      <!-- What it played: — for nothing, 沒有紀錄 for a record from before this was kept. -->
      <p class="played">{{ t('redemption.played.label') }}{{ playedText(r) }}</p>
      <!-- Settling it by what it played failed for good; it can still be handled by hand below. -->
      <p v-if="r.settle_error && r.status === 'unfulfilled'" class="settle-error">
        <i class="pi pi-exclamation-triangle" aria-hidden="true" />{{ t('redemption.settleFailed', { reason: errorMessage(r.settle_error) }) }}
      </p>
      <div class="foot">
        <time :datetime="r.redeemed_at">{{ formatTime(r.redeemed_at) }}</time>
        <RedemptionActions :record="r" :own="own" :can-manage="canManage" :busy="busy === r.twitch_id" @fulfil="set(r, 'fulfilled')" @refund="askRefund(r)" @grant="grant" />
      </div>
    </li>
  </ul>
  <AppDialog v-if="shown.length" ref="refundDialog" class="sheet" :aria-labelledby="refundTitle" @close="onRefundClose">
    <h2 :id="refundTitle">{{ t('redemption.refundTitle', { name: refunding?.user_name, reward: refunding?.reward_title }) }}</h2>
    <p>{{ t('redemption.refundText', { n: refunding?.reward_cost }) }}</p>
    <div class="buttons sheet-actions">
      <Button :label="t('redemption.refund')" severity="danger" @click="refundDialog?.close('ok')" />
      <Button :label="t('features.cancel')" text autofocus @click="refundDialog?.close()" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { errorMessage } from '../../../src/i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { ApiError, api, client } from '../../../src/admin/api'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { twitchOverview } from '../../../src/admin/status'
import { type RedemptionRecord, type RedemptionSort, type RedemptionStatus, SORT_COLUMNS } from '../../../src/admin/redemptions'
import SortTh from '../../../src/admin/SortTh.vue'
import { useSteadyRows } from '../../../src/admin/steadyRows'
import { requestScopes } from '../../../src/admin/scopes'
import RedemptionActions from '../../../src/admin/RedemptionActions.vue'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'
import { SCOPES } from '../../../src/admin/twitch'
import { formatList } from '../../../src/format'


const props = defineProps<{
  records: RedemptionRecord[]
  empty: string
  layout?: 'rows' | 'table'
  /** The table's empty state icon (a `pi-*` class). */
  emptyIcon?: string
  /** How the table is sorted. Without it the headings are plain text. */
  sort?: RedemptionSort
  /** What the records answer (filters, page, order); another one replaces the rows even while the list is in use. */
  view?: string
}>()
const emit = defineEmits<{ sort: [RedemptionSort] }>()
const sortable = (c: string) => SORT_COLUMNS.find((s) => s.value === c)
const { t, locale } = useI18n()
// New redemptions wait while the list is in use, so 完成 and 退還點數 never land on another viewer's.
const { rows: shown, drop, on } = useSteadyRows(() => props.records, (r) => r.id, { view: () => props.view })
const toast = useToast()
const router = useRouter()

// The toolkit's own rewards, read once a waiting redemption is shown while signed in; a failed read shows no
// buttons and is tried again at the next sign-in. Signing out forgets them, so another account's never show.
const own = ref<Set<string>>()
let reading = false
watch(
  [() => props.records.some((r) => r.status === 'unfulfilled'), () => twitchOverview.value?.status.state],
  ([waiting, state]) => {
    if (state !== 'signed_in') {
      own.value = undefined
      return
    }
    if (!waiting || own.value || reading) return
    reading = true
    api(client.GET('/api/admin/rewards'))
      .then((list) => (own.value = new Set(list.filter((r) => r.manageable).map((r) => r.id))))
      .catch(() => {})
      .finally(() => (reading = false))
  },
  { immediate: true },
)
const canManage = computed(() => !!twitchOverview.value?.scopes?.includes(SCOPES.redemptions))
const busy = ref<string>()
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

/** The page and drawer reload on the `redemption.changed` that follows. */
async function set(r: RedemptionRecord, status: 'fulfilled' | 'canceled') {
  // Disabling the buttons while busy drops focus to <body>; it comes back once done.
  const hadFocus = !!document.activeElement?.closest(`[data-list="${listId}"]`)
  const at = shown.value.findIndex((x) => x.id === r.id)
  busy.value = r.twitch_id
  let refused = false
  try {
    await api(
      client.PUT('/api/admin/redemptions/{twitch_id}/status', {
        params: { path: { twitch_id: r.twitch_id } },
        body: { reward_id: r.reward_id, status },
      }),
    )
    handled = r.id
    toast.add(successToast(t(status === 'fulfilled' ? 'redemption.fulfilled' : 'redemption.refunded', { name: r.user_name, points: r.reward_cost.toLocaleString('zh-TW') })))
  } catch (e) {
    refused = true
    toast.add(errorToast(message(e)))
  } finally {
    drop(r.id)
    busy.value = undefined
    if (hadFocus) {
      await nextTick()
      focusIn(r.id, at, refused)
    }
  }
}

// A handled redemption can leave the list (home lists only waiting ones), taking the focused button with it: focus
// then moves to the record that took its place (or the one before, or the empty text), not to <body>.
const listId = useId()
const emptyText = ref<HTMLElement>()
let focusedAt = -1
let handled: string | undefined
// The focused record left without being handled here (on Twitch, or pushed off by newer ones): the next key press must
// not handle the one in its place.
let leftByItself = false
watch(
  shown,
  (_, old) => {
    const id = document.activeElement?.closest<HTMLElement>(`[data-list="${listId}"] [data-record]`)?.dataset.record
    focusedAt = id ? old.findIndex((r) => r.id === id) : -1
    // Handled, it goes while still waiting in `old`; one that stayed listed after that leaves like any other.
    leftByItself = !(id === handled && old[focusedAt]?.status === 'unfulfilled')
  },
  { flush: 'pre' },
)
watch(
  shown,
  () => {
    if (focusedAt >= 0) focusIn(undefined, focusedAt, leftByItself)
    focusedAt = -1
  },
  { flush: 'post' },
)
/** Focuses the record `id` (or, if it is gone, the one now at `at`; with `rowOnly` not its button), unless focus is already somewhere. */
function focusIn(id: string | undefined, at: number, rowOnly = false) {
  if (document.activeElement && document.activeElement !== document.body) return
  const list = document.querySelector<HTMLElement>(`[data-list="${listId}"]`)
  const rows = list ? [...list.querySelectorAll<HTMLElement>('[data-record]')] : []
  const own = rows.find((x) => x.dataset.record === id)
  const row = own ?? rows[Math.min(at, rows.length - 1)]
  // A handled record that stays (drawer, full page) has no buttons left: the record itself takes focus, so Tab goes on
  // from there.
  ;(((own || !rowOnly) && row?.querySelector<HTMLElement>('button:not(:disabled)')) || row || emptyText.value)?.focus()
}

// Refunding gives the viewer the points back, so it is confirmed first.
// Home and the drawer can each mount a list at once.
const refundTitle = useId()
const refundDialog = ref<InstanceType<typeof AppDialog>>()
const refunding = ref<RedemptionRecord>()
function askRefund(r: RedemptionRecord) {
  refunding.value = r
  refundDialog.value!.open()
}
function onRefundClose() {
  const r = refunding.value
  if (r && refundDialog.value?.returnValue === 'ok') void set(r, 'canceled')
  refunding.value = undefined
}

async function grant() {
  try {
    await requestScopes([SCOPES.redemptions], router)
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

const ICONS: Record<RedemptionStatus, string> = {
  unfulfilled: 'pi pi-clock',
  fulfilled: 'pi pi-check',
  canceled: 'pi pi-replay',
  unknown: 'pi pi-question-circle',
}

type Played = NonNullable<RedemptionRecord['played']>[number]
const playedEntry = (p: Played) =>
  t('redemption.played.entry', { what: t(`redemption.played.what.${p.what}`), result: t(`redemption.played.result.${p.result}`) })

function playedText(r: RedemptionRecord) {
  if (!r.played) return t('redemption.played.untracked')
  if (!r.played.length) return t('redemption.played.none')
  return formatList(r.played.map(playedEntry))
}

/** The table's columns before the unnamed action one. */
const COLUMNS = ['time', 'viewer', 'reward', 'cost', 'input', 'played', 'status'] as const
// Played, failed to reach the stream, or left out on purpose: the pill's color, always with its words and an icon.
const RESULT_TONE: Record<Played['result'], 'ok' | 'bad' | 'off'> = {
  played: 'ok',
  sound_missing: 'bad',
  file_missing: 'bad',
  off_air: 'bad',
  stopped: 'bad',
  queue_full: 'bad',
  declined: 'off',
  skipped: 'off',
  cleared: 'off',
}
const TONE_ICONS = { ok: 'pi pi-check', bad: 'pi pi-times', off: 'pi pi-minus' }

// The table's short forms, as the old prototype: 11/18 21:42, and a chip names only what played.
const shortTime = (iso: string) => {
  const d = new Date(iso)
  return `${d.getMonth() + 1}/${d.getDate()} ${d.toTimeString().slice(0, 5)}`
}
const tableEntry = (p: Played) => {
  const what = p.what === 'media' ? t('redemption.played.videoShort') : t(`redemption.played.what.${p.what}`)
  return p.result === 'played' ? what : `${what}${t(`redemption.played.result.${p.result}`)}`
}
const formatTime = (iso: string) =>
  new Date(iso).toLocaleString(locale.value, { dateStyle: 'short', timeStyle: 'short' })
</script>

<style scoped>
@media (min-width: 640px) {
  .table .when {
    white-space: nowrap;
  }
}

/* 完成 and 退還 keep their words in a narrow row, as the old file. */
.table td :deep(.p-button:has(.p-button-icon) .p-button-label) {
  position: static;
  width: auto;
  height: auto;
  overflow: visible;
  clip-path: none;
}

.records {
  margin: 0;
  padding: 0;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

.record {
  padding: 0.5rem 0.75rem;
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
}

.head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.25rem 0.75rem;
}

.name {
  font-weight: 600;
}

.status {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  margin-inline-start: auto;
}

.input {
  margin: 0.25rem 0;
  overflow-wrap: anywhere;
}

.name,
.head span {
  overflow-wrap: anywhere;
}

time {
  font-size: 0.875rem;
}

.foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem 0.75rem;
}

.when {
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
}

.table .num {
  text-align: end;
  white-space: nowrap;
}

.wrap {
  overflow-wrap: anywhere;
}

.who {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  min-width: 0;
}

.parts {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.parts .settle-error {
  flex-basis: 100%;
  margin: 0;
}

.muted {
  color: var(--p-text-muted-color);
}

.pill {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.125rem 0.625rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.8125rem;
}

.pill.ok,
.pill[data-status='fulfilled'] {
  background: color-mix(in srgb, var(--p-green-400) 14%, var(--p-surface-900));
  color: var(--p-green-300);
}

.pill.bad {
  background: color-mix(in srgb, var(--p-red-400) 14%, var(--p-surface-900));
  color: var(--p-red-300);
}

.pill[data-status='unfulfilled'] {
  background: color-mix(in srgb, var(--p-yellow-400) 14%, var(--p-surface-900));
  color: var(--p-yellow-300);
}

.pill.off {
  color: var(--p-text-muted-color);
}

.status.pill {
  justify-self: start;
  margin: 0;
  white-space: nowrap;
}

.acts {
  text-align: end;
}

/* Text wraps so the table is never wider than its card: a wider one scrolls sideways and its pinned column names are
   lost. A mid-width page also drops the points and stacks the row's buttons. */
.table td.wrap,
.table .name {
  overflow-wrap: anywhere;
}

@container view not (max-width: 45rem) {
  .table td.wrap {
    min-width: 4.5rem;
  }

  .table .who {
    min-width: 6.5rem;
  }

  .table .parts {
    min-width: 5.5rem;
  }
}

@container view (45rem < width <= 72rem) {
  .tbl-wrap > .table thead th,
  .tbl-wrap > .table tbody td {
    padding-inline: 0.5rem;
  }

  .table :is(th, td).num {
    display: none;
  }

  .table .acts :deep(.actions) {
    flex-direction: column;
    align-items: stretch;
  }
}

.rows {
  margin: 0;
  padding: 0;
  list-style: none;
}

.row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
  padding: 0.375rem 0;
}

.row + .row {
  border-top: 1px solid var(--p-surface-800);
}

.row-text {
  flex: 1 1 14rem;
  min-width: 0;
  overflow-wrap: anywhere;
}

.row .settle-error {
  flex-basis: 100%;
}

.played {
  margin: 0.25rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.settle-error {
  display: flex;
  gap: 0.375rem;
  align-items: baseline;
  margin: 0.25rem 0 0;
  font-size: 0.875rem;
}

/* A narrow page: each record is a card of four or five lines, so the values carry no column names (the page's header
   row is gone, and the values explain themselves); 50 records stay a few screens, not twenty. */
@container view (max-width: 45rem) {
  .table td[data-label]::before {
    display: none;
  }
}

.fixed-cols thead th:nth-child(1) {
  width: 7.5rem;
}

.fixed-cols thead th:nth-child(2) {
  width: 10rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 5rem;
}

.fixed-cols thead th:nth-child(6) {
  width: 11rem;
}

.fixed-cols thead th:nth-child(7) {
  width: 8rem;
}

.fixed-cols thead th:nth-child(8) {
  width: 8rem;
}
</style>
