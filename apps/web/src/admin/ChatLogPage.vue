<template>
  <FullPage tile="chat">
    <p v-if="twitchOverview?.chat_write_delayed" role="alert">{{ t('chat.writeDelayed') }}</p>
    <LoadFailed v-if="gapsFailed" :message="t('chat.gapsFailed')" @retry="refreshGaps" />
    <p v-if="periodKey === LIVE && historyFailed" role="alert">{{ t('chat.historyRetry') }}</p>
    <LoadFailed v-if="periodsFailed" :message="periodsFailed" @retry="refreshPeriods" />
    <p v-if="alertHistoryFailed" role="alert">{{ t('chat.alertHistoryRetry') }}</p>
    <LoadFailed v-if="pastFailed" :message="pastFailed" @retry="readPast" />
    <section class="chatpage">
      <div class="controls" :class="{ 'tools-open': toolsOpen }">
        <!-- A phone: search, period and filter wait behind this until asked for; a dot says one of them is in use. -->
        <Button
          class="tools-toggle"
          :class="{ 'in-use': toolsInUse }"
          icon="pi pi-search"
          severity="secondary"
          :aria-label="t(toolsInUse ? 'chatLog.searchInUse' : 'chatLog.searchLabel')"
          :aria-expanded="toolsOpen"
          @click="toolsOpen = !toolsOpen"
        />
        <InputText v-model="query" class="search" type="search" :aria-label="t('chatLog.searchLabel')" :placeholder="t('chatLog.search')" />
        <label for="chat-period" class="sr-only">{{ t('chatLog.period') }}</label>
        <Select v-model="periodKey" class="period" input-id="chat-period" :aria-label="t('chatLog.period')" :options="periodOptions" option-label="label" option-value="value" />
        <Select v-model="filter" class="filter" :aria-label="t('chatLog.filters')" :options="filterOptions" option-label="label" option-value="value" />
        <ChatDisplayMenu popover>
          <template #checks>
            <span class="check">
              <Checkbox v-model="hideBots" input-id="hide-bots" binary />
              <label for="hide-bots">{{ t('chatLog.hideBots') }}</label>
            </span>
          </template>
        </ChatDisplayMenu>
        <Button
          class="open-twitch"
          :aria-label="t('chatLog.openTwitch')"
          :title="t('chatLog.openTwitch')"
          icon="pi pi-external-link"
          severity="secondary"
          :disabled="!broadcaster"
          @click="openTwitch"
        />
        <span class="count">{{ t('chatLog.count', { n: shown.length }) }}</span>
        <!-- One line for what is only sometimes read: each opens under it when asked for. -->
        <div v-if="shownGaps.length || partners.length" class="notices">
          <Button
            v-if="shownGaps.length"
            class="warn"
            :label="t('chatLog.gapsChip', { n: shownGaps.length })"
            icon="pi pi-exclamation-triangle"
            text
            size="small"
            :aria-expanded="notice === 'gaps'"
            @click="notice = notice === 'gaps' ? '' : 'gaps'"
          />
          <Button
            v-if="partners.length"
            :label="ownOnly ? t('chatLog.sharedOwn') : t('chatLog.sharedChip', { n: partners.length })"
            icon="pi pi-link"
            text
            size="small"
            severity="secondary"
            :aria-expanded="notice === 'shared'"
            @click="notice = notice === 'shared' ? '' : 'shared'"
          />
        </div>
      </div>
      <ul v-if="notice === 'gaps' && shownGaps.length" class="plain gaps" :aria-label="t('chat.gaps')" tabindex="0">
        <li v-for="(g, i) in shownGaps" :key="i">
          <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
          <span>{{ gapText(g) }}</span>
        </li>
      </ul>
      <div v-if="notice === 'shared' && partners.length" class="shared">
        <i class="pi pi-link" aria-hidden="true"></i>
        <span
          ><b>{{ t('chat.sharedTitle') }}</b
          >{{ t('chat.sharedWith') }}
          <span v-for="name in partners" :key="name" class="from"><ViewerAvatar class="from-avatar" :name="name" />{{ name }}</span>
        </span>
        <span class="check own">
          <Checkbox v-model="ownOnly" input-id="own-only" binary />
          <label for="own-only">{{ t('chat.ownOnly') }}</label>
        </span>
      </div>
      <ChatPinnedBar :pinned="pinned" />
      <p v-if="truncated" class="muted note">{{ t('chatLog.truncated') }}</p>
      <p v-if="loading" class="muted note blank">{{ t('app.loading') }}</p>
      <p v-else-if="!lines.length" class="muted note blank">{{ t('chatLog.empty') }}</p>
      <!-- Viewer input only ever goes in as text ({{ }}), never as markup. -->
      <ol v-else ref="linesEl" v-on="on" class="plain lines" tabindex="-1" :aria-label="t('chatLog.lines')" :style="{ fontSize: `${chatDisplay.textSize}%` }">
        <li
          v-for="e in lines"
          :key="entryKey(e)"
          :class="[e.kind, e.kind === 'event' && `style-${chatDisplay.style}`]"
          :style="e.kind === 'event' ? { '--event-color': EVENT_LOOKS[e.event.kind].color } : undefined"
        >
          <ChatLine
            v-if="e.kind === 'message'"
            :message="e.message"
            :name-color="color(e.message)"
            :broadcaster-id="broadcasterId"
            pinnable
            moderate
            :expired="tooOldToDelete(e.message)"
            @pin="pin"
            @reply="composer?.reply($event)"
            @act="act"
          />
          <template v-else>
            <time v-if="chatDisplay.time" :datetime="e.at">{{ clockText(e.at) }}</time>
            <i :class="EVENT_LOOKS[e.event.kind].icon" aria-hidden="true"></i>
            <span>{{ eventText(e.event) }}<span v-if="e.event.message" class="muted">{{ t('app.quoted', { text: e.event.message }) }}</span> <span v-if="e.event.cost != null" class="muted">{{ t('chatLog.cost', { n: formatNumber(e.event.cost) }, e.event.cost) }}</span> <span v-if="e.event.simulated" class="tag-pill" data-simulated>{{ t('chat.simulated') }}</span></span>
          </template>
        </li>
      </ol>
      <ChatComposer ref="composer" class="composer" :label="t('chatLog.send')"><RewardPicker /></ChatComposer>
    </section>
    <ConfirmDialog ref="confirm" danger />
  </FullPage>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import ChatComposer from './ChatComposer.vue'
