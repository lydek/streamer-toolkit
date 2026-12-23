<template>
  <FullPage tile="chat">
    <p v-if="twitchOverview?.chat_write_delayed" role="alert">{{ t('chat.writeDelayed') }}</p>
    <p v-if="gapsFailed" role="alert">{{ t('chat.gapsFailed') }}</p>
    <p v-if="periodKey === LIVE && historyFailed" role="alert">{{ t('chat.historyRetry') }}</p>
    <p v-if="failed || periodsFailed || redemptionsFailed" role="alert">{{ failed || periodsFailed || redemptionsFailed }}</p>
    <p v-if="pastFailed" role="alert">{{ pastFailed }}</p>
    <section class="chatpage">
      <div class="controls">
        <InputText v-model="query" class="search" type="search" :aria-label="t('chatLog.search')" :placeholder="t('chatLog.search')" />
        <label for="chat-period" class="sr-only">{{ t('chatLog.period') }}</label>
        <Select v-model="periodKey" input-id="chat-period" :aria-label="t('chatLog.period')" :options="periodOptions" option-label="label" option-value="value" />
        <span class="check">
          <Checkbox v-model="hideBots" input-id="hide-bots" binary />
          <label for="hide-bots">{{ t('chatLog.hideBots') }}</label>
        </span>
        <span class="count">{{ t('chatLog.count', { n: shown.length }) }}</span>
        <ChatDisplayMenu popover />
        <Button
          :label="t('chatLog.openTwitch')"
          icon="pi pi-external-link"
          severity="secondary"
          size="small"
          :disabled="!broadcaster"
          @click="openTwitch"
        />
      </div>
      <div class="filters" role="group" :aria-label="t('chatLog.filters')">
        <Button
          v-for="f in LOG_FILTERS"
          :key="f"
          :label="t(`chatLog.filter.${f}`)"
          :icon="FILTER_ICONS[f]"
          size="small"
          :severity="filter === f ? undefined : 'secondary'"
          :aria-pressed="filter === f"
          @click="filter = f"
        />
      </div>
      <ul v-if="shownGaps.length" class="plain gaps" :aria-label="t('chat.gaps')" tabindex="0">
        <li v-for="(g, i) in shownGaps" :key="i">
          <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
          <span>{{ gapText(g) }}</span>
        </li>
      </ul>
      <p v-if="partners.length" class="shared">
        {{ t('chat.shared', { channels: formatList(partners) }) }}
        <Button :label="t('chat.ownOnly')" size="small" text :aria-pressed="ownOnly" @click="ownOnly = !ownOnly" />
      </p>
      <ChatPinnedBar :pinned="pinned" />
      <p v-if="truncated" class="muted note">{{ t('chatLog.truncated') }}</p>
      <p v-if="loading" class="muted note">{{ t('app.loading') }}</p>
      <p v-else-if="!shown.length" class="muted note">{{ t('chatLog.empty') }}</p>
      <!-- Viewer input only ever goes in as text ({{ }}), never as markup. -->
      <ol v-else class="plain lines" :aria-label="t('chatLog.lines')" :style="{ fontSize: `${chatDisplay.textSize}%` }">
        <li
          v-for="(e, i) in shown"
          :key="shownKeys[i]"
          :class="e.kind"
          :style="e.kind === 'event' ? { '--event-color': EVENT_LOOKS[e.event.kind].color } : undefined"
        >
          <ChatLine v-if="e.kind === 'message'" :message="e.message" :broadcaster-id="broadcasterId" pinnable @pin="pin" />
          <template v-else>
            <time v-if="chatDisplay.time" :datetime="e.at">{{ clockText(e.at) }}</time>
            <i :class="EVENT_LOOKS[e.event.kind].icon" aria-hidden="true"></i>
            <span>{{ eventText(e.event) }}</span>
          </template>
        </li>
      </ol>
      <ChatComposer class="composer" :label="t('chatLog.send')" />
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import ChatComposer from './ChatComposer.vue'
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import type { Incoming } from '../overlay/chat/chat'
import { ApiError, type Schemas, api, client } from './api'
import { useChatHistory } from './chatLog'
import {
  type LogEvent,
  type LogFilter,
  EVENT_LOOKS,
  FILTER_ICONS,
  LOG_FILTERS,
  clockText,
  dayText,
  entryKeys,
  filterEntries,
  fromAlert,
  merge,
  usePastLog,
} from './chatLogView'
import { chatDisplay, loadBadges, loadChatDisplay, sharedChannels, wantAvatars } from './chatDisplay'
import ChatDisplayMenu from './ChatDisplayMenu.vue'
import ChatLine from './ChatLine.vue'
import ChatPinnedBar from './ChatPinnedBar.vue'
import { useChatPin } from './chatPin'
import FullPage from './FullPage.vue'
import { errorToast } from './toasts'
import { twitchOverview } from './status'
import { useLiveEvents } from './liveState'
import { formatList } from '../format'
import { WS_RETRY_MS } from '../overlay/socket'

