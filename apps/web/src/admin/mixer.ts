import { type EffectScope, computed, effectScope, onScopeDispose, ref, shallowRef, watch, type Ref } from 'vue'
import { type Schemas, api, client } from './api'
import { useLiveEvents } from './liveState'

type State = Schemas['StreamingState']
type Input = Schemas['Input']

/*
 * 音訊混音: which scene it shows and which inputs that scene has. Volume, mute and monitoring belong to the input
 * (every scene), so a scene only decides where an input is listed.
 */

/** The pick that follows the preview scene in studio mode; anything but these two is a scene name. */
export const FOLLOW_PREVIEW = '\u0000preview'
/** The pick that follows the live scene. Never '': PrimeVue's Select shows '' as nothing picked. */
export const FOLLOW_LIVE = '\u0000live'

/** The mixer's pick, kept while the admin window is open: a picked scene sticks until 「跟著直播中」 is picked again. */
const pick = ref(FOLLOW_LIVE)
export const mixPick = computed(() => pick.value)
export const setMixPick = (next: string) => {
  pick.value = next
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

/** The fader's floor: at or below it the input is silent (OBS's −∞). */
export const FADER_MIN = -60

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
          2000,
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
  return mic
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

/** The meter's fill, 0-100 (%) from the fader's floor to 0 dB; empty while muted. */
export const meterFill = (db: number | undefined, muted: boolean) =>
  muted || db === undefined ? 0 : Math.round(Math.min(1, Math.max(0, (db - FADER_MIN) / -FADER_MIN)) * 100)