import RewardPicker from './RewardPicker.vue'
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import type { Incoming } from '../overlay/chat/chat'
import { alertFeed, alertHistoryFailed } from './alertFeed'
import { ApiError, type Schemas, api, client } from './api'
import { type LoggedChat, useChatHistory } from './chatLog'
import {
  type LogEvent,
  type LogFilter,
  EVENT_LOOKS,
  LOG_FILTERS,
  clockText,
  dayText,
  entryKey,
  filterEntries,
  merge,
  usePastLog,
} from './chatLogView'
import { chatDisplay, loadBadges, loadChatDisplay, sharedChannels, wantAvatars } from './chatDisplay'
import ChatDisplayMenu from './ChatDisplayMenu.vue'
import ChatLine from './ChatLine.vue'
import ChatPinnedBar from './ChatPinnedBar.vue'
import { useChatPin } from './chatPin'
import ConfirmDialog from './ConfirmDialog.vue'
import FullPage from './FullPage.vue'
import { useNameColors } from './nameColors'
import { requestScopes } from './scopes'
import { errorToast, successToast } from './toasts'
import { twitchOverview } from './status'
import { SCOPES } from './twitch'
import { useLiveEvents } from './liveState'
import { useSteadyRows } from './steadyRows'
import { formatList, formatNumber } from '../format'
import ViewerAvatar from './ViewerAvatar.vue'
import { latestOnly } from './latest'
import LoadFailed from './LoadFailed.vue'
import { WS_RETRY_MS } from '../overlay/socket'

const LIVE = 'live'

const { t } = useI18n()
const toast = useToast()
const filter = ref<LogFilter>('all')
const filterOptions = computed(() => LOG_FILTERS.map((value) => ({ value, label: t(`chatLog.filter.${value}`) })))
// Which of the two notices in the controls' row is open under it.
const notice = ref<'' | 'gaps' | 'shared'>('')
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
// Each read clears its own once it works again.
const periodsFailed = ref('')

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

