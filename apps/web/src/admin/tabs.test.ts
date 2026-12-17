// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest'
import { FEATURES, closedFeature, featureOfPage, shareModules, useModules } from './features'
import { UNBUILT_TILES } from './tiles'
import { GROUPS, SOON_PAGES, categoryOf, categoryTarget, firstPage, fittingTabs, groupOf, groupUsable, isGrey, firstKeeping, revealCurrentTab } from './tabs'
import { DRAWN, router } from './router'

// The alerts feature's pages: turning it off hides all of them.
const ALERT_PAGES = FEATURES.find((f) => f.id === 'alerts')!.pages

describe('groupOf', () => {
  it('finds the group of a page and of a sub-page', () => {
    expect(groupOf('/')?.id).toBe('home')
    expect(groupOf('/checkin')?.id).toBe('interact')
  })

  it('has no group for settings or unknown paths', () => {
    expect(groupOf('/settings')).toBeUndefined()
    expect(groupOf('/nope')).toBeUndefined()
  })

  it('lists only routes that exist, each in one group', () => {
    const paths = GROUPS.flatMap((g) => g.pages.map((p) => p.path))
    expect(new Set(paths).size).toBe(paths.length)
    for (const path of paths) expect(router.resolve(path).matched[0]?.path).toBe(path)
  })
})

describe('fittingTabs', () => {
  it('keeps every tab and no "More" when they all fit with 編輯分頁', () => {
    // 100 + 10 + 100 + 10 + 100 + 10 + 90 = 420.
    expect(fittingTabs([100, 100, 100], 10, 420, 80, 90)).toBe(3)
  })

  it('leaves room for "More" once the tabs and 編輯分頁 do not fit, even if "More" is narrower', () => {
    // All tabs with "More" would need 410, but "More" cannot be empty; 100 + 10 + 100 + 10 + 80 = 300 fits.
    expect(fittingTabs([100, 100, 100], 10, 419, 80, 90)).toBe(2)
  })

  it('can put every tab into "More"', () => {
    expect(fittingTabs([100, 100], 10, 90, 80, 90)).toBe(0)
  })
})

describe('firstPage', () => {
  const media = GROUPS.find((g) => g.id === 'media')!

  it('skips coming-soon pages for the first built one, and hidden ones too', () => {
    expect(firstPage(media)).toBe('/scenes')
    // Hidden scenes skip to the modes page; hidden modes and mixer too.
    expect(firstPage(media, new Set(['/scenes']))).toBe('/modes')
    expect(firstPage(media, new Set(['/scenes', '/modes', '/mixer']))).toBe('/obs-sources')
    // Hidden alerts, then the coming-soon polls page, are skipped.
    const interact = GROUPS.find((g) => g.id === 'interact')!
    expect(firstPage(interact, new Set(ALERT_PAGES))).toBe('/checkin')
  })
})

describe('groupUsable', () => {
  const interact = GROUPS.find((g) => g.id === 'interact')!
  const song = GROUPS.find((g) => g.id === 'song')!

  it('greys a group with no built page, and one whose built pages are all turned off', () => {
    expect(groupUsable({ ...song, pages: song.pages.filter((p) => p.soon) })).toBe(false)
    expect(groupUsable(interact)).toBe(true)
    const built = interact.pages.filter((p) => !p.soon).map((p) => p.path)
    expect(groupUsable(interact, new Set(built))).toBe(false)
  })
})

describe('what counts as built', () => {
  it('agrees between the tabs, the features and the grey home tiles', () => {
    const soon = new Set(SOON_PAGES.map((p) => p.path))
    for (const f of FEATURES) {
      if (f.fixed) continue
      // A feature without a module (or others' modules it works with) is not built: all its pages are grey. A built
      // one has a page to open.
      if (!f.module && !f.openWith) expect(f.pages.every((p) => soon.has(p)), f.id).toBe(true)
      else expect(f.pages.some((p) => !soon.has(p)), f.id).toBe(true)
    }
    const tilePages = SOON_PAGES.filter((p) => p.soon!.tile).map((p) => p.path.slice(1))
    expect(UNBUILT_TILES.map((t) => t.id)).toEqual(tilePages)
  })

  // The guard, not a static redirect, so dev mode can open these pages (showUnbuilt).
  const enter = (path: string) => (router.resolve(path).matched[0]?.beforeEnter as () => unknown)()

  it('sends a page not built yet home', () => {
    for (const p of SOON_PAGES) expect(enter(p.path), p.path).toBe('/')
  })

  it('draws only pages that are not built yet, under their own paths', () => {
    const soon = SOON_PAGES.map((p) => p.path)
    for (const path of Object.keys(DRAWN)) expect(soon, path).toContain(path)
  })

  it('opens a page not built yet in dev mode only, and no longer greys it there', () => {
    expect(isGrey(SOON_PAGES[0])).toBe(true)
    vi.stubEnv('MODE', 'development')
    try {
      for (const p of SOON_PAGES) expect(enter(p.path), p.path).toBe(true)
      expect(isGrey(SOON_PAGES[0])).toBe(false)
      expect(groupUsable(GROUPS.find((g) => g.id === 'song')!)).toBe(true)
    } finally {
      vi.unstubAllEnvs()
    }
  })
})

