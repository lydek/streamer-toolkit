<template>
  <!-- Closed on a wide window: a slim tab on the panel's side with the messages that came in meanwhile. -->
  <button
    v-if="rail"
    type="button"
    class="chat-rail"
    :class="{ left: dock.side === 'left' }"
    :aria-label="unread ? t('dock.openUnread', { n: unread }) : t('dock.open')"
    @click="openFromRail"
  >
    <i class="pi pi-comments" aria-hidden="true"></i><span class="v">{{ t('dock.title') }}</span>
    <span v-if="unread" class="count">{{ badgeText(unread) }}</span>
  </button>
  <!-- The docked chat panel: beside the pages on wide windows (resizable, saved), a slide-in panel below 1100px. -->
  <aside
    v-if="shown"
    id="chat-dock"
    ref="panel"
    class="dock"
    :class="{ sheet: !wide, left: wide && dock.side === 'left' }"
    :style="wide ? { width: `${shownPx}px` } : undefined"
    :aria-label="t('dock.title')"
    tabindex="-1"
  >
    <div
      v-if="wide"
      class="resize"
      role="separator"
      aria-orientation="vertical"
      tabindex="0"
      :aria-label="t('dock.resize')"
      :aria-valuenow="shownPx"
      :aria-valuemin="DOCK_MIN"
      :aria-valuemax="DOCK_MAX"
      @pointerdown="startResize"
      @keydown="resizeByKey"
    ></div>
    <div class="head">
      <h2><i class="pi pi-comments" aria-hidden="true"></i>{{ t('dock.title') }}<span class="count">{{ log.messages.length }}</span></h2>
      <ChatDisplayMenu dock-side icon-only />
      <Button
        icon="pi pi-search"
        text
        rounded
        :aria-label="t('dock.searchButton')"
        :aria-expanded="searchOpen"
        aria-controls="dock-search"
        @click="toggleSearch"
      />
      <Button
        :icon="log.paused ? 'pi pi-play' : 'pi pi-pause'"
        text
        rounded
        :aria-label="t(log.paused ? 'dock.resumeScroll' : 'dock.pauseScroll')"
        :aria-pressed="log.paused"
        @click="togglePause"
      />
      <Button icon="pi pi-window-maximize" text rounded :aria-label="t('dock.openFullPage')" @click="openFullPage" />
      <Button :icon="`pi ${wide && dock.side === 'left' ? 'pi-angle-double-left' : 'pi-angle-double-right'}`" text rounded :aria-label="t('dock.close')" @click="close" />
    </div>
    <p v-if="twitchOverview?.chat_missed_writes" role="alert">{{ t('chat.missedWrites', { n: twitchOverview.chat_missed_writes }) }}</p>
    <p v-if="twitchOverview?.chat_write_delayed" role="alert">{{ t('chat.writeDelayed') }}</p>
    <p v-if="historyFailed" role="alert">{{ t('chat.historyRetry') }}</p>
    <p v-if="alertHistoryFailed" role="alert">{{ t('chat.alertHistoryRetry') }}</p>
    <div class="tools">
      <InputText
        v-if="searchOpen"
        id="dock-search"
        ref="searchEl"
        v-model="query"
        type="search"
        size="small"
        :placeholder="t('dock.searchHint')"
        :aria-label="t('dock.searchInput')"
      />
      <div class="filters" role="group" :aria-label="t('dock.filters')">
        <button
          v-for="f in FILTERS"
          :key="f"
          type="button"
          :aria-pressed="filter === f"
          @click="filter = f"
        >
          <i v-if="FILTER_ICONS[f]" :class="FILTER_ICONS[f]" aria-hidden="true"></i>{{ t(`dock.filter.${f}`) }}
        </button>
      </div>
    </div>
    <ChatPinnedBar :pinned="pinned" />
    <div class="body">
      <ul v-if="filter === 'events'" class="events" role="log" aria-live="off" :aria-label="t('dock.filter.events')">
        <li v-if="!shownEvents.length">{{ t('feed.empty') }}</li>
        <!-- Viewer input only ever goes in as text. -->
        <li v-for="e in shownEvents" :key="e.id">
          <i class="pi pi-bolt" aria-hidden="true"></i>{{ e.title }}
          <span v-if="e.cost != null" class="cost">{{ t('chatLog.cost', { n: formatNumber(e.cost) }) }}</span>
          <span v-if="e.simulated" class="tag-pill" data-simulated>{{ t('chat.simulated') }}</span>
        </li>
      </ul>
      <ChatNow
        v-else
        ref="chatNow"
        :log="shownLog"
        :alerts="filter === 'all' && chatDisplay.events !== false ? shownAlerts : undefined"
        :broadcaster-id="broadcaster?.id"
        :disconnected="live.status === 'failed'"
        in-dock
        @pin="pin"
        @update:log="(next) => (log = next.paused ? pause(log) : resume(log))"
      />
    </div>
    <ChatComposer class="send">
      <RewardPicker />
    </ChatComposer>
  </aside>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import ChatComposer from '../../../src/admin/ChatComposer.vue'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { formatNumber } from '../../../src/format'
