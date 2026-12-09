import { describe, expect, it, vi } from 'vitest'
import { FEATURES, type Feature, hiddenPages, isOn, reloadModules, shareModules, turnOffPlan, turnOnPlan, useModules } from './features'
import { client } from './api'
import { GROUPS } from './tabs'

const mod = (id: string, enabled: boolean) => ({ id, enabled, closed: false })

describe('FEATURES', () => {
  it('owns every tab page exactly once, in the group the tab is in', () => {
    const owner = new Map<string, Feature>()
    for (const f of FEATURES) for (const p of f.pages) {
      expect(owner.has(p), p).toBe(false)
      owner.set(p, f)
    }
    for (const g of GROUPS) for (const p of g.pages) expect(owner.get(p.path)?.group, p.path).toBe(g.id)
    expect(owner.size).toBe(GROUPS.flatMap((g) => g.pages).length)
  })

  it('only depends on features that exist', () => {
    const ids = new Set(FEATURES.map((f) => f.id))
    for (const f of FEATURES) for (const d of [...(f.requires ?? []), ...(f.affects ?? [])]) expect(ids.has(d), `${f.id} → ${d}`).toBe(true)
  })
})

describe('isOn', () => {
  const chat = FEATURES.find((f) => f.id === 'chat')!
  it('follows the module of a built feature', () => {
    expect(isOn(chat, [mod('chat', true)])).toBe(true)
    expect(isOn(chat, [mod('chat', false)])).toBe(false)
  })
  it('is always on for home and never on for a feature not built yet', () => {
    expect(isOn(FEATURES.find((f) => f.id === 'home')!, [])).toBe(true)
    expect(isOn(FEATURES.find((f) => f.id === 'singingBooth')!, [])).toBe(false)
  })
})

// Fixture features: no built feature has dependencies or scopes yet.
const A: Feature = { id: 'a', group: 'g', icon: '', pages: ['/a'], scopes: ['x:read', 'x:write'] }
const B: Feature = { id: 'b', group: 'g', icon: '', pages: ['/b'], requires: ['a'] }
const C: Feature = { id: 'c', group: 'g', icon: '', pages: ['/c'], affects: ['b'] }
const ALL = [A, B, C]

describe('turnOnPlan', () => {
  it('asks to turn on what it requires, and for scopes not granted yet', () => {
    const plan = turnOnPlan(B, () => false, new Set(), ALL)
    expect(plan.requires.map((f) => f.id)).toEqual(['a'])
    expect(turnOnPlan(A, () => false, new Set(['x:read']), ALL).scopes).toEqual(['x:write'])
  })
  it('turning on 推薦頻道 asks for the shoutout permission', () => {
    const shoutouts = FEATURES.find((f) => f.id === 'shoutouts')!
    expect(turnOnPlan(shoutouts, () => true, new Set()).scopes).toEqual(['moderator:manage:shoutouts'])
  })
  it('needs nothing once requirements are on and scopes granted', () => {
    expect(turnOnPlan(B, (f) => f.id === 'a', new Set(), ALL)).toEqual({ requires: [], scopes: [] })
    expect(turnOnPlan(A, () => false, new Set(['x:read', 'x:write']), ALL).scopes).toEqual([])
  })
})

describe('turnOffPlan', () => {
  it('takes along the features that require it and lists the ones it affects', () => {
    expect(turnOffPlan(A, () => true, ALL).dependents.map((f) => f.id)).toEqual(['b'])
    expect(turnOffPlan(C, () => true, ALL).affected.map((f) => f.id)).toEqual(['b'])
  })
  it('ignores features that are already off', () => {
    expect(turnOffPlan(A, (f) => f.id !== 'b', ALL)).toEqual({ dependents: [], affected: [] })
  })
})

describe('hiddenPages', () => {
  it('hides the pages of built features that are off, never unbuilt ones', () => {
    const hidden = hiddenPages([mod('chat', false), mod('alerts', true)])
    expect([...hidden].sort()).toEqual(['/chat', '/chat-log', '/chat-window'])
  })
  it('hides nothing for modules not listed, e.g. before they load', () => {
    expect(hiddenPages([]).size).toBe(0)
  })
})

describe('hiddenPages', () => {
  it('keeps 兌換時播放 while sounds or media are on, and hides it once both are off', () => {
    const states = (off: string[]) => ['sound', 'media'].map((id) => ({ id, enabled: !off.includes(id), closed: false }))
    expect(hiddenPages(states(['sound'])).has('/reward-playback')).toBe(false)
    expect(hiddenPages(states(['media'])).has('/reward-playback')).toBe(false)
    expect(hiddenPages(states(['sound', 'media'])).has('/reward-playback')).toBe(true)
    expect(hiddenPages(states(['sound'])).has('/sounds')).toBe(true)
  })
})

describe('unused services', () => {
  it('lock a feature that needs the service itself or through a feature it requires', async () => {
    const { FEATURES, unusedBy } = await import('./features')
    const f = (id: string) => FEATURES.find((x) => x.id === id)!
    expect(unusedBy(f('chat'), ['twitch'])).toEqual(['twitch'])
    // 練唱台 needs 點歌, which needs Twitch.
    expect(unusedBy(f('singingBooth'), ['twitch'])).toEqual(['twitch'])
    expect(unusedBy(f('chat'), ['obs'])).toEqual([])
    expect(unusedBy(f('counters'), ['twitch', 'obs'])).toEqual([])
  })

  it("hide the pages of what they lock, always-on ones included", async () => {
    const { hiddenPages } = await import('./features')
    const hidden = hiddenPages([{ id: 'scene', enabled: true, closed: false }], undefined, ['obs'])
    expect(hidden.has('/scenes')).toBe(true)
    expect(hidden.has('/obs-sources')).toBe(true)
    expect(hiddenPages([{ id: 'scene', enabled: true, closed: false }]).has('/scenes')).toBe(false)
  })
})

describe('shared module states', () => {
  it('keep the newest list when reads answer out of order or a list is handed over', async () => {
    const answers: ((data: unknown) => void)[] = []
    const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
    const FAIL = Symbol('fail')
    // Other reads (the services in use) answer at once; module reads wait for the test.
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      path === '/api/admin/modules'
        ? new Promise((resolve) => answers.push((data) => resolve(data === FAIL ? { error: { code: 'x' }, response: new Response(null, { status: 500 }) } : ok(data))))
        : Promise.resolve(ok(undefined))) as never)
    const list = (enabled: boolean) => [{ id: 'chat', enabled, closed: false }]
    const settle = () => new Promise((r) => setTimeout(r))
    try {
      const { modules } = useModules() // the first read
      const second = reloadModules()
      answers[1](list(true))
      await second
      answers[0](list(false))
      await settle()
      expect(modules.value, 'an older read answering late').toEqual(list(true))
      const third = reloadModules()
      shareModules(list(false))
      answers[2](list(true))
      await third
      expect(modules.value, 'a read sent before a list was handed over').toEqual(list(false))
      const older = reloadModules()
      const newer = reloadModules().catch(() => {})
      answers[4](FAIL)
      await newer
      answers[3](list(true))
      await older
      expect(modules.value, 'an older read when a newer one failed').toEqual(list(true))
    } finally {
      vi.restoreAllMocks()
    }
  })
})
