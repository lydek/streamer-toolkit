import { expect, it } from 'vitest'
import { insertSpot } from './insertSpot'

const text = '還要 {天數} 天，{歌名} 才能點'
const at = (part: string) => text.indexOf(part)
const put = (start: number, end = start) => {
  const [from, to] = insertSpot(text, start, end)
  return `${text.slice(0, from)}+${text.slice(to)}`
}

it('goes after the variable the caret is inside, and to the caret everywhere else', () => {
  expect(put(at('數}'))).toBe('還要 {天數}+ 天，{歌名} 才能點')
  expect(put(at('{天'))).toBe('還要 +{天數} 天，{歌名} 才能點')
  expect(put(at(' 天，'))).toBe('還要 {天數}+ 天，{歌名} 才能點')
  expect(put(0)).toBe(`+${text}`)
})

it('replaces what is selected, but never part of a variable', () => {
  // All inside one: nothing is replaced.
  expect(put(at('天數'), at('}'))).toBe('還要 {天數}+ 天，{歌名} 才能點')
  // From inside one to inside the next: what is between them.
  expect(put(at('數}'), at('名}'))).toBe('還要 {天數}+{歌名} 才能點')
  // A whole one is replaced as before.
  expect(put(at('{天'), at(' 天，'))).toBe('還要 + 天，{歌名} 才能點')
})

it('takes another spelling of the variables', () => {
  expect(insertSpot('嗨 #名字#！', 4, 4, /#([^#\s]+)#/g)).toEqual([6, 6])
})