import { errorMessage } from '../../../src/i18n'
import { ApiError } from '../../../src/admin/api'
import { type FeedAlert, alertFeed, alertHistoryFailed } from '../../../src/admin/alertFeed'
import ChatDisplayMenu from '../../../src/admin/ChatDisplayMenu.vue'
import { chatDisplay } from '../../../src/admin/chatDisplay'
import RewardPicker from '../../../src/admin/RewardPicker.vue'
import ChatNow from '../../../src/admin/ChatNow.vue'
import ChatPinnedBar from '../../../src/admin/ChatPinnedBar.vue'
import { useChatPin } from '../../../src/admin/chatPin'
import { pause, resume, useChatHistory } from '../../../src/admin/chatLog'
import { DOCK_FILTERS as FILTERS, FILTER_ICONS, messageMatches } from '../../../src/admin/chatLogView'
import { DOCK_MAX, DOCK_MIN, DOCK_WIDE_QUERY, clampWidth, focusChatToggle, saveDock, setDocked, setOpen, setSheet, setWidth, shownWidth, useDock } from '../../../src/admin/dock'
import { followDrag } from '../../../src/admin/drag'
import { useModules } from '../../../src/admin/features'
import { errorToast } from '../../../src/admin/toasts'
import { twitchOverview } from '../../../src/admin/status'
import { useLiveEvents } from '../../../src/admin/liveState'
import { badgeText } from '../../../src/admin/units'
import { WS_RETRY_MS } from '../../../src/overlay/socket'

const { t } = useI18n()
const toast = useToast()
const dock = useDock()
const { hidden } = useModules()

const wideQuery = window.matchMedia(DOCK_WIDE_QUERY)
const wide = ref(wideQuery.matches)
// A smaller window shows the panel narrower; the saved width stays for when it is wide again.
const viewport = ref(window.innerWidth)
const onResize = () => (viewport.value = window.innerWidth)
const shownPx = computed(() => shownWidth(dock.width, viewport.value))
const onWide = () => {
  wide.value = wideQuery.matches
  setSheet(false)
}
// Turning the chat feature off in settings removes the panel too.
// The chat log page shows the chat itself: the panel steps aside there and comes back after, with its saved
// open state untouched.
const route = useRoute()
const router = useRouter()
const shown = computed(
  () => !hidden.value.has('/chat') && route.path !== '/chat-log' && (wide.value ? dock.open : dock.sheet),
)
watchEffect(() => setDocked(wide.value && shown.value))
// Docked on the right, the panel takes this much of the window's right edge; the toasts stay clear of it (style.css).
watchEffect(() => {
  const taken = wide.value && shown.value && dock.side === 'right' ? shownPx.value : 0
  document.documentElement.style.setProperty('--dock-right', `${taken}px`)
})

const filter = ref<(typeof FILTERS)[number]>('all')
const query = ref('')
const searchOpen = ref(false)
const searchEl = ref<{ $el: HTMLInputElement }>()
const chatNow = ref<InstanceType<typeof ChatNow>>()
function toggleSearch() {
  searchOpen.value = !searchOpen.value
  if (searchOpen.value) void nextTick(() => searchEl.value?.$el.focus())
  // A closed search box must not keep filtering messages out of sight.
  else query.value = ''
}
function togglePause() {
  if (!log.value.paused) log.value = pause(log.value)
  else if (chatNow.value) void chatNow.value.jump()
  else log.value = resume(log.value)
}
function openFullPage() {
  if (!wide.value) setSheet(false)
  void router.push('/chat-log')
}
const { log, accept, historyFailed, pinned } = useChatHistory()
const { pin } = useChatPin()
// Messages that came in while the chat was out of sight; the panel and the chat log page both show them.
const unread = ref(0)
const inSight = computed(() => shown.value || route.path === '/chat-log')
watch(inSight, (seen) => seen && (unread.value = 0))
const rail = computed(() => dock.loaded && wide.value && !dock.open && !hidden.value.has('/chat') && route.path !== '/chat-log')
const live = useLiveEvents(WS_RETRY_MS, (msg) => {
  if (accept(msg) && !inSight.value) unread.value++
})

