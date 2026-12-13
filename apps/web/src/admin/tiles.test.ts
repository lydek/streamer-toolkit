// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import { i18n } from '../i18n'
import { drawerId } from './drawer'
import HomeTile from './HomeTile.vue'
import { testRouter } from './testRouter'
import { type Line, type Tile, STAGE_DEFAULTS, TILES, UNBUILT_TILES, arrangedTiles, availableTiles, dropTile, homeTiles, moveTile, stageDefaults, tilePosition } from './tiles'

const t = i18n.global.t

describe('unbuilt tiles', () => {
  it('come from the tile pages, with IDs the Host accepts and no clash with built tiles', () => {
    const built = TILES.filter((t) => !t.unbuilt).map((t) => t.id)
    const ids = UNBUILT_TILES.map((t) => t.id)
    for (const id of ids) expect(id).toMatch(/^[a-z0-9-]{1,32}$/)
    expect(new Set([...ids, ...built]).size).toBe(ids.length + built.length)
    // A feature keeps its tile ID once built.
    expect(built).toContain('chat-filter')
    expect(built).toContain('stream-info')
    expect(built).toContain('polls')
    expect(built).toContain('songs')
    // Grey tiles are never in a default home.
    for (const order of Object.values(STAGE_DEFAULTS)) expect(order.filter((id) => ids.includes(id))).toEqual([])
  })

  it('stay on home whatever modules are on, and list after the built ones when hidden', () => {
    // Every tile page is built at present, so the behaviour is shown with one made up here.
    const grey: Tile = { id: 'grey-example', icon: 'pi pi-flag', tint: 'muted', unbuilt: { label: 'pages.goals.name' } }
    const all = [...TILES, grey]
    expect(homeTiles([], [grey])).toEqual([grey])
    const hidden = availableTiles(arrangedTiles(['chat'], all), all)
    expect(hidden.findIndex((t) => t.unbuilt)).toBeGreaterThan(hidden.findIndex((t) => t.id === 'alerts'))
    expect(hidden.slice(hidden.findIndex((t) => t.unbuilt)).every((t) => t.unbuilt)).toBe(true)
  })
})

describe('stageDefaults', () => {
  it('gives each stage its own home from known tiles, and the defaults stand in until saved', () => {
    for (const stage of ['before', 'live', 'after'] as const) {
      expect(stageDefaults(stage).map((t) => t.id)).toEqual(STAGE_DEFAULTS[stage])
    }
    // The prototype's default tiles, only the built ones.
    expect(STAGE_DEFAULTS).toEqual({
      before: ['checklist', 'scene', 'mixer', 'songs', 'rewards', 'commands', 'screen-tools', 'bgm', 'sound', 'alerts', 'chat'],
      live: ['pending', 'chat', 'alerts', 'songs', 'scene', 'mixer', 'bgm', 'counter', 'sound', 'screen-tools', 'queue', 'redemption', 'checkin', 'shoutouts'],
      after: ['summary', 'fulfill', 'credits', 'counter', 'redemption', 'checkin', 'songs', 'chat'],
    })
    expect(arrangedTiles(null, TILES, stageDefaults('after')).map((t) => t.id)).toEqual(STAGE_DEFAULTS.after)
    expect(arrangedTiles([], TILES, stageDefaults('after'))).toEqual([])
  })

  it('keeps tools and look-back blocks out of the live home by default; a saved home keeps them', () => {
    for (const id of ['image-sizes', 'stats', 'feed']) expect(STAGE_DEFAULTS.live).not.toContain(id)
    for (const stage of ['before', 'live', 'after'] as const) expect(STAGE_DEFAULTS[stage]).not.toContain('image-sizes')
    expect(arrangedTiles(['stats', 'image-sizes'], TILES, stageDefaults('live')).map((t) => t.id)).toEqual(['stats', 'image-sizes'])
  })
})

describe('homeTiles', () => {
  it('keeps the order and drops tiles of disabled modules, but not the ones shown always', () => {
    const tiles = [
      { id: 'checkin', icon: '', tint: 'blue' as const },
      { id: 'chat', icon: '', tint: 'blue' as const },
      { id: 'feed', icon: '', tint: 'blue' as const, always: true },
    ]
    const modules = [
      { id: 'chat', enabled: true, closed: false },
      { id: 'checkin', enabled: false, closed: false },
    ]
    expect(homeTiles(modules, tiles).map((t) => t.id)).toEqual(['chat', 'feed'])
  })
})

