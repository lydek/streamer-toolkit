import { i18n } from '../../../src/i18n'
import type { Schemas } from '../../../src/admin/api'
import type { LiveState } from '../../../src/admin/liveState'

export type Stage = 'before' | 'live' | 'after'

/**
 * Which stage home shows by itself: live while Twitch says so; after a stream that ended while the Host was running
 * (the summary stays reachable until the next stream starts); before otherwise, signed out included.
 */
export function streamStage(stream: Schemas['StreamStatusPayload'] | undefined, summary: Schemas['StreamSummary'] | null | undefined): Stage {
  if (stream?.state === 'live') return 'live'
  if (stream?.state === 'offline' && summary?.endedAt && summary.endedSinceLaunch) return 'after'
  return 'before'
}

const twoDigits = (n: number) => String(n).padStart(2, '0')
const dayTime = (d: Date) => `${d.getMonth() + 1}/${d.getDate()} ${twoDigits(d.getHours())}:${twoDigits(d.getMinutes())}`

/** `11/18 19:58–22:39 · 2:41` in local time; the end's day shows when it differs. */
export function sessionRange(startedAt: string, endedAt: string): string {
  const start = new Date(startedAt)
  const end = new Date(endedAt)
  const sameDay = start.toDateString() === end.toDateString()
  const endText = sameDay ? `${twoDigits(end.getHours())}:${twoDigits(end.getMinutes())}` : dayTime(end)
  const minutes = Math.max(0, Math.floor((end.getTime() - start.getTime()) / 60000))
  return `${dayTime(start)}–${endText} · ${Math.floor(minutes / 60)}:${twoDigits(minutes % 60)}`
}

/** One pre-stream check: whether it is fine, and where to fix it (a page or a settings section). */
export interface Check {
  id: 'twitch' | 'eventsub' | 'obs' | 'mode' | 'bot' | 'title' | 'songList' | 'songReward' | 'standby' | `overlay.${OverlayKind}`
  ok: boolean
  fix: string
  /** The line itself, when the id has no fixed wording. */
  text?: string
  /** Not ready only warns: the stream works without it. */
  warn?: boolean
  /** The fix link's name instead of 修正. */
  fixLabel?: string
  /** Fixed in place by a button with this name. */
  action?: { label: string; run: () => void }
}

type OverlayKind = 'chat' | 'alerts' | 'checkin' | 'sound' | 'bgm' | 'polls' | 'clip' | 'songs'

/**
 * Each overlay kind, the module that needs it in OBS, and the page with its OBS address. The counter and marathon
 * overlays are left out: they only show numbers on screen, which is optional; counting works without them.
 */
const OVERLAYS: { kind: OverlayKind; module: string; page: string }[] = [
  { kind: 'chat', module: 'chat', page: '/chat' },
  { kind: 'alerts', module: 'alerts', page: '/alerts' },
  { kind: 'checkin', module: 'checkin', page: '/checkin' },
  { kind: 'sound', module: 'sound', page: '/sounds' },
  { kind: 'bgm', module: 'bgm', page: '/music' },
  { kind: 'polls', module: 'polls', page: '/polls' },
  { kind: 'songs', module: 'songs', page: '/songs' },
  { kind: 'clip', module: 'clips', page: '/shoutouts' },
]

/**
 * The pre-stream checklist: Twitch signed in, EventSub connected, OBS connected, and an OBS source open for each
 * enabled feature's overlay. Later features add their own checks here.
 */
export function preStreamChecks(
  overview: Schemas['Overview'] | undefined,
  live: LiveState,
  modules: Schemas['ModuleState'][] | undefined,
  overlays: Schemas['OverlayCounts'] | undefined,
  unused: Schemas['ExternalService'][] = [],
  extra: Check[] = [],
): Check[] {
  const twitch = '/settings/connections#twitch'
  const enabled = new Set((modules ?? []).filter((m) => m.enabled).map((m) => m.id))
  // A service not used is not checked, nor are overlays in OBS while OBS is not used.
  const usesTwitch = !unused.includes('twitch')
  const usesObs = !unused.includes('obs')
  const signedIn = overview?.status.state === 'signed_in'
  const connected = overview?.eventsub_connected === true
  return [
    // Both fine: one line, as the prototype. Otherwise each says what is wrong.
    ...(!usesTwitch
      ? []
      : signedIn && connected
        ? [{ id: 'twitch', ok: true, fix: twitch, text: i18n.global.t('stage.checks.twitchAndEventsub') } satisfies Check]
        : [
            { id: 'twitch', ok: signedIn, fix: twitch },
            { id: 'eventsub', ok: connected, fix: twitch },
          ] satisfies Check[]),
    ...(usesObs ? [{ id: 'obs', ok: live.obs?.state === 'connected', fix: '/settings/connections#obs' } satisfies Check] : []),
    ...extra,
    ...OVERLAYS.filter((o) => usesObs && enabled.has(o.module)).map(
      (o): Check => ({ id: `overlay.${o.kind}`, ok: (overlays?.[o.kind] ?? 0) > 0, fix: o.page }),
    ),
  ]
}
