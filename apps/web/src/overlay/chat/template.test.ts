// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { BADGE_RETRY_MS, badgeReader, badgeTable } from './badges'
import type { ChatEvent } from './chat'
import { clean, loadTemplate, mount, parseTemplate, stylesheetsLoaded } from './template'

const BASE = 'http://127.0.0.1:47810/templates/chat/'

const chat = (id: string, text = `msg ${id}`, color: string | null = null): ChatEvent => ({
  id,
  type: 'chat.message',
  version: 1,
  seq: 1,
  occurredAt: '2026-11-13T10:00:00.000Z',
  source: 'twitch',
  payload: { userId: id, userLogin: `user${id}`, userName: `User ${id}`, color, text, fragments: [], badges: [], highlighted: false },
})

const TEMPLATE = `
<link rel="stylesheet" href="style.css">
<ol data-chat-list>
  <template data-chat-message><li><b data-field="userName"></b>: <span data-field="text"></span></li></template>
</ol>`

describe('emotes', () => {
  const show = (fragments: ChatEvent['payload']['fragments']) => {
    const host = document.createElement('div')
    const m = chat('a')
    mount(host, parseTemplate(TEMPLATE, BASE, '1')!)([{ ...m, payload: { ...m.payload, fragments } }])
    return host.querySelector<HTMLElement>('[data-field="text"]')!
  }

  it('shows an emote as an image between the words', () => {
    const text = show([{ type: 'text', text: 'hi ' }, { type: 'emote', text: 'Kappa', emoteId: '25' }, { type: 'text', text: ' !' }])
    const img = text.querySelector('img')!
    expect(img.getAttribute('src')).toBe('https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/3.0')
    expect([img.className, img.alt, img.title]).toEqual(['chat-emote', 'Kappa', 'Kappa'])
    expect(text.textContent).toBe('hi  !')
  })

  it('shows the name of an emote whose image fails', () => {
    const text = show([{ type: 'emote', text: 'Kappa', emoteId: '25' }])
    text.querySelector('img')!.dispatchEvent(new Event('error'))
    expect(text.querySelector('img')).toBeNull()
    expect(text.textContent).toBe('Kappa')
  })

  it('keeps an odd emote ID and markup in a message as text', () => {
    const text = show([
      { type: 'emote', text: 'Odd', emoteId: '../x' },
      { type: 'emote', text: 'Query', emoteId: '25?x=1' },
      { type: 'text', text: '<img src=x onerror=alert(1)>' },
    ])
    expect(text.children).toHaveLength(0)
    expect(text.textContent).toBe('OddQuery<img src=x onerror=alert(1)>')
  })
})

