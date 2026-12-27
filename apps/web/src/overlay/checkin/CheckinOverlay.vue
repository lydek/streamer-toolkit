<template>
  <!-- Viewer text is rendered through Vue's text interpolation only, never as HTML. -->
  <div
    v-if="card"
    :key="key"
    ref="cardEl"
    class="card"
    :class="[{ full: card.full }, card.style && [`preset-${card.style.preset}`, `anim-${card.style.animation}`]]"
    :style="look"
    data-checkin-card
  >
    <img v-if="avatar" class="avatar" :src="avatar" alt="" referrerpolicy="no-referrer" />
    <div class="body">
      <div class="name">{{ card.title ?? card.userName }}</div>
      <ol class="slots" :aria-label="`${card.stamps}/${card.slots}`">
        <li v-for="n in card.slots" :key="n" :class="{ stamped: n <= card.stamps, latest: n === card.stamps }" />
      </ol>
      <div class="count">
        {{ card.stamps }}/{{ card.slots }}<span class="total">{{
          card.description ?? t('overlay.checkin.total', { n: card.total })
        }}</span>
      </div>
      <div v-if="card.full" class="banner">{{ t('overlay.checkin.full') }}</div>
    </div>
  </div>
  <!-- An animation pack's markup is mounted here (see pack.ts); viewer text goes in as text only. -->
  <div ref="packHost" data-checkin-pack></div>
</template>

<script setup lang="ts">
import { followAppearance } from '../appearance'
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { components } from '../../api/schema'
import { type Incoming, stopsStage } from '../chat/chat'
import { connectOverlaySocket } from '../socket'
import { stylesheetsLoaded } from '../chat/template'
import { playSound, playTimeline, stopSounds } from '../sound'
import { twitchImage } from './checkin'
import { type CardPack, fillPack, loadPack, packOf, paintCard } from './pack'

type Stamped = components['schemas']['CheckinStampedPayload']

// How long a pack's card waits for the pack's stylesheets before it shows anyway.
const PACK_CSS_MS = 1000
// `?preview`: the card style page's live preview (see onPreviewMessage).
const preview = new URLSearchParams(location.search).has('preview')
// A day: longer than anyone keeps the card style page open.
const PREVIEW_HOLD_MS = 86_400_000
const { t } = useI18n()
const card = shallowRef<Stamped>()
// A new key restarts the animations when the next card replaces the current one.
const key = ref(0)
const cardEl = ref<HTMLElement>()
const avatar = computed(() => (card.value?.avatarUrl ? twitchImage(card.value.avatarUrl) : undefined))
// The text follows the card color, never the overlay theme, so it keeps WCAG AA contrast under every theme.
const DARK_CARD = { '--card-fg': '#fff' }
// In between, neither the gold nor the brown banner reads, and only black text reaches 4.5:1.
const MID_CARD = { '--card-fg': '#000', '--card-banner': '#000', '--card-shadow': 'none' }
// 手帳's paper, or any light color picked.
const LIGHT_CARD = { '--card-fg': '#1f1a17', '--card-banner': '#7a5200', '--card-shadow': 'none' }
/** The text variables for a `#rrggbb` card color, by its relative luminance. */
function textColors(hex: string) {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex)
  if (!m) return {}
  const [r, g, b] = m.slice(1).map((h) => {
    const c = parseInt(h, 16) / 255
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  })
  const luminance = 0.2126 * r! + 0.7152 * g! + 0.0722 * b!
  // 0.179: black and white contrast equally. 0.41: the brown banner reaches 3:1.
  return luminance <= 0.179 ? DARK_CARD : luminance < 0.41 ? MID_CARD : LIGHT_CARD
}
/** The card's style as CSS variables; images come from the Host's own `/checkin/` route only. */
const look = computed(() => {
  const c = card.value
  if (!c) return {}
  const vars: Record<string, string> = { '--duration': `${c.durationMs}ms` }
  const s = c.style
  if (!s) return vars
  const image = (url: string | null) => (url && url.startsWith('/checkin/') ? `url("${url}")` : 'none')
  return {
    ...vars,
    '--card-bg': s.backgroundColor,
    ...textColors(s.backgroundColor),
    '--card-image': image(s.backgroundUrl),
    '--stamp': s.stampColor,
    '--stamp-image': image(s.stampUrl),
    '--per-row': String(s.perRow),
  }
})
/** Shrinks a card too big for the overlay's box (OBS suggests 800 × 400), so all of it shows. */
function fit() {
  const el = cardEl.value
  if (!el) return
  el.style.zoom = ''
  // 32: the card's 1rem margins, which shrink with it.
  const zoom = Math.min(innerWidth / (el.offsetWidth + 32), innerHeight / (el.offsetHeight + 32))
  // A source squeezed to nothing (0 × 0) keeps the card as it is.
  if (zoom > 0 && zoom < 1) el.style.zoom = String(zoom)
}
watch(card, fit, { flush: 'post' })
let lastSeq = 0
let hide: ReturnType<typeof setTimeout> | undefined
const packHost = ref<HTMLElement>()
/** The pack mounted now; loaded again on every card, so an edited or removed pack shows on the next card. */
let pack: CardPack | undefined
// Bumped by every card and by a stop, so a pack still loading never shows an old card.
let generation = 0
// `?preview`: the message id and pack of the card on screen; the same id again is an edit, shown in place.
let shownId: string | undefined
let shownPack: string | undefined