describe('tile arrangement', () => {
  const tiles = [
    { id: 'chat', icon: '', tint: 'blue' as const },
    { id: 'checkin', icon: '', tint: 'blue' as const },
    { id: 'alerts', icon: '', tint: 'blue' as const },
  ]
  const ids = (list: { id: string }[]) => list.map((t) => t.id)

  it('uses the defaults until saved, skips unknown and repeated IDs, keeps an emptied home empty', () => {
    expect(arrangedTiles(null, tiles)).toBe(tiles)
    expect(ids(arrangedTiles(['alerts', 'gone', 'chat', 'alerts'], tiles))).toEqual(['alerts', 'chat'])
    expect(arrangedTiles([], tiles)).toEqual([])
    expect(ids(availableTiles(arrangedTiles(['alerts'], tiles), tiles))).toEqual(['chat', 'checkin'])
  })

  it('swaps a tile with its neighbour, whatever it is, and not past the edge', () => {
    expect(moveTile(tiles, 'alerts', -1)).toEqual(['chat', 'alerts', 'checkin'])
    expect(moveTile(tiles, 'chat', 1)).toEqual(['checkin', 'chat', 'alerts'])
    expect(moveTile(tiles, 'chat', -1)).toEqual(['chat', 'checkin', 'alerts'])
    expect(moveTile(tiles, 'alerts', 1)).toEqual(['chat', 'checkin', 'alerts'])
  })

  it('drops a dragged tile into the target place, anywhere, and reports positions', () => {
    expect(dropTile(tiles, 'alerts', 'chat')).toEqual(['alerts', 'chat', 'checkin'])
    expect(dropTile(tiles, 'chat', 'alerts')).toEqual(['checkin', 'alerts', 'chat'])
    // A hidden tile keeps its place.
    expect(dropTile(tiles, 'chat', 'alerts', new Set(['checkin']))).toEqual(['alerts', 'checkin', 'chat'])
    expect(tilePosition(tiles, 'alerts')).toBe(3)
    expect(tilePosition(tiles, 'checkin')).toBe(2)
  })
})

describe('HomeTile', () => {
  const tile = (line: Line, attention = false) =>
    mount(HomeTile, {
      props: { id: 'chat', name: '聊天室', icon: 'pi pi-comments', tint: 'blue', line, attention, expanded: false },
      global: { plugins: [i18n, testRouter()] },
    })

  it('is a disclosure button for its drawer and the drawer focus fallback', () => {
    const btn = tile({ state: 'ready', text: 'U：hi' }).get('button')
    expect(btn.attributes('aria-expanded')).toBe('false')
    expect(btn.attributes('aria-controls')).toBe(drawerId('chat'))
    expect(btn.attributes('data-drawer-tile')).toBe('chat')
    expect(btn.text()).toContain('U：hi')
    expect(btn.find('.dot').exists()).toBe(false)
  })

  it('shows loading text, and failed text with the attention dot and hidden label', () => {
    expect(tile({ state: 'loading' }).text()).toContain(t('app.loading'))
    const failed = tile({ state: 'failed' })
    expect(failed.text()).toContain(t('home.loadFailed'))
    expect(failed.find('.dot').exists()).toBe(true)
    expect(failed.get('.sr-only').text()).toBe(t('home.attention'))
    expect(tile({ state: 'ready', text: 'x' }, true).find('.dot').exists()).toBe(true)
  })

  it('shows a feature not built yet as a grey block that does nothing', () => {
    const wrapper = mount(HomeTile, {
      props: { id: 'songs', name: '點歌', icon: 'pi pi-microphone', tint: 'muted', line: { state: 'loading' }, expanded: false, unbuilt: true },
      global: { plugins: [i18n, testRouter()] },
    })
    expect(wrapper.find('button').exists()).toBe(false)
    expect(wrapper.get('.tile').attributes('title')).toBe(t('home.unbuilt'))
    expect(wrapper.get('.tile').attributes('data-drawer-tile')).toBeUndefined()
    expect(wrapper.text()).toContain('點歌')
    expect(wrapper.text()).toContain(t('home.unbuilt'))
  })

  it('shows a big count with its unit, a word smaller, and viewer text only as text', () => {
    const counted = tile({ state: 'ready', num: '1,200', unit: '人今天打卡', text: '最新：<b>小魚</b>' })
    expect(counted.get('.num').text()).toBe('1,200人今天打卡')
    expect(counted.get('.num').classes()).not.toContain('word')
    expect(counted.get('.line').text()).toBe('最新：<b>小魚</b>')
    expect(counted.find('b').exists()).toBe(false)
    expect(tile({ state: 'ready', num: '遊戲畫面', text: '6 個場景' }).get('.num').classes()).toContain('word')
    // A small tile keeps all three rows, so every tile is the same height: an empty line, a dash for no number.
    const bare = tile({ state: 'ready', num: '12', unit: '死亡次數', text: '' })
    expect(bare.get('.line').text()).toBe('')
    const dash = tile({ state: 'ready', text: '還沒有音效' }).get('.num')
    expect(dash.text()).toBe('—')
    expect(dash.attributes('aria-hidden')).toBe('true')
  })
})
