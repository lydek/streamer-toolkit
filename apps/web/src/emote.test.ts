import { describe, expect, it } from 'vitest'
import { emoteUrl } from './emote'

describe('emoteUrl', () => {
  it('builds an emote image only from a plain emote ID', () => {
    expect(emoteUrl('25')).toBe('https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0')
    expect(emoteUrl('25', '3.0')).toBe('https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/3.0')
    expect(emoteUrl('emotesv2_dc24652ada1e4c84a5e3ceebae4de709')).toContain('/emotesv2_dc24652ada1e4c84a5e3ceebae4de709/')
    for (const odd of [undefined, '', '../x', '25/../../x', '25?x=1', 'a b', '25#x']) expect(emoteUrl(odd)).toBeUndefined()
  })
})
