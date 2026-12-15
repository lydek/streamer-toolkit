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
