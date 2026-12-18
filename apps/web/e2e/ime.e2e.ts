// The Enter that picks a word in an input method never reaches a page's own key handlers (admin and console).
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin } from './fixtures'

/** Presses Enter twice on a probe input, as an input method (composing) and as a plain key; counts what its handler sees. */
async function seenEnters(page: Page) {
  return page.evaluate(() => {
    const input = document.createElement('input')
    document.body.append(input)
    let seen = 0
    input.addEventListener('keydown', () => seen++)
    const press = (init: KeyboardEventInit) => input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, ...init }))
    press({ isComposing: true })
    const composing = seen
    press({ keyCode: 229 })
    const code229 = seen
    press({})
    return { composing, code229, plain: seen }
  })
}

test('the admin window holds a composing Enter back from handlers', async ({ page }) => {
  await mockAdmin(page)
  await page.goto('/admin/chat')
  await expect(page.locator('#app')).not.toBeEmpty()
  expect(await seenEnters(page)).toEqual({ composing: 0, code229: 0, plain: 1 })
})

test('the console page holds a composing Enter back from handlers', async ({ page }) => {
  await page.route('**/api/console/session', (r) => r.fulfill({ status: 401 }))
  await page.goto('/console/')
  await expect(page.locator('#app')).not.toBeEmpty()
  expect(await seenEnters(page)).toEqual({ composing: 0, code229: 0, plain: 1 })
})