describe('parseTemplate', () => {
  it('removes scripts and event handlers, also inside the message template', () => {
    const t = parseTemplate(
      `<script>alert(1)</script><div data-chat-list onclick="alert(2)">
        <template data-chat-message><p onmouseover="alert(3)"><script src="x.js"></script><iframe srcdoc="x"></iframe>
        <span data-field="text"></span></p></template></div><meta http-equiv="refresh" content="0;url=https://evil.example">`,
      BASE,
      '1',
    )!
    const host = document.createElement('div')
    mount(host, t)([chat('a')])
    expect(host.innerHTML).not.toMatch(/script|iframe|meta|onclick|onmouseover|alert/)
    expect(host.textContent).toContain('msg a')
  })

  it('points relative URLs into the template folder with a fresh revision', () => {
    const t = parseTemplate(`${TEMPLATE}<img src="img/logo.png"><img src="https://cdn.example/x.png">`, BASE, '42')!
    const host = document.createElement('div')
    mount(host, t)
    expect(host.querySelector('link')!.getAttribute('href')).toBe(`${BASE}style.css?v=42`)
    const [local, remote] = host.querySelectorAll('img')
    expect(local.getAttribute('src')).toBe(`${BASE}img/logo.png?v=42`)
    expect(remote.getAttribute('src')).toBe('https://cdn.example/x.png')
  })

  it('keeps same-document fragments and drops unsafe URL schemes', () => {
    const t = parseTemplate(
      `${TEMPLATE}<svg><use href="#icon"></use><use xlink:href="logo.svg#a"></use></svg>
      <a href="javascript:alert(1)">x</a><form action="vbscript:x"><button formaction="javascript:y"></button></form>
      <img src="data:image/png;base64,AA==">`,
      BASE,
      '7',
    )!
    const host = document.createElement('div')
    mount(host, t)
    const [frag, xlink] = host.querySelectorAll('use')
    expect(frag.getAttribute('href')).toBe('#icon')
    expect(xlink.getAttributeNS('http://www.w3.org/1999/xlink', 'href')).toBe(`${BASE}logo.svg?v=7#a`)
    expect(host.querySelector('a')!.hasAttribute('href')).toBe(false)
    expect(host.querySelector('form')!.hasAttribute('action')).toBe(false)
    expect(host.querySelector('button')!.hasAttribute('formaction')).toBe(false)
    expect(host.querySelector('img')!.getAttribute('src')).toBe('data:image/png;base64,AA==')
  })

  // `clean()` is shared with the alert templates and the check-in card packs, so these cover them too.
  it('drops javascript: in any case or after a tab', () => {
    const t = parseTemplate(`${TEMPLATE}<a href="JaVaScRiPt:alert(1)">x</a><a href="\tjavascript:alert(2)">y</a>`, BASE, '7')!
    const host = document.createElement('div')
    mount(host, t)
    for (const a of host.querySelectorAll('a')) expect(a.hasAttribute('href')).toBe(false)
  })

  it('removes SVG animations that would turn a link into an unsafe URL', () => {
    const t = parseTemplate(
      `${TEMPLATE}<svg><a href="#top">
        <animate id="values" attributeName="href" values="https://ok.example;javascript:alert(1)"></animate>
        <set id="to" attributeName="XLINK:HREF" to="JavaScript:alert(2)"></set>
        <animate id="from" attributeName="href" from="\tjavascript:alert(3)" to="#top"></animate>
        <animate id="by" attributeName="href" by="vbscript:x"></animate>
        <set id="fragment" attributeName="href" to="#icon"></set>
        <animate id="safe" attributeName="href" values="img/a.svg;https://cdn.example/b.svg;data:image/svg+xml,x"></animate>
        <animate id="other" attributeName="opacity" to="javascript:alert(4)"></animate>
      </a></svg>`,
      BASE,
      '7',
    )!
    const host = document.createElement('div')
    mount(host, t)
    const left = [...host.querySelectorAll('animate, set')].map((el) => el.id)
    expect(left).toEqual(['fragment', 'safe', 'other'])
  })

  it('checks and points every srcset candidate like src, dropping unsafe ones', () => {
    const t = parseTemplate(
      `${TEMPLATE}<img srcset="img/a.png 1x, javascript:alert(1) 2x, https://cdn.example/b.png 3x,data:image/png;base64,AA== 4x">
      <picture><source srcset="javascript:alert(2)"></picture><img srcset="img/c.png, img/d.png 2x"><img srcset="img/e&#160;f.png 1x">`,
      BASE,
      '7',
    )!
    const host = document.createElement('div')
    mount(host, t)
    const [img, plain, nbsp] = host.querySelectorAll('img')
    expect(img.getAttribute('srcset')).toBe(
      `${BASE}img/a.png?v=7 1x, https://cdn.example/b.png 3x, data:image/png;base64,AA== 4x`,
    )
    expect(host.querySelector('source')!.hasAttribute('srcset')).toBe(false)
    expect(plain.getAttribute('srcset')).toBe(`${BASE}img/c.png?v=7, ${BASE}img/d.png?v=7 2x`)
    // A no-break space is part of the file name, not a separator.
    expect(nbsp.getAttribute('srcset')).toBe(`${BASE}img/e%C2%A0f.png?v=7 1x`)
  })

  it('drops srcset candidates whose descriptor could make the browser split them differently, and cleans imagesrcset', () => {
    const div = document.createElement('div')
    // A `(` makes the browser skip commas: it would read the javascript: URL as a candidate of its own.
    div.innerHTML = `<img srcset="a.png 1x(, data:a,),javascript:alert(1)">
      <link rel="preload" as="image" imagesrcset="javascript:alert(3) 1x, img/g.png 2x, img/h.png 1.5x, img/i.png 300w">`
    clean(div, BASE, '7')
    // What is left is one data: URL, commas and all.
    expect(div.querySelector('img')!.getAttribute('srcset')).toBe('data:a,),javascript:alert(1)')
    expect(div.querySelector('link')!.getAttribute('imagesrcset')).toBe(
      `${BASE}img/g.png?v=7 2x, ${BASE}img/h.png?v=7 1.5x, ${BASE}img/i.png?v=7 300w`,
    )
    // URL parsing trims the vertical tab, leaving a comma the browser would split at, making `1x` a URL of its own.
    const img = document.createElement('img')
    img.setAttribute('srcset', 'https://ok.example/a,\v 1x, img/j.png 2x')
    div.replaceChildren(img)
    clean(div, BASE, '7')
    expect(img.getAttribute('srcset')).toBe(`${BASE}img/j.png?v=7 2x`)
  })

  it('returns null without the binding markers', () => {
    expect(parseTemplate('<ul></ul>', BASE, '1')).toBeNull()
    expect(parseTemplate('<ul data-chat-list></ul>', BASE, '1')).toBeNull()
    // Markers that only appear in a comment do not count.
    expect(parseTemplate('<!-- data-chat-list data-chat-message -->', BASE, '1')).toBeNull()
  })
})