// 即時: the stored chat before this page opened, then the live messages, with the events the chat panel lists (alertFeed.ts).
const { log: live, accept, historyFailed, pinned } = useChatHistory()
const { pin } = useChatPin()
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
const dayClock = (at: string) => `${dayText(at)} ${clockText(at)}`
const periodKey = ref(LIVE)
const periodStart = (p: Schemas['ChatPeriod']) => (p.kind === 'stream' ? p.from! : (p.firstAt ?? p.from ?? p.to ?? new Date().toISOString()))
const periodOptions = computed(() => {
  const days = periods.value.map((p) => dayText(periodStart(p)))
  // Two periods on one day differ by their time.
  const day = (p: Schemas['ChatPeriod'], i: number) => (days.indexOf(days[i]!) === days.lastIndexOf(days[i]!) ? days[i] : dayClock(periodStart(p)))
  return [
    { value: LIVE, label: t('chatLog.live') },
    ...periods.value.map((p, i) => ({ value: periodId(p), label: t(p.kind === 'stream' ? 'chatLog.stream' : 'chatLog.offline', { day: day(p, i) }) })),
  ]
})
// On a phone: whether search, period and filter are open, and whether one of them is in use while closed.
const toolsOpen = ref(false)
const toolsInUse = computed(() => !!query.value || filter.value !== 'all' || periodKey.value !== LIVE)

const pastFailed = ref('')
const selected = computed(() => periods.value.find((p) => periodId(p) === periodKey.value))
const { past, loading, select, reconnect, update: updatePast } = usePastLog(
  (p) => api(client.GET('/api/admin/chat/log', { params: { query: { from: p.from ?? undefined, to: p.to ?? undefined } } })),
  // Its own message, so a read that works clears only what an earlier read reported.
  (e) => (pastFailed.value = e === undefined ? '' : e instanceof ApiError ? errorMessage(e.code) : String(e)),
)
// Another period, or the one shown ending, reads it from scratch; a reconnect keeps it shown (`reconnect`).
watch([periodKey, () => selected.value?.to], readPast)
function readPast() {
  pastFailed.value = ''
  select(selected.value, snapshot.value)
}

const entries = computed(() =>
  periodKey.value === LIVE
    ? merge(live.value.messages, alertFeed.value)
    : merge(past.value?.messages ?? [], past.value?.events ?? []),
)
const truncated = computed(() => periodKey.value !== LIVE && !!past.value?.truncated)
const messages = computed(() => entries.value.flatMap((e) => (e.kind === 'message' ? [e.message] : [])))
watch(messages, (m) => wantAvatars(m))
// A shared chat: the other channels taking part, and 只看本頻道 to hide their messages.
const partners = computed(() => sharedChannels(messages.value))
const ownOnly = ref(false)
const shown = computed(() =>
  filterEntries(entries.value, filter.value, search.value, hideBots.value ? bots.value : new Set(), broadcaster.value).filter(
    (e) => !(ownOnly.value && e.kind === 'message' && e.message.payload.sharedFrom),
  ),
)
// The live log drops its oldest line for each new one, which moves every line up under a pointer about to press one.
const { rows: lines, on } = useSteadyRows(() => shown.value, entryKey, {
  view: () => [periodKey.value, loading.value, filter.value, search.value, hideBots.value, ownOnly.value].join('|'),
})

// What may be missing from the stored chat. Fetched again as the Host reports misses, at most once a second.
const gaps = shallowRef<Schemas['ChatGap'][]>([])
const gapsFailed = ref(false)
let gapTimer: ReturnType<typeof setTimeout> | undefined
const refreshGaps = latestOnly(
  () => api(client.GET('/api/admin/chat/gaps')),
  (now) => {
    gaps.value = now
    gapsFailed.value = false
  },
  () => (gapsFailed.value = true),
)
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
  const named = {
    name: e.userName ?? t('alerts.anonymous'),
    months: e.months,
    count: e.count,
    bits: e.bits,
    viewers: e.viewers,
    reward: e.reward,
  }
  return t(`chatLog.event.${e.kind}`, named, e.months ?? e.count ?? e.bits ?? e.viewers ?? 1)
}