const LIVE = 'live'

const { t } = useI18n()
const toast = useToast()
const filter = ref<LogFilter>('all')
const query = ref('')
// What the lines are filtered by: the search text once typing pauses.
const search = ref('')
let searchTimer: ReturnType<typeof setTimeout> | undefined
watch(query, (q) => {
  clearTimeout(searchTimer)
  searchTimer = setTimeout(() => (search.value = q), 250)
})
onScopeDispose(() => clearTimeout(searchTimer))
const hideBots = ref(true)
// The Host's chat bot list, shared with the leaderboard.
const bots = shallowRef<ReadonlySet<string>>(new Set())
const failed = ref('')
// Each read clears its own once it works again.
const periodsFailed = ref('')
const redemptionsFailed = ref('')

const broadcaster = computed(() => {
  const status = twitchOverview.value?.status
  return status?.state === 'signed_in' ? status.login : undefined
})
const broadcasterId = computed(() => {
  const status = twitchOverview.value?.status
  return status?.state === 'signed_in' ? status.user_id : undefined
})
void loadChatDisplay().catch(() => {})
void api(client.GET('/api/admin/chat/bots'))
  .then((list) => (bots.value = new Set(list)))
  .catch(() => {})
watch(broadcasterId, loadBadges, { immediate: true })

// 即時: the stored chat before this page opened, then the live messages and the alerts heard since.
const { log: live, accept, historyFailed, pinned } = useChatHistory()
const { pin } = useChatPin()
const liveAlerts = shallowRef<LogEvent[]>([])
const periods = shallowRef<Schemas['ChatPeriod'][]>([])
let periodRequest = 0
async function refreshPeriods() {
  const version = ++periodRequest
  try {
    const rows = await api(client.GET('/api/admin/chat/periods'))
    if (version !== periodRequest) return
    periods.value = rows
    periodsFailed.value = ''
  } catch (e) {
    if (version === periodRequest) periodsFailed.value = e instanceof ApiError ? errorMessage(e.code) : String(e)
  }
}
const redeemed = shallowRef<LogEvent[]>([])
const openedAt = new Date().toISOString()
let redemptionRequest = 0
async function refreshRedemptions() {
  const request = ++redemptionRequest
  try {
    const page = await api(client.GET('/api/admin/redemptions', { params: { query: { from: openedAt, limit: 100 } } }))
    if (request !== redemptionRequest) return
    redeemed.value = page.items.map((row) => ({
      at: row.redeemed_at, kind: 'redemption', userName: row.user_name, reward: row.reward_title, message: row.user_input || undefined,
    }))
    redemptionsFailed.value = ''
  } catch (e) {
    if (request === redemptionRequest) redemptionsFailed.value = e instanceof ApiError ? errorMessage(e.code) : String(e)
  }
}
const snapshot = shallowRef<Extract<Incoming, { type: 'snapshot' }>>()
let offlineRefresh: ReturnType<typeof setTimeout> | undefined
let disposed = false
let sawOfflineChat = false
const connection = useLiveEvents(WS_RETRY_MS, (msg) => {
  accept(msg)
  if (msg.type === 'snapshot') {
    reconnect(msg)
    snapshot.value = msg
    if (msg.payload['chat.message'].some((m) => m.source === 'twitch')) refreshAfterOfflineChat()
  }
  if (msg.type === 'chat.message' && msg.source === 'twitch') refreshAfterOfflineChat()
  if (msg.type === 'redemption.changed' || msg.type === 'snapshot') void refreshRedemptions()
  if (msg.type === 'alert.received') liveAlerts.value = [...liveAlerts.value, fromAlert(msg)].slice(-200)
  if (msg.type === 'chat.removed' || msg.type === 'chat.first') updatePast(msg)
})
watch([() => connection.value.status, () => connection.value.stream?.state, () => connection.value.stream?.startedAt], () => {
  if (connection.value.stream?.state === 'live') sawOfflineChat = false
  if (connection.value.status !== 'failed') void refreshPeriods()
}, { immediate: true })
function refreshAfterOfflineChat() {
  if (connection.value.stream?.state === 'live') return
  sawOfflineChat = true
  scheduleOfflineRefresh()
}
function scheduleOfflineRefresh(remaining = 3) {
  if (disposed || !remaining || offlineRefresh || connection.value.stream?.state === 'live'
    || periods.value.some((p) => p.kind === 'offline' && p.to === null)) return
  offlineRefresh = setTimeout(async () => {
    if (connection.value.stream?.state !== 'live') await refreshPeriods()
    offlineRefresh = undefined
    scheduleOfflineRefresh(remaining - 1)
  }, 2000)
}
watch(() => twitchOverview.value?.chat_write_delayed, (delayed, wasDelayed) => {
  if (wasDelayed && !delayed && sawOfflineChat) scheduleOfflineRefresh()
})
onScopeDispose(() => {
  disposed = true
  clearTimeout(offlineRefresh)
})
const periodId = (p: Schemas['ChatPeriod']) => p.kind + '/' + (p.from ?? '')
// Two periods on one day differ by their time.
const dayClock = (at: string) => `${dayText(at)} ${clockText(at)}`
const periodKey = ref(LIVE)
const periodOptions = computed(() => [
  { value: LIVE, label: t('chatLog.live') },
  ...periods.value.map((p) => ({
    value: periodId(p),
    label:
      p.kind === 'stream'
        ? t('chatLog.stream', { day: dayClock(p.from!) })
        : t('chatLog.offline', { day: dayClock(p.firstAt ?? p.from ?? p.to ?? new Date().toISOString()) }),
  })),
])