describe('mount', () => {
  it('inserts viewer input as plain text and exposes the name color', () => {
    const host = document.createElement('div')
    mount(host, parseTemplate(TEMPLATE, BASE, '1')!)([chat('a', '<img src=x onerror=alert(1)>', '#FF0000')])
    expect(host.querySelector('img')).toBeNull()
    expect(host.querySelector('span')!.textContent).toBe('<img src=x onerror=alert(1)>')
    expect(host.querySelector('li')!.style.getPropertyValue('--user-color')).toBe('#FF0000')
  })

  it('keeps the nodes of messages already shown and drops old ones', () => {
    const host = document.createElement('div')
    const render = mount(host, parseTemplate(TEMPLATE, BASE, '1')!)
    render([chat('a'), chat('b')])
    const b = host.querySelectorAll('li')[1]
    render([chat('b'), chat('c')])
    const items = host.querySelectorAll('li')
    expect([...items].map((li) => li.querySelector('span')!.textContent)).toEqual(['msg b', 'msg c'])
    expect(items[0]).toBe(b)
  })

  it('redraws everything when a snapshot is not a continuation', () => {
    const host = document.createElement('div')
    const render = mount(host, parseTemplate(TEMPLATE, BASE, '1')!)
    render([chat('a'), chat('b')])
    render([chat('x'), chat('b')])
    expect([...host.querySelectorAll('span')].map((s) => s.textContent)).toEqual(['msg x', 'msg b'])
  })

  it('re-applies a new template with the same messages', () => {
    const host = document.createElement('div')
    const messages = [chat('a'), chat('b')]
    mount(host, parseTemplate(TEMPLATE, BASE, '1')!)(messages)
    mount(host, parseTemplate('<div data-chat-list><template data-chat-message><p data-field="text"></p></template></div>', BASE, '2')!)(messages)
    expect(host.querySelector('ol')).toBeNull()
    expect([...host.querySelectorAll('p')].map((p) => p.textContent)).toEqual(['msg a', 'msg b'])
  })
})

