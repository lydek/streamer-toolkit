import { describe, expect, it } from 'vitest'
import { avatarTint, emoteUrl, firstChar } from './viewerAvatar'

describe('viewer avatars and emotes', () => {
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

  it('builds an emote image only from a plain emote ID', () => {
    expect(emoteUrl('25')).toBe('https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0')
    expect(emoteUrl('emotesv2_dc24652ada1e4c84a5e3ceebae4de709')).toContain('/emotesv2_dc24652ada1e4c84a5e3ceebae4de709/')
    for (const odd of [undefined, '', '../x', '25/../../x', '25?x=1', 'a b', '25#x']) expect(emoteUrl(odd)).toBeUndefined()
  })
})