const pastFailed = ref('')
const selected = computed(() => periods.value.find((p) => periodId(p) === periodKey.value))
const { past, loading, select, reconnect, update: updatePast } = usePastLog(
  (p) => api(client.GET('/api/admin/chat/log', { params: { query: { from: p.from ?? undefined, to: p.to ?? undefined } } })),
  // Its own message, so a read that works clears only what an earlier read reported.
  (e) => (pastFailed.value = e === undefined ? '' : e instanceof ApiError ? errorMessage(e.code) : String(e)),
)
// Another period, or the one shown ending, reads it from scratch; a reconnect keeps it shown (`reconnect`).
watch([periodKey, () => selected.value?.to], () => {
  failed.value = ''
  pastFailed.value = ''
  select(selected.value, snapshot.value)
})

const entries = computed(() =>
  periodKey.value === LIVE
    ? merge(live.value.messages, [...liveAlerts.value, ...redeemed.value])
    : merge(past.value?.messages ?? [], past.value?.events ?? []),
)
const truncated = computed(() => periodKey.value !== LIVE && !!past.value?.truncated)
const messages = computed(() => entries.value.flatMap((e) => (e.kind === 'message' ? [e.message] : [])))
watch(messages, (m) => wantAvatars(m))
// A shared chat: the other channels taking part, and 只看本頻道 to hide their messages.
const partners = computed(() => sharedChannels(messages.value))
const ownOnly = ref(false)
const shownKeys = computed(() => entryKeys(shown.value))
const shown = computed(() =>
  filterEntries(entries.value, filter.value, search.value, hideBots.value ? bots.value : new Set(), broadcaster.value).filter(
    (e) => !(ownOnly.value && e.kind === 'message' && e.message.payload.sharedFrom),
  ),
)