describe('stylesheetsLoaded', () => {
  it('waits for every stylesheet to load or fail, or for the timeout', async () => {
    const root = document.createElement('div')
    root.innerHTML = '<link rel="stylesheet" href="a.css"><link rel="stylesheet" href="b.css">'
    const [a, b] = root.querySelectorAll('link')
    let done = false
    const waiting = stylesheetsLoaded(root, 10_000).then(() => (done = true))
    a.dispatchEvent(new Event('load'))
    await Promise.resolve()
    expect(done).toBe(false)
    b.dispatchEvent(new Event('error'))
    await waiting
    expect(done).toBe(true)

    vi.useFakeTimers()
    const timedOut = stylesheetsLoaded(root.cloneNode(true) as Element, 3000)
    vi.advanceTimersByTime(3000)
    await timedOut
    vi.useRealTimers()
  })
})

describe('loadTemplate', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('falls back to the default when the template is missing or broken', async () => {
    for (const res of [new Response('', { status: 404 }), new Response('<p>broken</p>')]) {
      vi.stubGlobal('fetch', vi.fn().mockResolvedValue(res))
      const t = await loadTemplate(BASE, '1')
      expect(t.list.matches('[data-chat-list]')).toBe(true)
    }
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')))
    expect((await loadTemplate(BASE, '1')).item.content.querySelector('[data-field="text"]')).not.toBeNull()
  })
})

