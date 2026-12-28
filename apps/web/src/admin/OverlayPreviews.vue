<template>
  <!-- Every built-in overlay that takes the theme and text size, live; then the ones that do not. -->
  <ul class="previews" :aria-label="t('screenTools.appearance.previews')">
    <li v-for="o in shown" :key="o.id">
      <figure>
        <!-- Overlays never render in the admin window: a sandbox of origin `null`, fed by postMessage. -->
        <div class="stage">
          <iframe
            sandbox="allow-scripts"
            loading="lazy"
            tabindex="-1"
            :src="`/overlay/${o.id}/?preview${o.template ? `&template=${o.template}` : ''}`"
            :title="name(o.id)"
            :class="{ inset: !('fills' in o) }"
            :style="{ '--w': `${o.width}px` }"
            @load="load($event.target as HTMLIFrameElement)"
          ></iframe>
        </div>
        <figcaption>{{ name(o.id) }}</figcaption>
      </figure>
    </li>
  </ul>

  <section class="unaffected" aria-labelledby="unaffected-heading">
    <h3 id="unaffected-heading">{{ t('screenTools.appearance.unaffected') }}</h3>
    <ul>
      <li v-for="u in unaffected" :key="u.to">
        <RouterLink :to="u.to">{{ u.label }}</RouterLink>
      </li>
    </ul>
  </section>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from './api'
import { previewCard } from './cardStyle'
import type { Appearance } from '../overlay/appearance'

const props = defineProps<{ appearance: Appearance }>()
const { t } = useI18n()

/** The width each overlay is laid out at before it is scaled into its tile. */
const OVERLAYS = [
  { id: 'chat', width: 400 },
  { id: 'alerts', width: 480, fills: true },
  { id: 'checkin', width: 320 },
  { id: 'leaderboard', width: 360 },
  { id: 'songs', width: 400 },
  { id: 'polls', width: 440 },
  { id: 'break', width: 960, fills: true },
  { id: 'warnings', width: 320 },
  { id: 'counter', width: 320 },
  { id: 'marathon', width: 320 },
] as const
type Id = (typeof OVERLAYS)[number]['id']

// The leaderboard has no name among the browser sources': those are one per board.
const name = (id: Id) => t(id === 'leaderboard' ? 'pages.leaderboard.name' : `obsSources.names.${id}`)

// The templates in use. The streamer's own chat template never takes the theme; a broken one shows the default.
const chat = ref<string>()
const alerts = ref<string>()
const customChat = computed(() => chat.value === 'custom')
const cardStyle = shallowRef<Schemas['CardStyleBody']>()

const shown = computed(() =>
  OVERLAYS.flatMap((o): { id: Id; width: number; template?: string }[] => {
    if (o.id !== 'chat' && o.id !== 'alerts') return [o]
    const template = o.id === 'chat' ? chat.value : alerts.value
    return template && template !== 'custom' ? [{ ...o, template }] : []
  }),
)

const unaffected = computed(() => [
  { to: '/credits', label: t('pages.credits.name') },
  { to: '/mic-avatar', label: t('pages.micAvatar.name') },
  { to: '/chat-window', label: t('pages.chatWindow.name') },
  {
    to: '/chat',
    label: customChat.value ? t('screenTools.appearance.customChat') : t('screenTools.appearance.custom'),
  },
])

// Only the sandboxed frames that have loaded; a removed one drops out with its window.
const frames = new Set<HTMLIFrameElement>()
let seq = 0

// The iframes' origin is `null`, which no targetOrigin can name; what goes in is sample data only.
function post(frame: HTMLIFrameElement, message: unknown) {
  frame.contentWindow?.postMessage(message, '*')
}

