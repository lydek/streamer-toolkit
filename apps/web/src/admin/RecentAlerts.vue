<template>
  <!-- 最近事件 on the alerts page: what became of each alert this launch, and 重播 with the current settings.
       `compact` (the alerts drawer): the latest five under a smaller heading. -->
  <section :aria-labelledby="headingId" :class="{ compact }">
    <div class="head">
      <component :is="compact ? 'h3' : 'h2'" :id="headingId">{{ t('alerts.recent.title') }}</component>
      <span v-if="!compact" class="muted hint">{{ t('alerts.recent.replayHint') }}</span>
    </div>
    <LoadFailed v-if="failed" :message="failed" @retry="load" />
    <p v-else-if="recent && !shown.length" class="muted">{{ t('alerts.recent.empty') }}</p>
    <!-- A table in a card, as the prototype; one outcome per alert, as the Host records it. -->
    <div v-else-if="recent" class="tbl-wrap">
      <ShownList v-slot="{ items }" :items="shown" head-class="tbl-top" :label="t('shownList.search.alerts')" :text="(r) => alertTitle(r.payload)">
      <table class="table recent" :class="{ 'two-up': !compact }">
        <thead>
          <tr>
            <th scope="col">{{ t('alerts.recent.cols.when') }}</th>
            <th scope="col">{{ t('alerts.recent.cols.what') }}</th>
            <th scope="col">{{ t('alerts.recent.cols.outcome') }}</th>
            <th scope="col"><span class="sr-only">{{ t('alerts.recent.replay') }}</span></th>
          </tr>
        </thead>
        <tbody v-on="on">
          <tr v-for="r in items" :key="r.id">
            <td :data-label="t('alerts.recent.cols.when')"><time :datetime="r.occurredAt">{{ formatClock(r.occurredAt) }}</time></td>
            <td :data-label="t('alerts.recent.cols.what')" class="what">
              {{ title(r.payload) }}
              <span v-if="r.source === 'simulation'" class="tag">{{ t('alerts.recent.simulated') }}</span>
            </td>
            <td :data-label="t('alerts.recent.cols.outcome')">
              <span class="outcome" :class="look(r.outcome).kind">
                <i :class="look(r.outcome).icon" aria-hidden="true"></i>{{ t(`alerts.recent.outcome.${r.outcome ?? 'pending'}`) }}
              </span>
            </td>
            <td class="end">
              <Button :label="t('alerts.recent.replay')" icon="pi pi-replay" text size="small" :disabled="busy.has(r.id)" @click="replay(r.id)" />
            </td>
          </tr>
        </tbody>
      </table>
      </ShownList>
    </div>
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from './ShownList.vue'
import { errorMessage } from '../i18n'
import { alertTitle } from '../overlay/alerts/alerts'
import { ApiError, type Schemas, api, client } from './api'
import { errorToast, infoToast } from './toasts'
import { useLiveEvents } from './liveState'
import { keepFocusWhile } from './page'
import { useSteadyRows } from './steadyRows'
import LoadFailed from './LoadFailed.vue'
import { formatClock } from '../format'
import { WS_RETRY_MS } from '../overlay/socket'

const COMPACT_ROWS = 5
/** As many as the Host keeps. */
const KEPT = 50

/** `notify`: where to say a replay's result (the drawer's notice; a toast without it). */
const props = defineProps<{ compact?: boolean; notify?: (text: string, error: boolean) => void }>()
// Its own id in the drawer, so it never clashes with the page's.
const headingId = props.compact ? 'recent-alerts-drawer' : 'recent-alerts'

const { t } = useI18n()
const toast = useToast()
const recent = shallowRef<Schemas['RecentAlertBody'][]>()
// New alerts wait while the list is in use, so 重播 never plays another one.
const { rows: shown, on } = useSteadyRows(() => (props.compact ? recent.value?.slice(0, COMPACT_ROWS) : recent.value) ?? [], (r) => r.id)
const failed = ref('')
// Every alert whose replay is on its way: a click on another row must not end the wait of the first.
const busy = ref(new Set<string>())
keepFocusWhile(() => [...busy.value].join())

type Rows = Schemas['RecentAlertBody'][]
// While the latest read is under way, what is pushed: its answer may be older, so these are applied to it again.
let heard: ((rows: Rows) => Rows)[] | undefined
let reads = 0

async function load() {
  const read = ++reads
  heard = []
  try {
    const rows = await api(client.GET('/api/admin/alerts/recent'))
    // A later read is under way or done: this answer is stale.
    if (read !== reads) return
    recent.value = (heard ?? []).reduce((all, change) => change(all), rows)
    failed.value = ''
  } catch (e) {
    if (read === reads) failed.value = e instanceof ApiError ? errorMessage(e.code) : String(e)
  } finally {
    if (read === reads) heard = undefined
  }
}
void load()
// Follows the admin socket instead of asking again: a new alert comes as `alert.received`, what became of it as
// `alert.outcome`; after each snapshot (a reconnect too) the list is read again, since events in between are missed.
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (msg.type === 'snapshot') void load()
  else if (msg.type === 'alert.received') {
    const row: Schemas['RecentAlertBody'] = { id: msg.id, occurredAt: msg.occurredAt, source: msg.source, outcome: null, payload: msg.payload }
    const add = (all: Rows) => [row, ...all.filter((r) => r.id !== row.id)].slice(0, KEPT)
    heard?.push(add)
    recent.value = add(recent.value ?? [])
  } else if (msg.type === 'alert.outcome') {
    const { id, outcome } = msg.payload
    const end = (all: Rows) => all.map((r) => (r.id === id ? { ...r, outcome } : r))
    heard?.push(end)
    if (recent.value) recent.value = end(recent.value)
  }
})