describe('badges', () => {
  const MARKED = `<ol data-chat-list><template data-chat-message><li><span data-builtin-badges></span><b data-field="userName"></b></li></template></ol>`
  const moderator = { setId: 'moderator', id: '1', title: 'Moderator', url: 'https://static-cdn.jtvnw.net/badges/v1/mod/2' }
  const vip = { setId: 'vip', id: '1', title: 'VIP', url: 'https://static-cdn.jtvnw.net/badges/v1/vip/2' }
  const elsewhere = { setId: 'subscriber', id: '0', title: 'Sub', url: 'https://example.com/sub.png' }
  const worn = (setIds: string[]): ChatEvent => {
    const m = chat('a')
    return { ...m, payload: { ...m.payload, twitchBadges: setIds.map((setId) => ({ setId, id: setId === 'subscriber' ? '0' : '1', info: '' })) } }
  }

  it('draws a shown message again once the images arrive, in Twitch order, from Twitch only', () => {
    const host = document.createElement('div')
    const render = mount(host, parseTemplate(MARKED, BASE, '1')!)
    const messages = [worn(['vip', 'unknown', 'subscriber', 'moderator'])]
    render(messages)
    expect(host.querySelector('img')).toBeNull()
    render(messages, badgeTable([moderator, vip, elsewhere]))
    expect([...host.querySelectorAll('img')].map((i) => i.alt)).toEqual(['VIP', 'Moderator'])
    expect(host.querySelectorAll('li')).toHaveLength(1)
    // A broken image shows the badge's name.
    host.querySelector('img')!.dispatchEvent(new Event('error'))
    expect(host.querySelector('.chat-badge')!.textContent).toBe('VIP')
  })

  it('tags custom groups after the badges, as text, with the colour on the border only', () => {
    const host = document.createElement('div')
    const m = worn(['moderator'])
    m.payload.customRoles = [{ id: 'g1', name: '<img src=x onerror=alert(1)>', color: '#ff8800' }]
    mount(host, parseTemplate(MARKED, BASE, '1')!)([m], badgeTable([moderator]))
    const slot = host.querySelector('[data-builtin-badges]')!
    expect([...slot.children].map((el) => el.tagName)).toEqual(['IMG', 'SPAN'])
    const tag = slot.querySelector<HTMLElement>('.chat-role')!
    expect(tag.textContent).toBe('<img src=x onerror=alert(1)>')
    expect(tag.children).toHaveLength(0)
    expect(tag.style.borderColor).toBe('rgb(255, 136, 0)')
    expect(tag.style.color).toBe('')
    expect(tag.style.backgroundColor).toBe('')
  })

  it.each([
    [3, ['組1', '組2', '組3']],
    [5, ['組1', '組2', '組3', '+2']],
  ])('tags at most three of %i custom groups, then how many more', (n, shown) => {
    const host = document.createElement('div')
    const m = worn([])
    m.payload.customRoles = Array.from({ length: n }, (_, i) => ({ id: `g${i}`, name: `組${i + 1}`, color: '#ff8800' }))
    mount(host, parseTemplate(MARKED, BASE, '1')!)([m], badgeTable([]))
    expect([...host.querySelectorAll('.chat-role')].map((el) => el.textContent)).toEqual(shown)
  })

  it('leaves a user template without the built-in mark alone', () => {
    const host = document.createElement('div')
    mount(host, parseTemplate(TEMPLATE, BASE, '1')!)([worn(['moderator'])], badgeTable([moderator]))
    expect(host.querySelector('img')).toBeNull()
  })

  it('drops the images and reads anew once messages arrive for another channel', async () => {
    const sub = (url: string) => ({ ...elsewhere, url: `https://static-cdn.jtvnw.net/badges/v1/${url}/2` })
    const answers: ((res: Response) => void)[] = []
    vi.stubGlobal('fetch', vi.fn(() => new Promise<Response>((done) => answers.push(done))))
    const answer = async (n: number, url: string) => {
      answers[n](new Response(JSON.stringify([sub(url)])))
      await new Promise((done) => setTimeout(done))
    }
    const from = (broadcasterId: string): ChatEvent => {
      const m = worn(['subscriber'])
      return { ...m, payload: { ...m.payload, broadcasterId } }
    }
    const seen: (string | undefined)[] = []
    const read = badgeReader((table) => seen.push(table.get('subscriber/0')?.url.split('/').at(-2)))
    read([from('a')])
    await answer(0, 'a')
    // The same key, another channel's art: at once, whatever the minute.
    read([from('a'), from('b')])
    expect(answers).toHaveLength(2)
    // Switched again before that read answered: its answer is dropped.
    read([from('b'), from('c')])
    await answer(1, 'b')
    await answer(2, 'c')
    expect(seen).toEqual(['a', undefined, undefined, 'c'])
    vi.unstubAllGlobals()
  })

  it('reads at once on the first sign-in, even right after a read that found nothing', async () => {
    vi.useFakeTimers()
    const fetcher = vi.fn(async () => new Response('[]'))
    vi.stubGlobal('fetch', fetcher)
    const read = badgeReader(() => {})
    read([worn(['moderator'])])
    await vi.advanceTimersByTimeAsync(0)
    const m = worn(['moderator'])
    read([{ ...m, payload: { ...m.payload, broadcasterId: 'a' } }])
    expect(fetcher).toHaveBeenCalledTimes(2)
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  it('reads the images only for a badge it lacks, at most once a minute', async () => {
    vi.useFakeTimers()
    const fetcher = vi.fn(async () => new Response(JSON.stringify([moderator])))
    vi.stubGlobal('fetch', fetcher)
    const tables: number[] = []
    const read = badgeReader((table) => tables.push(table.size))
    read([chat('a')])
    expect(fetcher).not.toHaveBeenCalled()
    read([worn(['moderator'])])
    expect(fetcher).toHaveBeenCalledWith('/api/overlay/chat/badges')
    await vi.advanceTimersByTimeAsync(BADGE_RETRY_MS)
    read([worn(['moderator'])])
    expect(fetcher).toHaveBeenCalledTimes(1)
    read([worn(['vip'])])
    read([worn(['vip'])])
    expect(fetcher).toHaveBeenCalledTimes(2)
    await vi.advanceTimersByTimeAsync(0)
    // The second read found the same images: nothing redrawn.
    expect(tables).toEqual([1])
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })
})
