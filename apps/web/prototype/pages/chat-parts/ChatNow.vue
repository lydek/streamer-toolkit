<template>
  <div class="chat-now" :class="{ 'in-dock': inDock }">
    <!-- Always in the DOM, so screen readers announce the text when it appears. -->
    <p role="status" class="connection">{{ disconnected ? t('chat.disconnected') : '' }}</p>
    <p v-if="partners.length" class="shared">
      {{ t('chat.shared', { channels: formatList(partners) }) }}
      <Button :label="t('chat.ownOnly')" size="small" text :aria-pressed="ownOnly" @click="ownOnly = !ownOnly" />
    </p>
    <div v-if="!inDock" class="bar">
      <span v-if="log.paused">{{ t('chat.paused', { n: log.unseen }) }}</span>
      <!-- WCAG 2.2.2: moving content can be paused without scrolling. -->
      <Button
        :label="log.paused ? t('chat.jump') : t('chat.pause')"
        :icon="log.paused ? 'pi pi-arrow-down' : 'pi pi-pause'"
        size="small"
        severity="secondary"
        @click="log.paused ? jump() : emit('update:log', pause(log))"
      />
      <ChatDisplayMenu class="display" :dock-side="dockSide" />
    </div>
    <!-- aria-live off: a busy chat would talk over everything else. Focusable so the keyboard can scroll it. -->
    <div
      ref="el"
      class="log"
      role="log"
      aria-live="off"
      tabindex="0"
      :aria-label="t('chat.log')"
      :style="{ fontSize: `${chatDisplay.textSize}%` }"
      @scroll="onScroll"
      @load.capture="follow"
    >
      <p v-if="!rows.length">{{ t('home.chatEmpty') }}</p>
      <!-- Viewer input only ever goes in as text ({{ }}), never as markup. Alerts sit among the lines by time. -->
      <template v-for="r in rows" :key="r.id">
        <p v-if="r.alert" class="msg alert" :class="[r.alert.kind, `style-${chatDisplay.style}`]" data-alert>
          <i :class="EVENT_ICONS[r.alert.kind] ?? 'pi pi-bolt'" aria-hidden="true"></i>{{ r.alert.title }}
          <span v-if="r.alert.cost != null" class="cost">{{ t('chatLog.cost', { n: formatNumber(r.alert.cost) }) }}</span>
          <span v-if="r.alert.simulated" class="tag-pill" data-simulated>{{ t('chat.simulated') }}</span>
        </p>
        <ChatLine
          v-else
          class="msg"
          :class="{ mention: r.message!.payload.text.startsWith('@'), cmd: r.message!.payload.text.startsWith('!') }"
          :message="r.message!"
          :name-color="color(r.message!)"
          :broadcaster-id="broadcasterId"
          :pinnable="inDock"
          @pin="emit('pin', $event)"
        />
      </template>
    </div>
    <button v-if="inDock && log.paused" type="button" class="dock-new" @click="jump">
      {{ log.unseen ? t('dock.newMessages', { n: log.unseen }) : t('dock.jumpLatest') }}
    </button>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { ChatEvent } from '../../../src/overlay/chat/chat'
import { chatDisplay, loadBadges, loadChatDisplay, sharedChannels, trimOldest, wantAvatars } from '../../../src/admin/chatDisplay'
import ChatDisplayMenu from '../../../src/admin/ChatDisplayMenu.vue'
import ChatLine from '../../../src/admin/ChatLine.vue'
import { paintedTheme } from '../../../src/admin/theme'
import type { FeedAlert } from '../../../src/admin/alertFeed'
import { type ChatLog, type LoggedChat, type Rgb, backgroundOf, nameColor, pause, resume } from '../../../src/admin/chatLog'
import { formatList, formatNumber } from '../../../src/format'

/** `dockSide`: shown in the docked panel, whose display menu also picks the panel's side.
 * `inDock`: header owns pause/display controls; list fills the panel unboxed with a floating new-messages pill. */
const props = defineProps<{
  log: ChatLog
  broadcasterId?: string
  disconnected?: boolean
  dockSide?: boolean
  inDock?: boolean
  /** Alerts to show among the lines (the docked panel, when its 事件 setting is on). */
  alerts?: FeedAlert[]
}>()
const emit = defineEmits<{ 'update:log': [ChatLog]; pin: [messageId: string] }>()
const { t } = useI18n()

