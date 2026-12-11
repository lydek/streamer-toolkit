// 演練: a script "runs" for a few seconds and says so on the admin socket, so the stop bar can be tried.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { publish } from '../../world'

type Schemas = components['schemas']

let running: Schemas['RunningScript'] | null = null
let timer: ReturnType<typeof setTimeout> | undefined

function show(next: Schemas['RunningScript'] | null) {
  clearTimeout(timer)
  running = next
  publish('rehearsal.state', { running } satisfies Schemas['RehearsalPayload'])
}

export const snapshot = () => ({ 'rehearsal.state': running ? [{ payload: { running } }] : [] })

export default {
  '/api/admin/simulate/script': {
    post: (_, body) => {
      try {
        JSON.parse(body.script)
      } catch {
        return new Fail('rehearsal.invalid', 400)
      }
      const ms = 8000
      show({ name: body.name ?? '', ends_at: new Date(Date.now() + ms).toISOString() })
      timer = setTimeout(() => show(null), ms)
      return { duration_ms: ms, steps: 1 }
    },
  },
  '/api/admin/simulate/script/stop': {
    post: () => {
      if (!running) return new Fail('rehearsal.not_running', 404)
      show(null)
    },
  },
} satisfies Handlers