/** Shows one card for its duration with its sound; the Host paces them, so a new one only replaces a stale one. */
async function show(p: Stamped, messageId?: string) {
  // A preview's card (built-in or pack) never reaches its leave animation, so it stays while the style is edited.
  if (preview) p = { ...p, durationMs: PREVIEW_HOLD_MS }
  clearTimeout(hide)
  const mine = ++generation
  const id = packOf(p.style?.preset)
  if (preview && messageId === shownId && id === shownPack) {
    // Same elements, so no animation starts over. A card that was cleared or is still loading is shown afresh.
    if (!id && card.value) return void (card.value = p)
    if (id && pack?.stage.childElementCount) return paintCard(pack.stage, p)
  }
  clearCards()
  const parsed = id ? await loadPack(id) : null
  if (mine !== generation) return
  if (id && parsed && packHost.value) {
    // Each load tags the pack's files with a new revision, so its stylesheets are fetched again: the new copy stays
    // hidden next to the old one until they are in, so the card never flashes unstyled.
    const box = document.createElement('div')
    // Inline, so no rule in the old copy's stylesheets can show it early.
    box.style.display = 'none'
    box.append(...parsed.nodes)
    packHost.value.append(box)
    await stylesheetsLoaded(box, PACK_CSS_MS)
    if (mine !== generation || !packHost.value) return box.remove()
    box.style.removeProperty('display')
    packHost.value.replaceChildren(box)
    pack = parsed
    pack.stage.replaceChildren(fillPack(pack.item, p))
  } else {
    // No pack, or it is gone or broken: the built-in card, without the last pack's markup and styles.
    packHost.value?.replaceChildren()
    pack = undefined
    card.value = p
    key.value++
  }
  shownId = messageId
  shownPack = id
  // A preview keeps its card on screen, silently.
  if (preview) return
  hide = setTimeout(clearCards, p.durationMs)
  if (p.sound && 'timeline' in p.sound) playTimeline(p.sound.timeline)
  else if (p.sound) playSound(p.sound.url, p.sound.volume)
}

function clearCards() {
  card.value = undefined
  pack?.stage.replaceChildren()
}

// Theme and text size from 畫面工具 (built-in look only).
const appearance = followAppearance()

function receive(msg: Incoming) {
  appearance(msg)
  // A new text size changes the card's size.
  fit()
  if (msg.type === 'snapshot') {
    // Cards are never in snapshots, so none replays after a reconnect.
    lastSeq = msg.seq
  } else if ((stopsStage(msg, 'checkin') || msg.type === 'checkin.hidden') && msg.seq > lastSeq) {
    // Emergency stop, skip or 隱藏畫面卡片: the card and its sound go away at once.
    lastSeq = msg.seq
    clearTimeout(hide)
    generation++
    clearCards()
    stopSounds()
  } else if (msg.type === 'checkin.stamped' && msg.seq > lastSeq) {
    lastSeq = msg.seq
    void show(msg.payload, msg.id)
  }
}

// `?preview`: in a sandbox="allow-scripts" iframe its origin is `null`, so it cannot reach the Host's WebSocket;
// the admin window posts the messages instead (docs/architecture.md §5). location.origin is still the page URL's
// origin, which is the admin window's.
function onPreviewMessage(e: MessageEvent) {
  if (e.source === window.parent && e.origin === location.origin) receive(e.data as Incoming)
}

window.addEventListener('resize', fit)
if (preview) window.addEventListener('message', onPreviewMessage)
const stop = preview ? undefined : connectOverlaySocket<Incoming>('checkin', receive)
onBeforeUnmount(() => {
  stop?.()
  // A pack still loading shows nothing and plays nothing after the overlay is gone.
  generation++
  clearTimeout(hide)
  window.removeEventListener('resize', fit)
  window.removeEventListener('message', onPreviewMessage)
})

