// 觀眾清單 and 觀眾詳細 with the admin API mocked (the Host's side is tested in crates/host).
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

const viewer = (id: string, more: Record<string, unknown> = {}) => ({
  twitch_user_id: id,
  login: `login_${id}`,
  display_name: `名字 ${id}`,
  avatar_url: null,
  broadcaster: false,
  moderator: false,
  vip: false,
  subscriber: false,
  test: false,
  group_ids: [],
  checkins: 0,
  count: 0,
  last_seen_at: '2026-11-16T12:00:00.000Z',
  ...more,
})

/** Serves the list, remembering the `role` of each read. */
async function mockViewers(page: Page, items: unknown[]) {
  await mockAdmin(page)
  const roles: (string | null)[] = []
  await page.route('**/api/admin/viewers?*', (r) => {
    roles.push(new URL(r.request().url()).searchParams.get('role'))
    return r.fulfill({ json: { items, matching: items.length, total: items.length, groups: null, show_checkins: false, counter_name: null } })
  })
  return roles
}

test('the role filter says 全部 at first, and 實況主 narrows the list', async ({ page }) => {
  const roles = await mockViewers(page, [viewer('1', { broadcaster: true }), viewer('2')])
  await page.goto('/admin/viewers')
  const filter = page.getByRole('combobox', { name: zh.viewers.role })
  await expect(filter).toContainText(zh.viewers.roles.all)
  await expect(page.locator('tbody tr').first().locator('.role')).toHaveText(zh.viewers.roles.broadcaster)

  await filter.click()
  await page.getByRole('option', { name: zh.viewers.roles.broadcaster }).click()
  await page.getByRole('button', { name: zh.viewers.searchButton }).click()
  await expect.poll(() => roles.at(-1)).toBe('broadcaster')
  await expect(filter).toContainText(zh.viewers.roles.broadcaster)
})

for (const theme of ['lavender', 'daylight']) {
  test(`a custom role keeps its colour on a solid ring and dot, black, white, grey and magenta alike (${theme})`, async ({ page }) => {
    await mockAdmin(page)
    await page.route('**/api/admin/theme', (r) => r.fulfill({ json: theme }))
    const colors: Record<string, string> = { 黑: '#000000', 白: '#ffffff', 灰: '#808080', 洋紅: '#ff00ff' }
    await page.route('**/api/admin/viewers/groups', (r) =>
      r.fulfill({ json: Object.entries(colors).map(([name, color], i) => ({ id: `g${i}`, name, color, show_in_chat: true, members: 0 })) }),
    )
    await page.goto('/admin/roles')
    const chips = page.locator('tbody td .role')
    await expect(chips).toHaveCount(4)
    for (const [name, color] of Object.entries(colors)) {
      const chip = chips.filter({ hasText: name })
      const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16))
      const solid = `rgb(${r}, ${g}, ${b})`
      const look = await chip.evaluate((el) => ({
        ring: getComputedStyle(el).boxShadow,
        dot: getComputedStyle(el, '::before').backgroundColor,
        dotEdge: getComputedStyle(el, '::before').boxShadow,
        text: getComputedStyle(el).color,
        page: getComputedStyle(document.body).backgroundColor,
      }))
      // A 2px ring in the colour itself, never the see-through mix it was.
      expect(look.ring, name).toContain(`${solid} 0px 0px 0px 2px inset`)
      expect(look.dot, name).toBe(solid)
      // Beside it a line in the text colour at 30%, so a colour near the page's own still shows.
      for (const shadow of [look.ring, look.dotEdge]) expect(shadow, name).toMatch(/ \/ 0\.3\) 0px 0px 0px 1px/)
      expect(look.text, name).not.toBe(look.page)
    }
  })
}
