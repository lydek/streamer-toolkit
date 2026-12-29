// A variable put in by a chip is taken back by Ctrl+Z, like typing. Only a real browser keeps that history.
import { expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

const modules = [{ id: 'bot', enabled: true, closed: false }]

test('Ctrl+Z takes back the variable alone, not the text typed before it', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/bot/timers', (r) => r.fulfill({ json: [] }))
  await page.goto('/admin/timers')
  await page.getByRole('button', { name: zh.bot.timers.add }).click()
  const message = page.locator('#timer-message')
  await message.pressSequentially('開台了')
  await message.press('ArrowLeft')
  await page.getByRole('button', { name: zh.bot.vars.uptime }).click()
  await expect(message).toHaveValue(`開台{${zh.bot.vars.uptime}}了`)
  await message.press('Control+z')
  await expect(message).toHaveValue('開台了')
})

test('a field that saves as it changes also saves the undo', async ({ page }) => {
  await mockAdmin(page, { modules })
  const greet = { enabled: true, message: '嗨' }
  let greetings = { follow: greet, first_chat: greet, returning: { ...greet, days: 7, post: false }, sub: greet, raid: greet, bits: { enabled: true, small: '嗨', medium: '嗨', large: '嗨' } }
  const saved: string[] = []
  await page.route('**/api/admin/bot/greetings', (r) => {
    if (r.request().method() === 'PUT') {
      greetings = r.request().postDataJSON()
      saved.push(greetings.follow.message)
    }
    return r.fulfill({ json: greetings })
  })
  await page.goto('/admin/greetings')
  const follow = page.locator('#greet-follow')
  await follow.press('End')
  await page.getByRole('button', { name: zh.bot.vars.user }).click()
  await expect.poll(() => saved.at(-1)).toBe(`嗨{${zh.bot.vars.user}}`)
  await follow.press('Control+z')
  await expect(follow).toHaveValue('嗨')
  await expect.poll(() => saved.at(-1)).toBe('嗨')
})

test('the card title takes back a chip and a variable erased by Backspace', async ({ page }) => {
  await mockAdmin(page)
  const style = { preset: 'simple', background_color: '#181624', stamp_color: '#d8b7ff', per_row: 10, title: '集點卡', description: '', animation: 'slide', show_repeat: false }
  await page.route('**/api/admin/checkin/card-style', (r) => r.fulfill({ json: style }))
  await page.route('**/api/admin/checkin/packs', (r) => r.fulfill({ json: [] }))
  await page.goto('/admin/card-style')
  const title = page.locator('#cs-title')
  await title.press('End')
  const chip = page.locator('.var-input button.var').first()
  const name = await chip.textContent()
  await chip.click()
  await expect(title).toHaveValue(`集點卡#${name}#`)
  await title.press('Backspace')
  await expect(title).toHaveValue('集點卡')
  await title.press('Control+z')
  await expect(title).toHaveValue(`集點卡#${name}#`)
  await title.press('Control+z')
  await expect(title).toHaveValue('集點卡')
})
