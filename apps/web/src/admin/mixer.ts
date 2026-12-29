import { type EffectScope, computed, effectScope, onScopeDispose, readonly, ref, shallowRef, watch, type Ref } from 'vue'
import limits from '../api/limits.json'
import { type Schemas, api, client } from './api'
import { useLiveEvents } from './liveState'
import { WS_RETRY_MS } from '../overlay/socket'

type State = Schemas['StreamingState']
type Input = Schemas['Input']

/*
 * 音訊混音: which scene it shows and which inputs that scene has. Volume, mute and monitoring belong to the input
 * (every scene), so a scene only decides where an input is listed.
 */

/** The pick that follows the preview scene in studio mode; anything but these two is a scene name. */
export const FOLLOW_PREVIEW = '\u0000preview'
/** The pick that follows the live scene. Never '': OpenVue's Select shows '' as nothing picked. */
export const FOLLOW_LIVE = '\u0000live'

/** The mixer's pick, kept while the admin window is open: a picked scene sticks until 「跟著直播中」 is picked again. */
const picked = ref(FOLLOW_LIVE)
export const mixPick = computed(() => picked.value)
export const setMixPick = (next: string) => {
  picked.value = next
}

/** The scene shown for `pick`: the live one, unless the picked scene (or the preview, in studio mode) exists. */
export function mixScene(state: State, pick: string): string | undefined {
  if (pick === FOLLOW_PREVIEW) return (state.studioMode && state.preview) || state.scene || undefined
  if (pick && state.scenes.some((s) => s.name === pick)) return pick
  return state.scene ?? undefined
}

/** In the scene: a global audio device, or an input the scene contains (heard or not). */
export const inScene = (input: Input, scene: string | undefined) => !!input.global || (!!scene && !!input.scenes?.includes(scene))

/** The scene's inputs, then the rest; each input once, in OBS's order. */
export function mixSections(state: State, scene: string | undefined) {
  return {
    on: state.inputs.filter((i) => inScene(i, scene)),
    off: state.inputs.filter((i) => !inScene(i, scene)),
  }
}

/**
 * Each source's kind as the scenes' items name it, groups' items included. An input that is no scene item (OBS's
 * global audio devices) has none.
 */
export function sourceKinds(state: State): Map<string, string> {
  const kinds = new Map<string, string>()
  const add = (items: Schemas['SceneItem'][]) => {
    for (const i of items) {
      kinds.set(i.source, i.kind)
      add(i.children ?? [])
    }
  }
  for (const s of state.scenes) add(s.items)
  return kinds
}

/** OBS's −∞ as it is stored: silent. */
export const DB_SILENT = limits.modes.volumeDbMin
/** The most gain OBS takes (its advanced audio properties). */
export const DB_MAX = limits.modes.volumeDbMax
/** The fader's top position; the top is 0 dB, as on OBS's own fader. */
export const FADER_TOP = 1000
/** The lowest position: OBS's curve is at -100 dB there, so every step above it is a level of its own. */
export const FADER_BOTTOM = Math.floor(FADER_TOP * 10 ** (DB_SILENT / 60))

/**
 * OBS's fader curve: a position is the cube root of the amplitude, so dB = 60·log10(position). Kept to 0.01 dB: any
 * coarser and neighbouring positions near the top would be one level, with the arrow keys stuck on it.
 */
export const posToDb = (pos: number) => (pos <= FADER_BOTTOM ? DB_SILENT : Math.round(6000 * Math.log10(pos / FADER_TOP)) / 100)

/** The thumb's position for a level; one above 0 dB stays at the top. */
export const dbToPos = (db: number) => (db <= DB_SILENT ? FADER_BOTTOM : Math.round(FADER_TOP * Math.min(1, 10 ** (db / 60))))

/** A typed level, kept within what OBS takes; undefined when it is not a number. */
export function parseDb(text: string) {
  // NFKC: a Chinese input method may type full-width digits and signs.
  const v = text.normalize('NFKC').trim().replace(/−/g, '-').replace(/\s*db$/i, '')
  if (/^-(∞|inf)$/i.test(v)) return DB_SILENT
  const n = Number(v)
  return v === '' || !Number.isFinite(n) ? undefined : Math.round(Math.min(DB_MAX, Math.max(DB_SILENT, n)) * 10) / 10
}

/**
 * The inputs' latest peak levels (dB) while `active` and the window shows, pushed by the Host as `obs.meters` (at
 * most 10 a second) on an admin socket of its own that subscribes after every (re)connect; empty otherwise. Closing
 * that socket (hidden, switched off, or the window going away) ends the Host's forwarding.
 */
export function useMeters(active: Ref<boolean>) {
  const meters = shallowRef(new Map<string, number>())
  const shown = ref(!document.hidden)
  const onVisibility = () => (shown.value = !document.hidden)
  document.addEventListener('visibilitychange', onVisibility)
  let scope: EffectScope | undefined
  const stop = () => {
    scope?.stop()
    scope = undefined
    meters.value = new Map()
  }
  watch(
    () => active.value && shown.value,
    (on) => {
      if (!on) return stop()
      if (scope) return
      scope = effectScope()
      scope.run(() => {
        const live = useLiveEvents(
          WS_RETRY_MS,
          (msg) => {
            if (msg.type === 'obs.meters') meters.value = new Map(msg.payload.map((m) => [m.name, m.peakDb]))
          },
          (send) => send(JSON.stringify({ action: 'subscribe', topic: 'obs.meters' })),
        )
        // Lost: no levels until the reconnect brings new ones.
        watch(() => live.value.status, (status) => status === 'failed' && (meters.value = new Map()))
      })
    },
    { immediate: true },
  )
  onScopeDispose(() => {
    document.removeEventListener('visibilitychange', onVisibility)
    stop()
  })
  return meters
}

// The input chosen as the mic, shared by the page and the home tile; loaded on first use.
const mic = ref<string | null>()
let micLoading: Promise<void> | undefined

/** The input chosen as the mic: `undefined` while loading, `null` when none is chosen (it is never guessed). */
export function useMic() {
  micLoading ??= api(client.GET('/api/admin/mixer/mic'))
    .then((m) => {
      mic.value = m.input ?? null
    })
    .catch(() => {
      micLoading = undefined
    })
  return readonly(mic)
}

/** Saves the mic choice; shown at once, put back if saving fails (the error is thrown on). */
export async function setMic(input: string | null) {
  const before = mic.value
  mic.value = input
  try {
    await api(client.PUT('/api/admin/mixer/mic', { body: { input } }))
  } catch (e) {
    mic.value = before
    throw e
  }
}

/** The meter's floor: its scale is linear dB, apart from the fader's curve. */
const METER_MIN = -60

/** The meter's fill, 0-100 (%) from its floor to 0 dB; empty while muted. */
export const meterFill = (db: number | undefined, muted: boolean) =>
  muted || db === undefined ? 0 : Math.round(Math.min(1, Math.max(0, (db - METER_MIN) / -METER_MIN)) * 100)