defineExpose({ receive })
</script>

<style>
html,
body {
  margin: 0;
  background: transparent;
}
</style>

<style scoped>
.card {
  display: flex;
  align-items: center;
  gap: 1rem;
  width: fit-content;
  max-width: calc(100vw - 2rem);
  /* A row of stamps wider than the box widens the card instead of spilling out of it; fit() then shrinks it. */
  min-width: min-content;
  margin: 1rem;
  padding: 1rem 1.25rem;
  border-radius: 12px;
  /* The card style's color and image win over the overlay theme's background; the theme colors an unstyled card. */
  background: var(--card-image, none) center / cover no-repeat, var(--card-bg, var(--ov-bg, rgb(24 22 36 / 0.92)));
  color: var(--card-fg, var(--ov-fg, #fff));
  font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif;
  text-shadow: var(--card-shadow, var(--ov-shadow, 0 1px 2px rgb(0 0 0 / 0.6)));
  animation:
    enter 300ms ease-out,
    leave 300ms ease-in calc(var(--duration) - 300ms) forwards;
}

.avatar {
  width: 72px;
  height: 72px;
  border-radius: 50%;
  flex: none;
}

.body {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  min-width: 0;
}

.name {
  font-size: calc(1.5rem * var(--ov-scale, 1));
  font-weight: 700;
  overflow-wrap: anywhere;
}

.slots {
  display: grid;
  grid-template-columns: repeat(var(--per-row, 10), 1.5rem);
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.slots li {
  /* The border counts inside the size: a shrunk card's border stays at least a pixel, and must not make it taller. */
  box-sizing: border-box;
  width: calc(1.5rem + 4px);
  height: calc(1.5rem + 4px);
  border: 2px solid var(--stamp, var(--ov-accent, #d8b7ff));
  border-radius: 50%;
}

.slots li.stamped {
  background: var(--stamp-image, none) center / contain no-repeat, var(--stamp, var(--ov-accent, #d8b7ff));
}

.slots li.latest {
  animation: stamp 500ms cubic-bezier(0.3, 1.6, 0.6, 1) 200ms both;
}

.count {
  font-size: calc(1.125rem * var(--ov-scale, 1));
}

.total {
  margin-inline-start: 0.75rem;
}

.full {
  outline: 3px solid #ffd76a;
  animation:
    enter 300ms ease-out,
    glow 900ms ease-in-out 300ms 3,
    leave 300ms ease-in calc(var(--duration) - 300ms) forwards;
}

.full .slots li {
  border-color: #ffd76a;
  background: #ffd76a;
}

.banner {
  font-size: calc(1.25rem * var(--ov-scale, 1));
  font-weight: 700;
  color: var(--card-banner, #ffd76a);
}

@keyframes enter {
  from {
    opacity: 0;
    transform: translateY(1rem);
  }
}

/* The card style's entry animation; slide is the default above, and a full card keeps its glow. */
.anim-fade:not(.full) {
  animation-name: fade-in, leave;
}

.anim-pop:not(.full) {
  animation-name: pop-in, leave;
}

.anim-none:not(.full) {
  animation-name: none, leave;
}

/* 沒有動畫: the stamp and a full card's glow stay still too; only the leave at the end is kept. */
.anim-none.full {
  animation-name: none, none, leave;
}

.anim-none .slots li.latest {
  animation: none;
}

@keyframes fade-in {
  from {
    opacity: 0;
  }
}

@keyframes pop-in {
  from {
    opacity: 0;
    transform: scale(0.6);
  }
}

/* 手帳: a paper page with ruled lines and a dashed edge. */
.preset-journal {
  border: 2px dashed rgb(0 0 0 / 25%);
  font-family: 'Segoe Print', 'Microsoft JhengHei', serif;
  text-shadow: none;
  background-image: var(--card-image, none),
    repeating-linear-gradient(transparent 0 1.4rem, rgb(0 0 0 / 8%) 1.4rem 1.5rem);
}

@keyframes leave {
  to {
    opacity: 0;
    transform: translateY(1rem);
  }
}

@keyframes stamp {
  from {
    transform: scale(2.2);
    opacity: 0;
  }
}

@keyframes glow {
  50% {
    box-shadow: 0 0 1.5rem 0.5rem rgb(255 215 106 / 0.7);
  }
}

@media (prefers-reduced-motion: reduce) {
  .card,
  .full,
  .slots li.latest {
    animation: none;
  }
}
</style>
