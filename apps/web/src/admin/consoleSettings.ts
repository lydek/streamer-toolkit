// Settings › 遙控台: the console listener (on/off, port) and its paired devices. The device list follows
// `console.devices` from `/ws/admin` (LiveState.consoleDevices), so a device pairing closes the code dialog without
// polling.
import { computed, onBeforeUnmount, ref, watch, type Ref } from 'vue'
import { type Schemas, api, client } from './api'

export const MAX_DEVICES = 10
/** The ports a broadcaster may pick; the Host also refuses the main port. */
export const PORT_MIN = 1024
export const PORT_MAX = 65535

type View = Schemas['ConsoleView']
type Device = Schemas['Device']

/** The URL to paste into OBS: the port it listens on, or the one it will use. Always 127.0.0.1 (localhost is another
 *  cookie jar). */
export function consoleUrl(view: View): string {
  const port = view.status.state === 'listening' ? view.status.port : view.port
  return `http://127.0.0.1:${port}/`
}

/** A typed port, or undefined when it is not a whole number in range. */
export function parsePort(text: string): number | undefined {
  const n = Number(text.trim())
  return Number.isInteger(n) && n >= PORT_MIN && n <= PORT_MAX ? n : undefined
}

/** `1234 5678`: the code as the dialog shows it. */
export const spacedCode = (code: string) => `${code.slice(0, 4)} ${code.slice(4)}`

/** Whole seconds left until `expiresAt`, never below 0. */
export const secondsLeft = (expiresAt: string, now = Date.now()) => Math.max(0, Math.ceil((Date.parse(expiresAt) - now) / 1000))

/** How long ago `at` was, as a message key under settings.console and its count. */
export function ago(at: string, now = Date.now()): [key: 'justNow' | 'minutesAgo' | 'hoursAgo' | 'daysAgo', n: number] {
  const minutes = Math.floor((now - Date.parse(at)) / 60_000)
  if (minutes < 1) return ['justNow', 0]
  if (minutes < 60) return ['minutesAgo', minutes]
  if (minutes < 24 * 60) return ['hoursAgo', Math.floor(minutes / 60)]
  return ['daysAgo', Math.floor(minutes / (24 * 60))]
}

/** `m:ss`. */
export const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`

/**
 * The console's state and actions. `devices` comes from the live stream; a device that shows up while a code is
 * shown is the one that used it (`onPaired`).
 */
export function useConsoleSettings(devices: Readonly<Ref<Device[] | undefined>>, onPaired: (device: Device) => void) {
  const view = ref<View>()
  const loadFailed = ref(false)
  const busy = ref(false)
  const code = ref<Schemas['PairingCode']>()
  const left = ref(0)
  let tick: ReturnType<typeof setInterval> | undefined
  /** Devices known when the code was shown; undefined until the list has arrived, which then is the baseline. */
  let before: Set<string> | undefined
  /** Bumped when the dialog closes: a code asked for before that is voided when it arrives. */
  let closed = 0

  const listening = computed(() => view.value?.status.state === 'listening')
  const full = computed(() => (devices.value?.length ?? 0) >= MAX_DEVICES)

  async function load() {
    try {
      view.value = await api(client.GET('/api/admin/console'))
      loadFailed.value = false
    } catch {
      loadFailed.value = true
    }
  }

  /** Switches it on or off, or moves it (which revokes every device). */
  async function save(enabled: boolean, port: number) {
    busy.value = true
    try {
      view.value = await api(client.PUT('/api/admin/console', { body: { enabled, port } }))
    } finally {
      busy.value = false
    }
  }

  function stopTick() {
    clearInterval(tick)
    tick = undefined
  }

  /** Shows a new code; the one before stops working. */
  async function newCode() {
    const asked = closed
    const next = await api(client.POST('/api/admin/console/pairing'))
    if (asked !== closed) {
      await api(client.DELETE('/api/admin/console/pairing')).catch(() => undefined)
      return
    }
    before = devices.value && new Set(devices.value.map((d) => d.id))
    code.value = next
    left.value = secondsLeft(next.expiresAt)
    stopTick()
    tick = setInterval(() => {
      left.value = secondsLeft(next.expiresAt)
      if (left.value === 0) stopTick()
    }, 1000)
  }

  /** The dialog closed without a pairing: the code is void at once, not in 5 minutes. */
  async function dropCode() {
    closed++
    const shown = code.value
    stopTick()
    code.value = undefined
    if (shown) await api(client.DELETE('/api/admin/console/pairing')).catch(() => undefined)
  }

  watch(devices, (now) => {
    if (!code.value || !now) return
    // The first list after the code was shown says what was there already, not what paired.
    if (!before) {
      before = new Set(now.map((d) => d.id))
      return
    }
    const known = before
    const paired = now.find((d) => !known.has(d.id))
    if (!paired) return
    stopTick()
    code.value = undefined
    onPaired(paired)
  })

  const revoke = (id: string) => api(client.DELETE('/api/admin/console/devices/{id}', { params: { path: { id } } }))
  const revokeAll = () => api(client.DELETE('/api/admin/console/devices'))

  // Leaving the page with a code shown voids it, as closing the dialog does.
  onBeforeUnmount(() => void dropCode())

  return { view, loadFailed, busy, code, left, listening, full, load, save, newCode, dropCode, revoke, revokeAll }
}
