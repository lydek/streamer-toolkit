import { describe, expect, it } from 'vitest'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import { NO_EVENTS, isDown, obsLight, twitchLight } from './status'

describe('twitchLight', () => {
  const overview = (status: Schemas['AuthStatus'], client_id = 'abc', eventsub_connected = true): Schemas['Overview'] => ({
    client_id,
    status,
    eventsub_connected,
    irc_connected: false, scopes: [],
  })

  it('maps loading, failure and each sign-in state', () => {
    expect(twitchLight(undefined, false)).toEqual({ state: 'loading', key: 'app.loading' })
    expect(twitchLight(overview({ state: 'signed_in', user_id: '1', login: 'me' }), true).state).toBe('error')
    expect(twitchLight(overview({ state: 'signed_out' }, ''), false).key).toBe('home.status.twitch.setup')
    expect(twitchLight(overview({ state: 'signed_in', user_id: '1', login: 'me' }), false).state).toBe('connected')
    expect(twitchLight(overview({ state: 'pending', user_code: 'X', verification_uri: 'u', expires_at_ms: 0 }), false).state).toBe(
      'reconnecting',
    )
    expect(twitchLight(overview({ state: 'failed', code: 'twitch.unreachable' }), false).state).toBe('error')
    expect(twitchLight(overview({ state: 'failed', code: 'twitch.scopes_missing' }), false)).toEqual({
      state: 'error',
      key: 'home.status.twitch.relogin',
    })
    expect(twitchLight(overview({ state: 'signed_out' }), false).key).toBe('home.status.twitch.signedOut')
  })

  it('is not green while no notification comes, though Twitch is not down', () => {
    const light = twitchLight(overview({ state: 'signed_in', user_id: '1', login: 'me' }, 'abc', false), false)
    expect(light).toEqual({ state: 'reconnecting', key: NO_EVENTS })
    expect(isDown(light)).toBe(false)
  })

  it('has a translation for every key', () => {
    const states: Schemas['AuthStatus'][] = [
      { state: 'signed_in', user_id: '1', login: 'me' },
      { state: 'pending', user_code: 'X', verification_uri: 'u', expires_at_ms: 0 },
      { state: 'failed', code: 'x' },
      { state: 'failed', code: 'twitch.scopes_missing' },
      { state: 'signed_out' },
    ]
    const keys = [
      ...states.map((s) => twitchLight(overview(s), false).key),
      twitchLight(overview({ state: 'signed_out' }, ''), false).key,
      twitchLight(undefined, true).key,
      NO_EVENTS,
      ...(['connected', 'reconnecting', 'error'] as const).map(
        (s) => obsLight({ status: 'open', lastSeq: 0, obs: { state: s, reason: null } }).key,
      ),
    ]
    for (const key of keys) expect(i18n.global.te(key), key).toBe(true)
  })
})

describe('obsLight', () => {
  it('is loading until the snapshot, failed while disconnected', () => {
    expect(obsLight({ status: 'loading', lastSeq: 0 }).state).toBe('loading')
    expect(obsLight({ status: 'open', lastSeq: 1 }).state).toBe('loading')
    expect(obsLight({ status: 'failed', lastSeq: 0 }).key).toBe('home.status.failed')
    expect(obsLight({ status: 'open', lastSeq: 1, obs: { state: 'reconnecting', reason: 'obs.unreachable' } }).state).toBe(
      'reconnecting',
    )
  })
})

describe('isDown', () => {
  it('counts an error or a reconnect as down, but not loading or a lost Host connection', () => {
    expect(isDown({ state: 'error', key: 'home.status.obs.error' })).toBe(true)
    expect(isDown({ state: 'reconnecting', key: 'home.status.obs.reconnecting' })).toBe(true)
    expect(isDown({ state: 'loading', key: 'app.loading' })).toBe(false)
    expect(isDown({ state: 'error', key: 'home.status.failed' })).toBe(false)
    expect(isDown({ state: 'connected', key: 'home.status.connected' })).toBe(false)
  })
})
