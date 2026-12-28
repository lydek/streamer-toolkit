import { expect, it } from 'vitest'
import { pastedItems } from './pastedItems'

const urls = (text: string) => pastedItems('urls', text).items

it('takes a comma as the end of an address only outside its path', () => {
  expect(urls('a.org, b.org,c.org\nd.org、e.org')).toEqual(['a.org', 'b.org', 'c.org', 'd.org', 'e.org'])
  expect(urls('https://a.org/x,other.test')).toEqual(['https://a.org/x,other.test'])
  expect(urls('a.org,b.org,c.org/x,1')).toEqual(['a.org', 'b.org', 'c.org/x,1'])
  expect(urls('https://a.org?x=1,2')).toEqual(['https://a.org?x=1,2'])
  expect(urls('https://a.org,b.org')).toEqual(['https://a.org', 'b.org'])
  expect(urls('https://a.org/x,https://b.org/y')).toEqual(['https://a.org/x', 'https://b.org/y'])
})

it('sets aside what the Host would refuse the whole list for', () => {
  expect(pastedItems('urls', 'youtube\nhttps://www.YouTube.com/c/x\na..b\nvt.social.')).toEqual({
    items: ['https://www.YouTube.com/c/x', 'vt.social.'],
    bad: ['youtube', 'a..b'],
  })
  expect(pastedItems('terms', `買粉, 代刷\r\n**\n\n*爆雷*\n${'字'.repeat(101)}`)).toEqual({
    items: ['買粉, 代刷', '*爆雷*'],
    bad: ['**', '字'.repeat(101)],
  })
  // Full-width and unseen characters count as the Host reads them.
  expect(pastedItems('terms', 'good\n＊＊\n\u200b\u2060\nａｂ')).toEqual({ items: ['good', 'ａｂ'], bad: ['＊＊', '\u200b\u2060'] })
  expect(pastedItems('urls', 'ａ．ｃｏｍ\nb.com')).toEqual({ items: ['ａ．ｃｏｍ', 'b.com'], bad: [] })
})