async function openTwitch() {
  try {
    await invoke('open_twitch_chat', { login: broadcaster.value })
  } catch (code) {
    toast.add(errorToast(errorMessage(String(code))))
  }
}

const linesEl = ref<HTMLElement>()
const color = useNameColors(linesEl)
const composer = ref<InstanceType<typeof ChatComposer>>()

// Twitch deletes only messages from the last 6 hours.
const DELETABLE_MS = 6 * 60 * 60_000
const tooOldToDelete = (m: LoggedChat) => Date.now() - Date.parse(m.occurredAt) >= DELETABLE_MS
const router = useRouter()
const confirm = ref<InstanceType<typeof ConfirmDialog>>()
const ban = (m: LoggedChat, seconds?: number) => api(client.POST('/api/admin/chat/bans', { body: { user_id: m.payload.userId, seconds } }))
const ACTIONS = {
  delete: { scope: SCOPES.chatMessages, send: (m: LoggedChat) => api(client.DELETE('/api/admin/chat/messages/{message_id}', { params: { path: { message_id: m.id } } })) },
  timeout: { scope: SCOPES.bannedUsers, send: (m: LoggedChat) => ban(m, 600) },
  ban: { scope: SCOPES.bannedUsers, send: (m: LoggedChat) => ban(m) },
}
const refused = (e: unknown) => void toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
/** Hard to take back, so asked first. What Twitch removed arrives as `chat.removed`; nothing here marks a line. */
async function act(action: keyof typeof ACTIONS, message: LoggedChat) {
  const { scope, send } = ACTIONS[action]
  const overview = twitchOverview.value
  try {
    // Signed in without the permission: ask for it and send nothing.
    if (overview?.status.state === 'signed_in' && !overview.scopes?.includes(scope)) return await requestScopes([scope], router)
  } catch (e) {
    return refused(e)
  }
  const name = message.payload.userName
  confirm.value?.ask({
    title: t(`chat.confirm.${action}.title`, { name }),
    text: t(`chat.confirm.${action}.text`, { name }),
    ok: t(`chat.confirm.${action}.ok`),
    then: async () => {
      try {
        await send(message)
      } catch (e) {
        return refused(e)
      }
      toast.add(successToast(t(`chat.done.${action}`, { name })))
      // The button pressed can go with its message, and the focus the dialog gave back to it: keep it in the list.
      await nextTick()
      const at = document.activeElement
      if (!at || at === document.body || linesEl.value?.contains(at)) linesEl.value?.focus({ preventScroll: true })
    },
  })
}
</script>

<style scoped>
/* The chat card reaches the window's bottom: the page (FullPage's main) is at least as tall as the app bar leaves. */
main {
  display: flex;
  flex-direction: column;
  min-height: calc(100dvh - var(--appbar-h, 0px));
}