// "Mentions me" needs the broadcaster's login; it follows signing in, out and switching accounts (app bar polling).
const broadcaster = computed(() => {
  const status = twitchOverview.value?.status
  return status?.state === 'signed_in' ? { id: status.user_id, login: status.login } : undefined
})

const matches = (text: string) => !query.value.trim() || text.toLowerCase().includes(query.value.trim().toLowerCase())
const shownLog = computed(() => {
  const login = broadcaster.value?.login.toLowerCase()
  const mention = new RegExp(`@${login}\\b`, 'i')
  const f = filter.value === 'events' ? 'all' : filter.value
  const messages = log.value.messages.filter(
    (m) => matches(`${m.payload.userName} ${m.payload.text}`) && messageMatches(m, f, login ? mention : undefined),
  )
  return { ...log.value, messages }
})
// Alerts come from the app bar (alertFeed.ts), so the list survives closing the panel. 事件 lists them newest first;
// 全部 puts them among the chat lines when the 事件 display setting is on. While chat is paused, 全部 keeps a copy
// of the whole list as it was (new alerts wait, and the list trimming its oldest changes nothing on screen); the
// search still applies to that copy.
const pausedFeed = shallowRef<FeedAlert[]>()
watch(
  () => log.value.paused,
  (paused) => (pausedFeed.value = paused ? alertFeed.value : undefined),
  { immediate: true },
)
const shownAlerts = computed(() => (pausedFeed.value ?? alertFeed.value).filter((e) => matches(e.title)))
const shownEvents = computed(() => alertFeed.value.filter((e) => matches(e.title)).reverse())

async function save() {
  try {
    await saveDock()
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}

function close() {
  if (wide.value) {
    setOpen(false)
    void save()
  } else setSheet(false)
  focusChatToggle()
}

// The rail goes away as the panel opens, so focus moves into the panel.
function openFromRail() {
  setOpen(true)
  void save()
  void nextTick(() => panel.value?.focus())
}

// Resizing: drag the edge facing the pages, or focus it and use ←/→ (Shift for bigger steps); the arrows move the
// edge the way they point, so they swap with the side. Saved when it ends.
function startResize(e: PointerEvent) {
  followDrag(
    e,
    (ev) => setWidth(clampWidth(dock.side === 'left' ? ev.clientX : window.innerWidth - ev.clientX)),
    () => void save(),
  )
}
function resizeByKey(e: KeyboardEvent) {
  const step = e.shiftKey ? 80 : 20
  const delta = (dock.side === 'left' ? { ArrowLeft: -step, ArrowRight: step } : { ArrowLeft: step, ArrowRight: -step })[e.key]
  if (!delta) return
  e.preventDefault()
  setWidth(clampWidth(shownPx.value + delta))
  void save()
}

// The slide-in panel takes focus when it opens and closes with Esc.
const panel = ref<HTMLElement>()
watch(
  () => dock.sheet,
  (open) => open && void nextTick(() => panel.value?.focus()),
)
function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && dock.sheet && !wide.value && !e.defaultPrevented) close()
}

onMounted(() => {
  wideQuery.addEventListener('change', onWide)
  window.addEventListener('resize', onResize)
  document.addEventListener('keydown', onKeydown)
})
onBeforeUnmount(() => {
  wideQuery.removeEventListener('change', onWide)
  window.removeEventListener('resize', onResize)
  document.removeEventListener('keydown', onKeydown)
  document.documentElement.style.removeProperty('--dock-right')
})
</script>

<style scoped>
.dock {
  container: dock / inline-size;
  position: sticky;
  top: 0;
  flex: none;
  display: flex;
  flex-direction: column;
  height: 100vh;
  border-left: 1px solid var(--p-surface-700);
  background: var(--p-surface-900);
}

.dock:focus {
  outline: none;
}