const el = ref<HTMLElement>()
void loadChatDisplay().catch(() => {})
watch(() => props.broadcasterId, loadBadges, { immediate: true })

// A shared chat: the other channels taking part, and 只看本頻道 to hide their messages.
const partners = computed(() => sharedChannels(props.log.messages))
const ownOnly = ref(false)
// The demo history also holds the log page's lines and the ones that only make up the count.
const inPanel = (m: LoggedChat) => ((m.payload as { demo?: string }).demo ?? 'dock') === 'dock'
const shownMessages = computed(() =>
  props.log.messages.filter((m) => inPanel(m) && !(ownOnly.value && partners.value.length && m.payload.sharedFrom)),
)
const EVENT_ICONS: Record<string, string> = { resubscribe: 'pi pi-star-fill', cheer: 'pi pi-bolt', redemption: 'pi pi-gift', raid: 'pi pi-users' }
// Chat lines and alerts in time order (the panel holds the alerts still while chat is paused, ChatDock.vue).
type Row = { id: string; at: string; message?: LoggedChat; alert?: FeedAlert }
const rows = computed(() => {
  const messages: Row[] = shownMessages.value.map((m) => ({ id: m.id, at: m.occurredAt, message: m }))
  const alerts: Row[] = (props.alerts ?? []).map((a) => ({ id: `alert-${a.id}`, at: a.at, alert: a }))
  return alerts.length ? [...messages, ...alerts].sort((a, b) => (a.at < b.at ? -1 : a.at > b.at ? 1 : 0)) : messages
})

// Theme surface.900 until the real background is read on mount.
const bg = ref<Rgb>([0x15, 0x17, 0x25])
const colors = new Map<string, string>()
// Well above the 1000 lines a paused panel holds; the oldest go first and are worked out again if they show up.
const COLOR_LIMIT = 2000
let lastTop = 0

function color(m: ChatEvent) {
  // Read on every call, so the list redraws when the surface changes even if every color was cached.
  const surface = bg.value
  const key = `${m.payload.color}|${m.payload.userId}`
  let c = colors.get(key)
  if (!c) {
    colors.set(key, (c = nameColor(m.payload.color, m.payload.userId, surface)))
    trimOldest(colors, COLOR_LIMIT)
  }
  return c
}

const atBottom = (e: HTMLElement) => e.scrollHeight - e.scrollTop - e.clientHeight <= 2

function toBottom() {
  if (!el.value) return
  el.value.scrollTop = el.value.scrollHeight
  // Read back: the browser keeps it within the content, and a larger number here would make the next scroll event read
  // as the reader scrolling up.
  lastTop = el.value.scrollTop
}

// Only the reader's own scrolling counts: scrolling up pauses, scrolling down to the end resumes. Scroll events
// with no movement (a drawer moving between aside and dialog) change nothing.
function onScroll() {
  const e = el.value
  // A scroll event can arrive after the list left the DOM.
  if (!e) return
  const up = e.scrollTop < lastTop
  const down = e.scrollTop > lastTop
  lastTop = e.scrollTop
  if (atBottom(e)) {
    if (down && props.log.paused) emit('update:log', resume(props.log))
  } else if (up && !props.log.paused) {
    emit('update:log', pause(props.log))
  }
}

// The list grows after it is drawn (avatars, badges and emotes loading, a display setting changing): a list that
// follows stays at its end; a paused one stays where the reader is.
function follow() {
  if (!props.log.paused) toBottom()
}
// A bar appearing above, or the dock dragged smaller, leaves less room for the list.
const resized = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(follow)
onBeforeUnmount(() => resized?.disconnect())
watch(chatDisplay, () => void nextTick(follow), { deep: true })

async function jump() {
  emit('update:log', resume(props.log))
  await nextTick()
  toBottom()
}

watch(
  // The newest alert, not the count: the list stops growing at its limit (alertFeed.ts).
  () => props.alerts?.at(-1)?.id,
  () => {
    if (!props.log.paused) void nextTick(toBottom)
  },
)