.chatpage {
  display: flex;
  flex: 1;
  flex-direction: column;
  margin-top: 0.75rem;
  border: 1px solid var(--p-surface-800);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.controls {
  position: relative;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  padding: 0.75rem 1rem;
  border-bottom: 1px solid var(--p-surface-800);
}

.controls {
  gap: 0.5rem;
  padding: 0.625rem 0.75rem;
}

.controls .p-select {
  min-width: 6.5rem;
}

.controls .search {
  flex: 1 1 9rem;
  min-width: 7rem;
}

.tools-toggle {
  display: none;
}

/* In the controls' row, not a row of their own: the lines get the height it took. */
.notices {
  display: contents;
}

.notices .warn {
  color: var(--p-yellow-400);
}

.controls .check {
  gap: 0.5rem;
  min-width: 7.0625rem;
}

.count {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  font-variant-numeric: tabular-nums;
}

/* A phone: one short row (search toggle, 顯示 and the notices as words only); search, period and filter open in a row
   under it. No count or Twitch pop-out, and the pinned message on one line, so the lines get the height. */
@container view (max-width: 36rem) {
  .controls {
    gap: 0.375rem;
    padding: 0.375rem 0.5rem;
  }

  .tools-toggle {
    display: inline-flex;
    order: -2;
  }

  .tools-toggle.in-use::after {
    content: '';
    /* OpenVue hides this part of an icon-only button. */
    visibility: visible;
    position: absolute;
    top: 0.25rem;
    right: 0.25rem;
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background: var(--p-primary-color);
  }

  /* Small tools, still above the 24px target size. */
  .tools-toggle,
  .controls :deep(.display-menu > .p-button) {
    width: 2.25rem;
    height: 2.25rem;
    min-height: 0;
    padding: 0;
  }

  .controls :deep(.display-menu) {
    order: -1;
  }

  .controls:not(.tools-open) > :is(.search, .period, .filter) {
    display: none;
  }

  .controls > :is(.search, .period, .filter) {
    order: 1;
  }

  .controls .p-select {
    min-width: 0;
  }

  .controls .search {
    flex-basis: 100%;
    min-width: 0;
  }

  .controls .period,
  .controls .filter {
    flex: 1 1 0;
  }

  .controls .count,
  .controls .open-twitch {
    display: none;
  }

  .controls :deep(.display-menu > .p-button .p-button-label) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .notices :deep(.p-button) {
    min-height: 2.25rem;
    padding: 0 0.375rem;
    font-size: 0.75rem;
  }

  .notices :deep(.p-button-icon) {
    display: none;
  }

  .chatpage :deep(.pinned) {
    gap: 0.375rem;
    padding: 0.125rem 0.25rem 0.125rem 0.625rem;
    font-size: 0.8125rem;
  }

  .chatpage :deep(.pinned .text) {
    -webkit-line-clamp: 1;
    line-clamp: 1;
  }

  .chatpage :deep(.pinned .p-button) {
    min-height: 2.25rem;
    padding: 0 0.375rem;
    font-size: 0.75rem;
  }

  .lines {
    padding: 0.375rem 0.625rem;
  }
}

/* A phone: the card ends just above the bottom tabs (their room is style.css's bottom padding on the body); the title and
   page tabs stay where the other chat pages have them. */
@media (max-width: 599.98px) {
  main {
    min-height: calc(100dvh - var(--appbar-h, 0px) - 4rem - env(safe-area-inset-bottom));
    padding-bottom: 0.5rem;
  }

  main :deep(.page-top) {
    padding-bottom: 0.5rem;
  }

  .chatpage {
    margin-top: 0;
  }
}

.shared {
  margin: 0;
  padding: 0.5rem 1rem;
  border-bottom: 1px solid var(--p-surface-800);
  color: var(--p-text-muted-color);
}

.shared {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem 0.75rem;
}

.shared .own {
  margin-left: auto;
}

.from {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  margin-left: 0.5rem;
}

.from-avatar {
  --avatar-size: 1.125rem;
}

.note {
  margin: 0;
  padding: 0.75rem 1rem;
}

/* Where the lines go, so the composer stays put when there are none. */
.note.blank {
  flex: 1 0 14rem;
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

/* The list takes what the window leaves, at least 14rem, and scrolls inside. */
.lines {
  display: grid;
  flex: 1 0 14rem;
  align-content: start;
  height: 14rem;
  gap: 0.25rem;
  margin: 0;
  padding: 0.625rem 1rem;
  overflow-y: auto;
  list-style: none;
}

.lines li {
  overflow-wrap: anywhere;
}

/* As a message's (ChatLine), so what follows lines up. */
time {
  margin-right: 0.375rem;
  font-size: 0.875em;
  font-variant-numeric: tabular-nums;
  vertical-align: 0.035em;
}

/* An event line: its kind's stripe, tint and icon, reaching a little past the messages' edges. */
.lines li.event {
  margin-inline: -0.5rem;
  padding: 0.125rem 0.5rem;
  background: color-mix(in srgb, var(--event-color) 12%, transparent);
  box-shadow: inset 3px 0 0 var(--event-color);
}

/* Events follow the chat's style as messages do (ChatLine): tighter lines when compact, more room when comfortable. */
.lines li.event.style-compact {
  padding-block: 0;
  line-height: 1.3;
}

.lines li.event.style-comfortable {
  padding-block: 0.375rem;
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