// What may be missing from the stored chat. Fetched again as the Host reports misses, at most once a second.
const gaps = shallowRef<Schemas['ChatGap'][]>([])
const gapsFailed = ref(false)
let gapTimer: ReturnType<typeof setTimeout> | undefined
async function refreshGaps() {
  try {
    gaps.value = await api(client.GET('/api/admin/chat/gaps'))
    gapsFailed.value = false
  } catch {
    gapsFailed.value = true
  }
}
void refreshGaps()
watch([snapshot, () => twitchOverview.value?.chat_missed_writes, () => twitchOverview.value?.chat_write_delayed], () => {
  gapTimer ??= setTimeout(() => {
    gapTimer = undefined
    void refreshGaps()
  }, 1000)
})
onScopeDispose(() => clearTimeout(gapTimer))
// The gaps in the period shown; 即時 reaches back to its oldest message.
const shownGaps = computed(() => {
  const isLive = periodKey.value === LIVE
  const from = isLive ? live.value.messages[0]?.occurredAt : selected.value?.from
  const to = isLive ? undefined : selected.value?.to
  return gaps.value.filter((g) => (!from || Date.parse(g.to) >= Date.parse(from)) && (!to || Date.parse(g.from) <= Date.parse(to)))
})
function gapText(g: Schemas['ChatGap']): string {
  const end = dayText(g.from) === dayText(g.to) ? clockText(g.to) : dayClock(g.to)
  const range = { from: dayClock(g.from), to: end }
  if (g.estimated) return t('chat.gapEstimated', range)
  const counts = [
    ['chat.gapMessages', g.messages],
    ['chat.gapRemovals', g.removals],
    ['chat.gapFirstMarks', g.firstMarks],
  ] as const
  const what = formatList(counts.filter(([, n]) => n).map(([key, n]) => t(key, { n })))
  return t('chat.gap', { ...range, what })
}

function eventText(e: LogEvent): string {
  return t(`chatLog.event.${e.kind}`, {
    name: e.userName ?? t('alerts.anonymous'),
    months: e.months,
    count: e.count,
    bits: e.bits,
    viewers: e.viewers,
    reward: e.reward,
  })
}

async function openTwitch() {
  try {
    await invoke('open_twitch_chat', { login: broadcaster.value })
  } catch (code) {
    toast.add(errorToast(errorMessage(String(code))))
  }
}
</script>

<style scoped>
.chatpage {
  display: flex;
  flex-direction: column;
  margin-top: 0.75rem;
  border: 1px solid var(--p-surface-800);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.controls,
.filters {
  position: relative;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  padding: 0.75rem 1rem;
  border-bottom: 1px solid var(--p-surface-800);
}

.controls .search {
  flex: 1 1 14rem;
  min-width: 10rem;
}

.count {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  font-variant-numeric: tabular-nums;
}

.shared {
  margin: 0;
  padding: 0.5rem 1rem;
  border-bottom: 1px solid var(--p-surface-800);
  color: var(--p-text-muted-color);
}

.note {
  margin: 0;
  padding: 0.75rem 1rem;
}

/* What chat may be missing; many scroll instead of pushing the log away. */
.gaps {
  max-height: 6rem;
  margin: 0;
  padding: 0.5rem 1rem;
  overflow-y: auto;
  border-bottom: 1px solid var(--p-surface-800);
  background: color-mix(in srgb, var(--p-yellow-400) 12%, transparent);
  font-size: 0.875rem;
  list-style: none;
}

.gaps li {
  display: flex;
  gap: 0.5rem;
  align-items: baseline;
}

.gaps .pi {
  color: var(--p-yellow-400);
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
}

.muted,
time {
  color: var(--p-text-muted-color);
}

.lines {
  display: grid;
  gap: 0.25rem;
  max-height: 65vh;
  margin: 0;
  padding: 0.625rem 1rem;
  overflow-y: auto;
  list-style: none;
}

.lines li {
  overflow-wrap: anywhere;
}

time {
  margin-right: 0.5rem;
  font-variant-numeric: tabular-nums;
}

/* An event line: its kind's stripe, tint and icon, reaching a little past the messages' edges. */
.lines li.event {
  margin-inline: -0.5rem;
  padding: 0.25rem 0.5rem;
  background: color-mix(in srgb, var(--event-color) 12%, transparent);
  box-shadow: inset 3px 0 0 var(--event-color);
}

/* A shared-chat message reaches as far, so its stripe and time line up with the events'. */
.lines li > .from-shared {
  margin-inline: -0.5rem;
  padding-right: 0.5rem;
}

.event .pi {
  margin-right: 0.375rem;
  color: var(--event-color);
}

.composer {
  padding: 0.75rem 1rem;
  border-top: 1px solid var(--p-surface-800);
}
</style>
