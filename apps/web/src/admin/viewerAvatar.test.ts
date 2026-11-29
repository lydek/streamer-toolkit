import { describe, expect, it } from 'vitest'
import { avatarTint, firstChar } from './viewerAvatar'

describe('viewer avatars', () => {
  it('takes the first character, an emoji or a CJK character as one', () => {
    expect(firstChar('小魚')).toBe('小')
    expect(firstChar(' kai')).toBe('K')
    expect(firstChar('🐟fish')).toBe('🐟')
    expect(firstChar('')).toBe('')
  })

  it('darkens a name colour, and lets only plain colours into the style', () => {
    expect(avatarTint('#FFFF00')).toBe('color-mix(in srgb, #FFFF00 35%, var(--p-surface-800))')
    expect(avatarTint('rgb(0, 255, 127)')).toBe('color-mix(in srgb, rgb(0, 255, 127) 35%, var(--p-surface-800))')
    for (const odd of [undefined, '', 'red', '#fff', 'url(x)', '#000000; background: url(x)', 'rgb(1,2,3)) x']) expect(avatarTint(odd)).toBeUndefined()
  })
})