// The page's rows word three kinds as the old table does; the drawer keeps the overlay's words, as the old drawer.
function title(p: Schemas['AlertPayload']): string {
  if (!props.compact && p.kind === 'subscribe') return t('alerts.recent.row.subscribe', { name: p.userName })
  if (!props.compact && p.kind === 'cheer') return t('alerts.recent.row.cheer', { name: p.userName, bits: p.bits }, p.bits ?? 0)
  if (!props.compact && p.kind === 'raid') return t('alerts.recent.row.raid', { name: p.userName, viewers: p.viewers }, p.viewers ?? 0)
  return alertTitle(p)
}

/** The outcome tag's look: played (green), waiting, a problem the streamer can fix (the sound file missing), or not
 *  played on purpose or by circumstance (grey). The words always say which; the colour is never the only cue. */
function look(o: Schemas['Outcome'] | null): { kind: string; icon: string } {
  if (o === null) return { kind: 'wait', icon: 'pi pi-clock' }
  if (o === 'played') return { kind: 'ok', icon: 'pi pi-check' }
  if (o === 'sound_missing') return { kind: 'bad', icon: 'pi pi-exclamation-triangle' }
  return { kind: 'skip', icon: 'pi pi-minus' }
}

const say = (text: string, error: boolean) =>
  props.notify ? props.notify(text, error) : toast.add(error ? errorToast(text) : infoToast(text))

async function replay(id: string) {
  busy.value.add(id)
  try {
    await api(client.POST('/api/admin/alerts/recent/{id}/replay', { params: { path: { id } } }))
    say(t('alerts.recent.replayed'), false)
    await load()
  } catch (e) {
    say(e instanceof ApiError ? errorMessage(e.code) : String(e), true)
  } finally {
    busy.value.delete(id)
  }
}
</script>

<style scoped>
.head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.5rem 0.75rem;
  margin-bottom: 0.75rem;
}

.head h2 {
  margin: 0;
}

.compact .head {
  margin: 0;
}

.compact {
  /* Size containment drops the width a flex parent would take from the content, so it takes the whole row. */
  width: 100%;
  container-type: inline-size;
}

.compact h3 {
  margin: 0 0 0.375rem;
  font-size: 0.9375rem;
}

.compact .tbl-wrap {
  margin-top: 0;
}

/* The drawer is too narrow for four columns: each event is two lines, its result under it. */
.compact .table thead {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
}

.compact .table tbody {
  display: block;
}

.compact .table tr {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  grid-template-areas:
    'when what end'
    'when outcome end';
  align-items: center;
  gap: 0.25rem 0.625rem;
  padding: 0.5rem 0;
  border-bottom: 1px solid var(--p-content-border-color);
}

.compact .table tbody tr:last-child {
  border-bottom: 0;
}

.compact .table tbody tr td {
  display: block;
  min-width: 0;
  padding: 0;
  border: 0;
}

.compact .table td::before {
  content: none;
}

.compact .table td:nth-child(1) {
  grid-area: when;
}

.compact .table td:nth-child(2) {
  grid-area: what;
}

.compact .table td:nth-child(3) {
  grid-area: outcome;
}

.compact .table td.end {
  grid-area: end;
}

/* Large text in a narrow drawer: the replay button goes under the result instead of taking the event's width. */
@container (max-width: 17rem) {
  .compact .table tr {
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-areas:
      'when what'
      'when outcome'
      'end end';
  }

  .compact .table td.end {
    justify-self: end;
  }

  .compact .outcome {
    max-width: 100%;
    white-space: normal;
  }
}

.muted,
time {
  color: var(--p-text-muted-color);
}

.hint {
  font-size: 0.875rem;
}

.recent .end {
  text-align: end;
}

/* Narrow rows: cells start at the top, the outcome keeps its own width, 重播 keeps its words. */
.recent tbody tr {
  align-items: start;
}

.recent .outcome {
  justify-self: start;
}

.recent .end :deep(.p-button .p-button-label) {
  position: static;
  width: auto;
  height: auto;
  overflow: visible;
  clip-path: none;
}

time {
  font-variant-numeric: tabular-nums;
}

.what {
  /* Wraps, but keeps a readable width: a table that no longer fits scrolls sideways in .tbl-wrap. */
  min-width: 8rem;
  overflow-wrap: anywhere;
}

.tag {
  margin-left: 0.25rem;
  padding: 0 0.375rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}

.outcome {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0 0.5rem;
  border-radius: 999px;
  font-size: 0.8125rem;
  white-space: nowrap;
}

.outcome.ok {
  background: color-mix(in srgb, var(--p-green-400) 18%, transparent);
  color: var(--p-green-300);
}

.outcome.bad {
  background: color-mix(in srgb, var(--p-red-400) 18%, transparent);
  color: var(--p-red-300);
}

.outcome.wait,
.outcome.skip {
  background: var(--p-surface-800);
  color: var(--p-text-muted-color);
}
</style>