/** One set of samples for every frame: each overlay reads its own and ignores the rest. */
function samples(): unknown[] {
  const now = Date.now()
  const at = (ms: number) => new Date(now + ms).toISOString()
  const s = (key: string) => t(`screenTools.appearance.sample.${key}`)
  const viewer = t('preview.sample.viewer')
  const message = (n: number, userName: string, color: string | null, text: string) => ({
    id: `sample-${n}`,
    type: 'chat.message',
    version: 1,
    seq: 0,
    occurredAt: at(0),
    source: 'simulation',
    payload: { userId: `sample-${n}`, userLogin: `sample${n}`, userName, color, text, fragments: [], badges: [], twitchBadges: [], highlighted: false },
  })
  const snapshot = {
    type: 'snapshot',
    version: 1,
    seq: ++seq,
    payload: {
      'chat.message': [
        message(1, viewer, '#1E90FF', t('preview.sample.first')),
        message(2, t('preview.sample.someone'), null, t('preview.sample.second')),
      ],
      'chat.removed': [],
      'obs.status': [],
      'obs.state': [],
      'presentation.queue': [],
      'stream.status': [],
      'bgm.player': [],
      'clip.state': [],
      'counter.values': [{ payload: { counters: [{ id: 'sample', name: s('counter'), value: 12 }] } }],
      'counter.marathon': [
        { occurredAt: at(0), payload: { running: false, paused: true, live: true, remainingMs: 5_025_000, maxHours: 12, subMinutes: 5, bitsMinutes: 1 } },
      ],
      'screen.break': [{ payload: { shown: true, mode: 'minutes', minutes: 10, untilTime: '21:30', endsAt: at(600_000), text: s('break'), endText: '' } }],
      'screen.warnings': [
        { payload: { chatOverlay: true, chatOverlayDown: true, mic: true, micMissing: false, micSeconds: 30, micMutedSince: at(-60_000), twitch: false, twitchDown: false } },
      ],
      'screen.appearance': [{ payload: props.appearance }],
      'leaderboard.update': [
        {
          payload: {
            boards: [
              {
                board: 'chat',
                period: 'stream',
                entries: [
                  { name: viewer, value: 128 },
                  { name: t('preview.sample.someone'), value: 64 },
                  { name: t('preview.sample.streamer'), value: 32 },
                ],
              },
            ],
          },
        },
      ],
      'twitch.contest': [
        {
          payload: {
            prediction: null,
            poll: {
              id: 'sample',
              status: 'active',
              title: s('poll'),
              endsAt: at(90_000),
              choices: [
                { id: 'a', title: s('pollA'), votes: 7 },
                { id: 'b', title: s('pollB'), votes: 3 },
              ],
            },
          },
        },
      ],
      'songs.queue': [
        {
          payload: {
            singing: { title: t('screenTools.appearance.sampleTitle'), artist: s('artist'), viewer },
            next: [{ title: s('nextSong'), artist: s('artist') }],
          },
        },
      ],
    },
  }
  const alert = {
    id: 'sample-alert',
    type: 'alert',
    version: 1,
    seq: 0,
    occurredAt: at(0),
    source: 'simulation',
    payload: { kind: 'resubscribe', userId: 'sample', userLogin: 'viewer', userName: viewer, tier: 1, months: 12, message: t('alerts.sample'), durationMs: 4000, sound: { kind: 'built_in', volume: 100 } },
  }
  const card = cardStyle.value && {
    id: 'sample-card',
    type: 'checkin.stamped',
    version: 1,
    seq: ++seq,
    occurredAt: at(0),
    source: 'simulation',
    // shortcut: the default 10 slots, not the saved count; read the check-in settings if the grid must match.
    payload: previewCard(cardStyle.value, 10, false),
  }
  return [snapshot, alert, ...(card ? [card] : [])]
}

const start = (frame: HTMLIFrameElement) => samples().forEach((m) => post(frame, m))

function load(frame: HTMLIFrameElement) {
  frames.add(frame)
  start(frame)
}

watch(
  () => `${props.appearance.theme} ${props.appearance.textSize}`,
  () => {
    const message = { id: 'sample-look', type: 'screen.appearance', version: 1, seq: ++seq, occurredAt: new Date().toISOString(), source: 'system', payload: props.appearance }
    for (const frame of frames) {
      if (frame.isConnected) post(frame, message)
      else frames.delete(frame)
    }
  },
)

onMounted(() => {
  // A card style set on the check-in card wins over the theme, so the preview shows the saved one.
  api(client.GET('/api/admin/checkin/card-style'))
    .then((style) => {
      cardStyle.value = style
      frames.forEach(start)
    })
    .catch(() => {})
  api(client.GET('/api/admin/templates/chat'))
    .then((status) => (chat.value = status.error ? 'default' : status.selected))
    .catch(() => (chat.value = 'default'))
  api(client.GET('/api/admin/templates/alerts'))
    .then((status) => (alerts.value = status.selected))
    .catch(() => (alerts.value = 'default'))
})
</script>

<style scoped>
.previews {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(14rem, 100%), 1fr));
  gap: 0.75rem;
  margin: 1rem 0 0;
  padding: 0;
  list-style: none;
}

figure {
  display: grid;
  gap: 0.375rem;
  margin: 0;
}

/* Stands for the stream behind the overlay, so it does not follow the admin's look: light and dark text both read. */
.stage {
  position: relative;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border-radius: 6px;
  background: #5f6673;
  container-type: inline-size;
}

/* Laid out at --w, then scaled to the tile's width (tan(atan2()) divides two lengths). */
iframe {
  position: absolute;
  top: 0;
  left: 0;
  width: var(--w);
  height: calc(var(--w) * 0.625);
  border: 0;
  /* A dark admin would otherwise get an opaque white backdrop behind the overlay's transparent page. */
  color-scheme: light;
  pointer-events: none;
  transform: scale(tan(atan2(100cqw, var(--w))));
  transform-origin: top left;
}

/* The ones that draw from their corner stand off it, as a source placed on a scene would. */
iframe.inset {
  top: 4%;
  left: 4%;
}

figcaption {
  font-size: 0.875rem;
}

.unaffected {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.5rem 1rem;
  margin-top: 1rem;
  padding-top: 0.75rem;
  border-top: 1px solid var(--p-surface-800);
}

h3 {
  margin: 0;
  font-size: 0.875rem;
  color: var(--p-text-muted-color);
}

.unaffected ul {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1.25rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.unaffected a {
  display: inline-block;
  padding: 0.25rem 0;
  color: var(--p-text-color);
}
</style>