watch(
  () => props.log.messages,
  (messages) => {
    wantAvatars(messages)
    if (!props.log.paused) toBottom()
  },
  { flush: 'post', immediate: true },
)

// Name colors are fitted to the surface behind the list: read it on mount and after every theme switch.
function fitColors() {
  colors.clear()
  bg.value = backgroundOf(el.value!, bg.value)
}
watch(paintedTheme, fitColors, { flush: 'post' })

onMounted(() => {
  fitColors()
  resized?.observe(el.value!)
  // A reopened drawer starts at the latest message; a paused dock stays where the reader left it.
  if (!props.inDock || !props.log.paused) void jump()
})

defineExpose({ jump })
</script>

<style scoped>
.deleted {
  color: var(--p-text-muted-color);
  font-style: italic;
}

.chat-now {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

/* Empty, it cancels its flex gap instead of display:none, which would drop it from the accessibility tree. */
.connection {
  margin: 0;
}

.connection:empty {
  margin-block-end: -0.5rem;
}

.bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
}

.bar > .p-button {
  margin-inline-start: auto;
}

.display {
  flex-basis: 100%;
}

.log {
  height: min(24rem, 50vh);
  overflow-y: auto;
  padding: 0.5rem;
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
}

.log:focus-visible {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 2px;
}

.log p {
  margin: 0;
}

.log .msg {
  margin-bottom: 0.125rem;
}

/* An alert stands apart from the chat lines (as the prototype): a tinted row with an accent edge. */
.log .alert {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.5rem;
  margin-block: 0.25rem;
  padding: 0.25rem 0.5rem;
  border-left: 3px solid var(--event, var(--p-yellow-400));
  border-radius: 4px;
  background: color-mix(in srgb, var(--event, var(--p-yellow-400)) 12%, transparent);
}

/* Alerts follow the chat's style as messages do (ChatLine): tighter when compact, more room when comfortable. */
.log .alert.style-compact {
  margin-block: 0.125rem;
  padding-block: 0;
  line-height: 1.3;
}

.log .alert.style-comfortable {
  padding-block: 0.375rem;
}

.log .alert .pi {
  color: var(--event, var(--p-yellow-400));
}

.chat-now.in-dock {
  position: relative;
  flex: 1;
  min-height: 0;
  gap: 0;
}

.chat-now.in-dock .connection:not(:empty),
.chat-now.in-dock .shared {
  padding: 0.375rem 0.75rem;
}

.chat-now.in-dock .connection:empty {
  margin-block-end: 0;
}

.chat-now.in-dock .log {
  flex: 1;
  min-height: 0;
  height: auto;
  padding: 0.5rem 0.75rem;
  border: 0;
  border-radius: 0;
}

/* The panel shows a line's time only while the pointer is on it, beside the line's pin button and as that over the
   words (ChatLine.vue). */
.chat-now.in-dock .log :deep(.line time) {
  position: absolute;
  top: 50%;
  inset-inline-end: 2.125rem;
  /* Not laid out until then: 1000 hidden boxes slow every new message. */
  display: none;
  margin: 0;
  padding: 0.125rem 0.375rem;
  border-radius: 4px;
  background: var(--p-surface-700);
  color: var(--p-text-color);
  transform: translateY(-50%);
}

.chat-now.in-dock .log :deep(.line:hover time) {
  display: block;
}

.log .mention {
  box-shadow: inset 3px 0 0 var(--p-primary-color);
  background: color-mix(in srgb, var(--p-primary-color) 12%, transparent);
}

.log .cmd {
  color: var(--p-text-muted-color);
}

.log .alert .cost {
  color: var(--p-text-muted-color);
}

.log .alert.resubscribe {
  --event: var(--p-primary-color);
}

.log .alert.redemption {
  --event: var(--p-red-400);
}

.log .alert.raid {
  --event: var(--p-blue-400);
}

.dock-new {
  position: absolute;
  left: 50%;
  bottom: 0.75rem;
  transform: translateX(-50%);
  padding: 0.375rem 0.875rem;
  border: 0;
  border-radius: 999px;
  background: var(--p-primary-color);
  color: var(--p-primary-contrast-color);
  font: inherit;
  font-size: 0.8125rem;
  font-weight: 600;
  white-space: nowrap;
  cursor: pointer;
}

.shared {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
