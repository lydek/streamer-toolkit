// 訂閱馬拉松: 3:42:18 left, as in the old file.
import type { Handlers } from '../../contract'
import { publish } from '../../world'
import type { components } from '../../../src/api/schema'

let state: components['schemas']['MarathonPayload'] = {
  remainingMs: (3 * 3600 + 42 * 60 + 18) * 1000, running: true, paused: false, live: true, subMinutes: 5, bitsMinutes: 1, maxHours: 12,
}
// The time `state.remainingMs` was true at; a running timer counts down from here, as the Host's event does.
let since = Date.now()

const change = (patch: Partial<typeof state>, addMs = 0) => {
  // Fold the time that passed while it ran into the remaining time, so a pause stops there and an add starts from it.
  const now = Date.now()
  // Settled to zero first: time added after it ran out starts from zero, not from the overdue time.
  const left = Math.max(0, Math.max(0, state.remainingMs - (state.running ? now - since : 0)) + addMs)
  since = now
  const next = { ...state, ...patch, remainingMs: left }
  // The Host keeps the time under the cap (max_hours), after an add and after the option changes.
  const remainingMs = Math.min(left, next.maxHours * 3_600_000)
  next.remainingMs = remainingMs
  state = { ...next, running: next.live && !next.paused && remainingMs > 0 }
  publish('counter.marathon', state)
  return state
}

// The timer counts from when the event happened.
export const snapshot = () => ({ 'counter.marathon': [{ occurredAt: new Date(since).toISOString(), payload: state }] })

export default {
  '/api/admin/counters/marathon/add': { post: (_id, body) => change({}, body.minutes * 60_000) },
  '/api/admin/counters/marathon/pause': { post: (_id, body) => change({ paused: body.paused }) },
  '/api/admin/counters/marathon/options': {
    put: (_id, body) => change({ subMinutes: body.sub_minutes, bitsMinutes: body.bits_minutes, maxHours: body.max_hours }),
  },
} satisfies Handlers