describe('categories', () => {
  it('finds the category of a page; home, songs and unknown paths have none', () => {
    expect(categoryOf('/card-style')?.id).toBe('checkin')
    expect(categoryOf('/redemptions')?.id).toBe('points')
    expect(categoryOf('/')).toBeUndefined()
    expect(categoryOf('/songs')).toBeUndefined()
    expect(categoryOf('/nope')).toBeUndefined()
  })

  it('lists a grouped page in exactly one of its categories', () => {
    for (const g of GROUPS.filter((g) => g.categories))
      expect(g.categories!.flatMap((c) => c.pages)).toEqual(g.pages)
  })

  it('goes to the page last seen in a category while it can open, else its first open page', () => {
    const checkin = categoryOf('/checkin')!
    expect(categoryTarget(checkin)).toBe('/checkin')
    expect(categoryTarget(checkin, new Set(), '/card-style')).toBe('/card-style')
    expect(categoryTarget(checkin, new Set(['/card-style']), '/card-style')).toBe('/checkin')
    // A page not built yet is skipped: the category opens its first built page.
    const soonFirst = { id: 'x', icon: '', pages: [{ path: '/a', label: '', soon: { id: 'a', icon: '' } }, { path: '/b', label: '' }] }
    expect(categoryTarget(soonFirst)).toBe('/b')
  })

  it('has nowhere to go for a category with no built page', () => {
    const soonOnly = { id: 'x', icon: '', pages: [{ path: '/a', label: '', soon: { id: 'a', icon: '' } }] }
    expect(categoryTarget(soonOnly)).toBeUndefined()
  })
})

describe('closedFeature', () => {
  it('leaves an open page alone', () => {
    expect(closedFeature('/checkin', new Set(['/sounds']))).toBeUndefined()
  })

  it("names a turned-off page's feature, also when its whole group is off", () => {
    expect(closedFeature('/card-style', new Set(['/checkin', '/card-style']))?.id).toBe('checkin')
    expect(closedFeature('/alerts', new Set(ALERT_PAGES))?.id).toBe('alerts')
    const media = GROUPS.find((g) => g.id === 'media')!.pages.map((p) => p.path)
    expect(closedFeature('/sounds', new Set(media))).toBe(featureOfPage('/sounds'))
  })
})

describe('router', () => {
  const at = async (path: string) => {
    await router.push('/')
    await router.push(path)
    return router.currentRoute.value.path
  }

  it('keeps a turned-off page at its address, whatever its letter case or trailing slash, and opens it once on again', async () => {
    const closed = () => closedFeature(router.currentRoute.value.matched.at(-1)!.path, useModules().hidden.value)
    shareModules([{ id: 'checkin', enabled: false, closed: false }])
    for (const path of ['/checkin', '/CHECKIN', '/card-style/']) {
      expect(await at(path), path).toBe(path)
      expect(closed()?.id, path).toBe('checkin')
    }
    shareModules([{ id: 'checkin', enabled: true, closed: false }])
    expect(await at('/card-style')).toBe('/card-style')
    expect(closed()).toBeUndefined()
  })
})

describe('second-row icons', () => {
  it('gives every category, and every page of a group without categories, an icon (home takes its group’s)', () => {
    for (const g of GROUPS) {
      const items = g.categories ?? g.pages
      for (const item of items) {
        const icon = 'pages' in item ? item.icon : (item.icon ?? item.soon?.icon ?? g.icon)
        expect(icon, `${g.id}: ${'id' in item ? item.id : item.path}`).toMatch(/^pi pi-/)
      }
    }
  })
})

describe('revealCurrentTab', () => {
  // A 300px row starting at x=0 whose current tab sits at [left, right] before scrolling.
  const row = (left: number, right: number) => {
    const el = document.createElement('nav')
    const tab = document.createElement('a')
    tab.setAttribute('aria-current', 'page')
    el.append(tab)
    el.getBoundingClientRect = () => ({ left: 0, right: 300 }) as DOMRect
    tab.getBoundingClientRect = () => ({ left: left - el.scrollLeft, right: right - el.scrollLeft }) as DOMRect
    return el
  }

  it('scrolls a tab past the right edge in, clear of the fade', () => {
    const el = row(400, 480)
    revealCurrentTab(el)
    expect(el.scrollLeft).toBe(212)
  })

  it('never scrolls a wide tab past its own left edge', () => {
    const el = row(100, 500)
    revealCurrentTab(el)
    expect(el.scrollLeft).toBe(100)
  })

  it('leaves a tab already in view, and a row with no current tab', () => {
    const el = row(20, 120)
    revealCurrentTab(el)
    expect(el.scrollLeft).toBe(0)
    expect(() => revealCurrentTab(document.createElement('nav'))).not.toThrow()
  })
})

describe('firstKeeping', () => {
  const modes = ['a', 'b', 'c', 'd'].map((id) => ({ id }))
  const ids = (n: number, active: string | null) => firstKeeping(modes, n, (m) => m.id === active).map((m) => m.id)

  it('keeps the first ones, with the one in use in the last place when it is further on', () => {
    expect(ids(4, 'd')).toEqual(['a', 'b', 'c', 'd'])
    expect(ids(Infinity, null)).toEqual(['a', 'b', 'c', 'd'])
    expect(ids(2, 'b')).toEqual(['a', 'b'])
    expect(ids(2, 'd')).toEqual(['a', 'd'])
    expect(ids(1, 'c')).toEqual(['c'])
    expect(ids(2, null)).toEqual(['a', 'b'])
  })
})
