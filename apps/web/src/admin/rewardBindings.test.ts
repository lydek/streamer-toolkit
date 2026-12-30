import { describe, expect, it } from 'vitest'
import { type Binding, freeKinds, useBindings } from './rewardBindings'

const seed = (id: string): Binding[] =>
  id === 'r1'
    ? [
        { id: 'r1:sound', kind: 'sound', enabled: true, value: 'cheer' },
        { id: 'r1:checkin', kind: 'checkin', enabled: true },
      ]
    : []

describe('a reward’s bound actions', () => {
  it('lists what the pages say is bound, and counts it', () => {
    const b = useBindings(seed)
    expect(b.of('r1').map((x) => x.kind)).toEqual(['sound', 'checkin'])
    expect(b.count('r1')).toBe(2)
    expect(b.count('r2')).toBe(0)
  })

  it('keeps a switch and a choice on top of the seed, per action', () => {
    const b = useBindings(seed)
    b.set('r1:sound', { enabled: false })
    b.set('r1:sound', { value: 'boo' })
    expect(b.of('r1')[0]).toMatchObject({ enabled: false, value: 'boo' })
    expect(b.of('r1')[1].enabled).toBe(true)
  })

  it('drops an unbound action and adds a new one to that reward only', () => {
    const b = useBindings(seed)
    b.remove('r1:checkin')
    const added = b.add('r2', 'counter', 'c1')
    expect(b.of('r1').map((x) => x.kind)).toEqual(['sound'])
    expect(b.of('r2')).toEqual([added])
    expect(b.count('r2')).toBe(1)
  })

  it('offers each kind once, except the ones that can repeat', () => {
    const bound = seed('r1')
    const free = freeKinds(bound)
    expect(free).not.toContain('sound')
    expect(free).not.toContain('checkin')
    expect(free).toEqual(expect.arrayContaining(['soundCombo', 'media', 'avatar', 'song', 'counter']))
    expect(freeKinds([{ id: 'x', kind: 'avatar', enabled: true }])).toContain('avatar')
  })
})