.dock.sheet {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 8;
  width: min(100%, 24rem);
  height: auto;
  box-shadow: -1rem 0 2rem rgb(0 0 0 / calc(0.6 * var(--tk-shadow-scale, 1)));
}

.resize {
  position: absolute;
  top: 0;
  bottom: 0;
  left: -5px;
  z-index: 1;
  width: 9px;
  cursor: col-resize;
  touch-action: none;
}

/* Docked on the left: the border and the resize edge face the pages on the right. */
.dock.left {
  order: -1;
  border-left: none;
  border-right: 1px solid var(--p-surface-700);
}

.dock.left .resize {
  left: auto;
  right: -5px;
}

.resize:hover,
.resize:focus-visible {
  background: linear-gradient(to right, transparent 4px, var(--p-primary-color) 4px, var(--p-primary-color) 6px, transparent 6px);
  outline: none;
}

/* At a large text size the buttons no longer fit beside the title: they wrap, never past the window's edge. */
.head {
  position: relative;
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 0.25rem;
  padding: 0.5rem 0.5rem 0.5rem 0.875rem;
  border-bottom: 1px solid var(--p-surface-800);
}

.head h2 {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  margin: 0 auto 0 0;
  font-size: 1rem;
  white-space: nowrap;
}

.head h2 > i {
  color: var(--p-blue-400);
}

.head .count {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  font-weight: 400;
  font-variant-numeric: tabular-nums;
}

.head :deep(.p-button) {
  flex: none;
  width: 2rem;
  height: 2rem;
}

/* Five header buttons need ~310px; a narrower dock drops the title icon to keep them on one row. */
@container dock (max-width: 320px) {
  .head h2 > i {
    display: none;
  }
}

.tools {
  display: grid;
  gap: 0.5rem;
  padding: 0.5rem 0.75rem;
  border-bottom: 1px solid var(--p-surface-800);
}

/* Wraps rather than scrolls: a row cut at the edge hid the last filter (as the prototype). */
.filters {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.filters button {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  flex: none;
  padding: 0.125rem 0.625rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 999px;
  background: none;
  color: var(--p-text-muted-color);
  font: inherit;
  font-size: 0.75rem;
  white-space: nowrap;
  cursor: pointer;
}

.filters button .pi {
  font-size: inherit;
}

.filters button[aria-pressed='true'] {
  border-color: var(--p-primary-color);
  background: var(--p-primary-color);
  color: var(--p-primary-contrast-color);
  font-weight: 600;
}

.filters button:disabled {
  cursor: not-allowed;
  opacity: 0.6;
}

.body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.events {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  margin: 0;
  padding: 0.5rem 0.75rem;
  list-style: none;
}

.events li {
  display: flex;
  gap: 0.5rem;
  padding: 0.25rem 0;
  overflow-wrap: anywhere;
}

.events .cost {
  flex: none;
  color: var(--p-text-muted-color);
}

.events i {
  margin-top: 0.25rem;
  color: var(--p-yellow-400);
}

.send {
  display: flex;
  gap: 0.375rem;
  padding: 0.625rem 0.75rem;
  border-top: 1px solid var(--p-surface-800);
}

.send :deep(.p-inputtext) {
  flex: 1;
  min-width: 0;
}
.chat-rail {
  position: fixed;
  top: 50%;
  right: 0;
  z-index: 4;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.375rem;
  padding: 0.75rem 0.375rem;
  border: 1px solid var(--p-surface-700);
  border-right: 0;
  border-radius: var(--p-content-border-radius) 0 0 var(--p-content-border-radius);
  background: var(--p-surface-900);
  color: var(--p-text-muted-color);
  font: inherit;
  transform: translateY(-50%);
  cursor: pointer;
}
.chat-rail.left {
  right: auto;
  left: 0;
  border-right: 1px solid var(--p-surface-700);
  border-left: 0;
  border-radius: 0 var(--p-content-border-radius) var(--p-content-border-radius) 0;
}
.chat-rail:hover {
  background: var(--p-surface-800);
  color: var(--p-text-color);
}
.chat-rail .v {
  writing-mode: vertical-rl;
  font-size: 0.8125rem;
  letter-spacing: 0.1em;
}
.chat-rail .count {
  min-width: 1.25rem;
  padding: 0 0.25rem;
  border-radius: 999px;
  background: var(--p-primary-color);
  color: var(--p-primary-contrast-color);
  font-size: 0.75rem;
  font-weight: 700;
  text-align: center;
}
</style>
