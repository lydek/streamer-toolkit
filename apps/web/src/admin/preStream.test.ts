import { describe, expect, it } from 'vitest'
import type { Schemas } from './api'
import type { LiveState } from './liveState'
import { preStreamChecks, sessionRange, streamStage } from './preStream'

describe('stream stage', () => {
  const summary = (endedAt: string | null, endedSinceLaunch = true): Schemas['StreamSummary'] => ({
    startedAt: '2026-11-18T11:58:00.000Z',
    endedAt,
    endedSinceLaunch,
    peakViewers: 58,
    follows: 3,
    subs: 5,
    bits: 1200,
    raids: 1,
    redemptions: 42,
    chatMessages: 1204,
    firstChats: 8,
    songsSung: 0,
    alerts: 6,
  })

  it('is live while Twitch says so, after a stream that ended this run, and before otherwise', () => {
    expect(streamStage({ state: 'live', startedAt: '2026-11-18T11:58:00.000Z' }, summary(null))).toBe('live')
    expect(streamStage({ state: 'offline' }, summary('2026-11-18T14:39:00.000Z'))).toBe('after')
    expect(streamStage({ state: 'offline' }, summary('2026-11-18T14:39:00.000Z', false))).toBe('before')
    expect(streamStage({ state: 'offline' }, null)).toBe('before')
    expect(streamStage({ state: 'unknown' }, summary('2026-11-18T14:39:00.000Z'))).toBe('before')
    expect(streamStage(undefined, undefined)).toBe('before')
  })

  it('writes a session as day, start–end and length, with the end day when it differs', () => {
    const local = (y: number, mo: number, d: number, h: number, mi: number) => new Date(y, mo - 1, d, h, mi).toISOString()
    expect(sessionRange(local(2026, 11, 18, 19, 58), local(2026, 11, 18, 22, 39))).toBe('11/18 19:58–22:39 · 2:41')
    expect(sessionRange(local(2026, 11, 18, 23, 30), local(2026, 11, 19, 1, 5))).toBe('11/18 23:30–11/19 01:05 · 1:35')
  })
})

describe('pre-stream checks', () => {
  const signedIn = (eventsub: boolean): Schemas['Overview'] => ({
    client_id: 'cid',
    status: { state: 'signed_in', user_id: '42', login: 'me' },
    eventsub_connected: eventsub,
    irc_connected: false, scopes: [],
  })
  const live = (obs: 'connected' | 'reconnecting'): LiveState => ({ status: 'open', lastSeq: 1, obs: { state: obs, reason: null } })
  const modules: Schemas['ModuleState'][] = [
    { id: 'chat', enabled: true, closed: false },
    { id: 'alerts', enabled: true, closed: false },
    { id: 'checkin', enabled: false, closed: false },
    { id: 'redemption', enabled: true, closed: false },
    { id: 'bgm', enabled: true, closed: false },
    // Optional on screen: never a check.
    { id: 'counter', enabled: true, closed: false },
  ]
  const overlays = { chat: 1, alerts: 0, checkin: 0, sound: 0, bgm: 1, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, songs: 0, 'mic-avatar': 0, other: 1 }

  it('lists Twitch, EventSub, OBS and the overlay of each enabled feature, with where to fix them', () => {
    expect(preStreamChecks(signedIn(true), live('connected'), modules, overlays)).toEqual([
      // Both fine: one line.
      { id: 'twitchAndEventsub', ok: true, fix: '/settings/connections#twitch' },
      { id: 'obs', ok: true, fix: '/settings/connections#obs' },
      { id: 'overlay.chat', ok: true, warn: true, fix: '/chat' },
      { id: 'overlay.alerts', ok: false, warn: true, fix: '/alerts' },
      { id: 'overlay.bgm', ok: true, warn: true, fix: '/music' },
    ])
  })

  it('checks the clip overlay once SO is on', () => {
    const withClips = [...modules, { id: 'clips', enabled: true, closed: false }]
    expect(preStreamChecks(signedIn(true), live('connected'), withClips, overlays).at(-1)).toEqual({
      id: 'overlay.clip',
      ok: false,
      warn: true,
      fix: '/shoutouts',
    })
  })

  it('checks the poll overlay once 投票與預測 is on', () => {
    const withPolls = [...modules, { id: 'polls', enabled: true, closed: false }]
    expect(preStreamChecks(signedIn(true), live('connected'), withPolls, { ...overlays, polls: 1 }).at(-1)).toEqual({
      id: 'overlay.polls',
      ok: true,
      warn: true,
      fix: '/polls',
    })
  })

  it('counts nothing as fine before it is known', () => {
    const checks = preStreamChecks(undefined, { status: 'loading', lastSeq: 0 }, undefined, undefined)
    expect(checks.map((c) => [c.id, c.ok])).toEqual([
      ['twitch', false],
      ['eventsub', false],
      ['obs', false],
    ])
    expect(preStreamChecks(signedIn(false), live('reconnecting'), modules, overlays).filter((c) => !c.ok).map((c) => c.id)).toEqual([
      'eventsub',
      'obs',
      'overlay.alerts',
    ])
  })
})

describe('preStreamChecks for services not used', () => {
  it('skips Twitch checks, the OBS check and overlays in OBS for a service the broadcaster does not use', () => {
    const modules = [{ id: 'chat', enabled: true, closed: false }]
    const ids = (unused: ('twitch' | 'obs')[]) => preStreamChecks(undefined, { status: 'open', lastSeq: 0 }, modules, undefined, unused).map((c) => c.id)
    expect(ids([])).toEqual(['twitch', 'eventsub', 'obs', 'overlay.chat'])
    expect(ids(['twitch'])).toEqual(['obs', 'overlay.chat'])
    expect(ids(['obs'])).toEqual(['twitch', 'eventsub'])
  })
})
