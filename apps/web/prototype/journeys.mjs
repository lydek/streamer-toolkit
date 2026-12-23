// Walks what a streamer does in the prototype app, records every step (target, page, feedback, screenshot) and judges
// whether the path is hard to use (journey-score.mjs). It reports, it is no gate: the exit code is 1 only when a path
// cannot be finished or a page throws.
//   node apps/web/prototype/journeys.mjs [--all] [--only <id,id>] [--out docs/archive/ui-journeys]
// `--all` walks them under every data volume, window size and look of journey-cases.mjs (minutes); without it, one.
// shortcut: the prototype only; take the app's mock from audit.mjs when the app itself needs judging.
import { spawnSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { chromium } from '@playwright/test'
import { preview } from 'vite'
import { BASE, CASES, LISTS, changeAnswers } from './journey-cases.mjs'
import { checkOut, clearShots } from './journey-out.mjs'
import { judge, secondsFor } from './journey-score.mjs'

const here = import.meta.dirname
const { values: args } = parseArgs({ options: { all: { type: 'boolean', default: false }, only: { type: 'string' }, out: { type: 'string', default: 'docs/archive/ui-journeys' } } })

const button = (name, exact = true) => (p) => p.getByRole('button', { name, exact })
const inMain = (role, name) => (p) => p.locator('main').getByRole(role, { name, exact: true })
const inDrawer = (role, name) => (p) => p.locator('aside.drawer-aside:not([hidden]), dialog.drawer-dialog[open]').getByRole(role, name && { name, exact: true })
const inDialog = (role, name) => (p) => p.getByRole('dialog').getByRole(role, { name, exact: true })
const link = (nav, name) => (p) => p.getByRole('navigation', { name: nav, exact: true }).getByRole('link', { name })
const text = (t) => (p) => p.getByText(t).filter({ visible: true })

// Every journey starts on the home page with OBS connected. `done` is what the streamer sees when it worked. `needsData`:
// there is nothing to do it on while the lists are empty. A `tab`, `sub` or `page` goes to a group, one of its parts, a page of
// that part (`goTo`).
const JOURNEYS = [
  {
    id: 'next-song', name: '唱完了，換下一首', when: 'live', needsData: true,
    steps: [['click', '點歌磚', button(/^點歌 /)], ['click', '唱完了', inDrawer('button', '唱完了')]],
    done: (p) => inDrawer('paragraph')(p).filter({ hasText: '小幸運' }),
  },
  {
    id: 'approve-song', name: '通過一首待審核的點歌', when: 'live', needsData: true,
    steps: [['click', '待處理：點歌待審核', (p) => p.locator('main').getByRole('link', { name: /^點歌有 \d+ 首待審核/ })], ['click', '加入待唱', inMain('button', '加入待唱')]],
    done: (p) => p.getByRole('list', { name: '待唱歌單' }).getByRole('listitem').filter({ hasText: '路人甲' }),
  },
  {
    id: 'redemption-done', name: '把點數兌換標成完成', when: 'live', needsData: true,
    steps: [['click', '兌換紀錄磚', button(/^兌換紀錄 /)], ['click', '標成完成', inDrawer('button', '標成完成')]],
    done: text('已標成完成'),
  },
  {
    id: 'redemption-refund', name: '退還一筆點數兌換', when: 'live', needsData: true,
    steps: [['click', '兌換紀錄磚', button(/^兌換紀錄 /)], ['click', '退還點數', inDrawer('button', '退還點數')], ['click', '確認退還', (p) => p.getByRole('dialog', { name: /^退還 / }).getByRole('button', { name: '退還點數', exact: true })]],
    done: (p) => inDrawer('listitem')(p).filter({ hasText: '小魚' }).filter({ hasText: '已退還' }),
  },
  {
    id: 'counter-step', name: '計數器加一', when: 'live', needsData: true,
    steps: [['click', '+1：抽獎次數', button('+1：抽獎次數')]],
    done: button(/^計數器 13/),
  },
  {
    id: 'mute-mic', name: '麥克風靜音', when: 'live',
    steps: [['click', '麥克風靜音', button('麥克風靜音')]],
    done: (p) => p.getByRole('button', { name: '打開麥克風', pressed: true }),
  },
  {
    id: 'play-sound', name: '播一個音效', when: 'live', needsData: true,
    steps: [['click', '歡呼', inMain('button', '歡呼')]],
    done: text('在 OBS 播放「歡呼」'),
  },
  {
    id: 'break-card', name: '蓋上休息卡片', when: 'live',
    steps: [['click', '蓋上休息卡片', inMain('switch', '蓋上休息卡片')]],
    done: (p) => p.getByRole('switch', { name: '蓋上休息卡片', checked: true }),
  },
  {
    id: 'switch-scene', name: '切到「唱歌」場景', when: 'live',
    steps: [['click', '場景與模式磚', button(/^場景與模式 /)], ['click', '唱歌', inDrawer('button', '唱歌')]],
    done: button(/^場景與模式 唱歌/),
  },
  {
    id: 'skip-alert', name: '跳過正在播的特效', when: 'live', needsData: true,
    steps: [['click', '呈現佇列磚', button(/^呈現佇列 /)], ['click', '跳過', inDrawer('button', '跳過')]],
    done: button(/^呈現佇列 1/),
  },
  {
    id: 'shoutout', name: '推薦一個頻道', when: 'live',
    steps: [['click', '推薦頻道磚', button(/^推薦頻道 /)], ['fill', '頻道帳號', inDrawer('textbox', '要推薦的頻道帳號'), 'pianocat'], ['click', '推薦', inDrawer('button', '推薦')]],
    done: text('已推薦並播放 Clip'),
  },
  {
    id: 'saved-poll', name: '開一個常用題目的投票', when: 'live', needsData: true,
    steps: [['click', '投票與預測磚', button(/^投票與預測 /)], ['click', '結束並開始：今晚玩哪款？', inDrawer('button', '結束並開始：今晚玩哪款？')]],
    // A notification beside the docked drawer, the drawer's own line where it covers the page.
    done: text('已開始投票'),
  },
  {
    id: 'start-poll', name: '開一個新的投票', when: 'live',
    steps: [
      ['click', '投票與預測磚', button(/^投票與預測 /)], ['fill', '題目', inDrawer('textbox', '題目'), '下一首唱什麼？'], ['fill', '選項 1', inDrawer('textbox', '選項 1'), '晴天'],
      ['fill', '選項 2', inDrawer('textbox', '選項 2'), '小幸運'], ['click', '開始', (p) => inDrawer('form', '開新的')(p).getByRole('button')],
    ],
    done: text('已開始投票'),
  },
  {
    id: 'start-poll-page', name: '在投票頁開新的投票', when: 'live',
    steps: [
      ['tab', '互動', /^互動/], ['sub', '投票與預測', /^投票與預測/],
      ['fill', '題目', inMain('textbox', '題目'), '下一首唱什麼？'], ['fill', '選項 1', inMain('textbox', '選項 1'), '晴天'],
      ['fill', '選項 2', inMain('textbox', '選項 2'), '小幸運'], ['click', '開始', (p) => p.getByRole('region', { name: '開新的' }).getByRole('button', { name: /開始$/ })],
    ],
    done: (p) => p.getByRole('region', { name: '投票', exact: true }).getByText('0 票', { exact: true }),
  },
  {
    id: 'stream-title', name: '改直播標題', when: 'live',
    steps: [['sub', '直播資訊', '直播資訊'], ['fill', '標題', inMain('textbox', '標題'), '今晚唱到掛'], ['click', '更新到 Twitch', inMain('button', '更新到 Twitch')]],
    done: text('已更新 Twitch 上的直播資訊'),
  },
  {
    id: 'add-timer', name: '新增定時訊息', when: 'setup',
    steps: [
      ['tab', '聊天', /^聊天/], ['sub', '聊天機器人', /^聊天機器人/], ['page', '定時訊息', '定時訊息'],
      ['click', '新增定時訊息', inMain('button', '新增定時訊息')], ['fill', '名稱', inDialog('textbox', '名稱'), '追隨提醒'],
      ['fill', '訊息', inDialog('textbox', '訊息'), '喜歡的話按個追隨'], ['click', '儲存', inDialog('button', '儲存')],
    ],
    done: (p) => p.getByRole('rowheader', { name: '追隨提醒' }),
  },
  {
    id: 'add-command', name: '新增聊天指令', when: 'setup',
    steps: [
      ['tab', '聊天', /^聊天/], ['sub', '聊天機器人', /^聊天機器人/], ['click', '新增指令', inMain('button', '新增指令')],
      ['fill', '指令', inDialog('textbox', '指令'), '!ig'], ['fill', '回覆', inDialog('textbox', '回覆'), 'instagram.com/example'], ['click', '儲存', inDialog('button', '儲存')],
    ],
    done: (p) => p.getByRole('rowheader', { name: '!ig' }),
  },
  {
    id: 'add-song', name: '歌單新增一首歌', when: 'setup',
    steps: [
      ['tab', '點歌', /^點歌/], ['sub', '歌單', /^歌單/], ['click', '新增歌曲', inMain('button', '新增歌曲')],
      ['fill', '歌名', inDialog('textbox', '歌名'), '小幸運'], ['fill', '歌手', inDialog('textbox', '歌手'), '田馥甄'], ['click', '儲存', inDialog('button', '儲存')],
    ],
    done: (p) => p.getByRole('rowheader', { name: '小幸運' }),
  },
  {
    id: 'add-reward', name: '新增點數獎勵', when: 'setup',
    steps: [
      ['tab', '互動', /^互動/], ['sub', '頻道點數', /^頻道點數/], ['click', '新增獎勵', inMain('button', '新增獎勵')],
      ['fill', '名稱', inDialog('textbox', '名稱'), '做十下伏地挺身'], ['fill', '點數', inDialog('spinbutton', '點數'), '1000'], ['click', '儲存', inDialog('button', '儲存')],
    ],
    done: (p) => p.getByRole('button', { name: /做十下伏地挺身/ }),
  },
  {
    id: 'alert-template', name: '把特效換成「橫幅」樣板', when: 'setup',
    steps: [['tab', '互動', /^互動/], ['click', '橫幅', inMain('radio', /^橫幅/)]],
    done: (p) => p.getByRole('radio', { name: /^橫幅/, checked: true }),
  },
]

const only = args.only?.split(',')
const unknown = only?.filter((id) => !JOURNEYS.some((j) => j.id === id)) ?? []
if (unknown.length) throw new Error(`--only has unknown ids: ${unknown.join(', ')}`)
const journeys = JOURNEYS.filter((j) => !only || only.includes(j.id))
const cases = args.all ? CASES : [BASE]
const queue = cases.flatMap((c) => journeys.filter((j) => !(j.needsData && c.data === '空')).map((j) => [j, c]))

const out = resolve(here, '../../..', args.out)
checkOut(out)

// What the page says right now, without clocks and countdowns, which change on their own.
const stateOf = async (page) => (await page.locator('body').ariaSnapshot()).replace(/\d+:\d\d(:\d\d)?|\d+ ?秒/g, '#')
const pathOf = (page) => new URL(page.url()).pathname.replace(/^\/admin/, '') || '/'

const measure = (el) =>
  el.evaluate((node) => {
    const box = () => node.getBoundingClientRect()
    const seen = () => {
      const r = box()
      const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)
      return !!hit && (node.contains(hit) || !!hit.closest('label')?.contains(node) || !!node.parentElement?.matches('.p-toggleswitch, .p-radiobutton, .p-checkbox') && node.parentElement.contains(hit))
    }
    // As drawn: the browser mixes and converts the colours, whatever notation and transparency the theme uses.
    const contrast = () => {
      const texts = document.createTreeWalker(node, NodeFilter.SHOW_TEXT)
      let from = node
      while (texts.nextNode()) if (texts.currentNode.data.trim()) { from = texts.currentNode.parentElement; break }
      const layers = []
      for (let el = from; el; el = el.parentElement) {
        const style = getComputedStyle(el)
        if (style.backgroundImage !== 'none') return null
        layers.unshift(style.backgroundColor)
      }
      const g = new OffscreenCanvas(1, 1).getContext('2d')
      const paint = (color) => { g.fillStyle = color; g.fillRect(0, 0, 1, 1) }
      const light = () => {
        const [r, gr, b] = [...g.getImageData(0, 0, 1, 1).data].map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4))
        return 0.2126 * r + 0.7152 * gr + 0.0722 * b
      }
      layers.forEach(paint)
      const back = light()
      paint(getComputedStyle(from).color)
      const front = light()
      return (Math.max(back, front) + 0.05) / (Math.min(back, front) + 0.05)
    }
    const hidden = !seen()
    const middle = box()
    const underToast = hidden && !!document.elementFromPoint(middle.x + middle.width / 2, middle.y + middle.height / 2)?.closest('[data-pc-name=toast]')
    const offScreen = hidden && !underToast
    if (hidden) node.scrollIntoView({ block: 'center' })
    // A click on its label works too, so the label is part of a checkbox's or radio's target.
    const label = node.matches('input[type=checkbox], input[type=radio]') && node.closest('label')
    const { x, y, width, height } = label ? label.getBoundingClientRect() : box()
    const isButton = node.matches('button, a')
    // Icon fonts draw private-use characters, which are no text.
    const iconOnly = isButton && !node.innerText.replace(/[\uE000-\uF8FF\s]/g, '')
    return { offScreen, underToast, iconOnly, x, y, width: Math.round(width), height: Math.round(height), contrast: isButton ? contrast() : null }
  })

/** Playwright's reason, from the log of its retries. */
const whyNot = (log) => {
  const over = /(<[^\n]+) intercepts pointer events/.exec(log)?.[1]
  return log.includes('not enabled') ? '停用中' : over ? `被 ${over.slice(0, 120)} 擋住` : log.split('\n')[0]
}

/**
 * The clicks that go somewhere, in the navigation this window has. A desktop window has a path in the bar (NavCrumb.vue):
 * one click opens a part of it, another picks from its list. A phone has rows of tabs, the last main ones behind 「更多」.
 */
async function goTo(page, level, label, name) {
  const nav = page.getByRole('navigation', { name: '功能分頁', exact: true })
  const parts = nav.locator('ol > li:has(> button, > .stack)')
  if (await parts.first().isVisible()) {
    const part = parts.nth(['tab', 'sub', 'page'].indexOf(level))
    const opener = part.locator('button')
    await opener.waitFor().catch(() => { throw new Error(`找不到路徑上選「${label}」的那一層`) })
    return [['click', `路徑：${(await opener.innerText()).trim()}`, () => opener], ['click', label, () => part.getByRole('link', { name })]]
  }
  if (level === 'sub') return [['click', label, link('子分頁', name)]]
  if (level === 'page') return [['click', label, (p) => p.locator('main').getByRole('navigation').getByRole('link', { name })]]
  if (await nav.getByRole('link', { name }).first().isVisible()) return [['click', label, link('功能分頁', name)]]
  return [['click', '更多', () => nav.getByRole('button', { name: '更多', exact: true })], ['click', label, (p) => p.getByRole('menuitem', { name })]]
}

async function walk(browser, origin, journey, setting) {
  const { width, height, data, settings } = setting
  const context = await browser.newContext({ viewport: { width, height }, locale: 'zh-TW', reducedMotion: 'reduce' })
  await context.addInitScript(changeAnswers, { data, settings, lists: LISTS })
  const page = await context.newPage()
  page.setDefaultTimeout(5000)
  // A step that throws can still end where it should. A production build only logs what a component throws.
  const thrown = []
  page.on('pageerror', (e) => thrown.push(e.message.split('\n')[0]))
  page.on('console', (m) => m.type() === 'error' && thrown.push(m.text().split('\n')[0]))
  const steps = []
  let error = null
  const shots = []
  const shoot = async () => shots.push(await page.screenshot({ type: 'jpeg', quality: 70 }))
  try {
    await page.goto(`${origin}/admin/${data === '空' ? '?contest=none' : ''}`, { timeout: 60_000 })
    await page.locator('button[data-drawer-tile]').first().waitFor({ timeout: 30_000 })
    await page.waitForLoadState('networkidle').catch(() => {})
    await page.evaluate(() => window.__fake.publish('obs.status', { state: 'connected', reason: null }))
    await page.getByRole('button', { name: /OBS.*沒有連上/ }).waitFor({ state: 'detached' })
    const todo = [...journey.steps]
    while (todo.length) {
      const [action, label, find, value] = todo.shift()
      if (['tab', 'sub', 'page'].includes(action)) {
        todo.unshift(...(await goTo(page, action, label, find)))
        continue
      }
      const target = find(page).first()
      const from = pathOf(page)
      const step = { n: steps.length + 1, action, label, text: value, from }
      await target.waitFor().catch(() => { throw new Error(`第 ${step.n} 步找不到「${label}」`) })
      Object.assign(step, await measure(target))
      // Kept before it is tried, so the report shows where an unfinished path stopped.
      steps.push(step)
      await shoot()
      const before = await stateOf(page)
      if (action === 'fill') await target.fill(value)
      else await target.click().catch((e) => { throw new Error(`第 ${step.n} 步按不了「${label}」：${whyNot(e.message)}`) })
      const until = Date.now() + 1000
      do step.responded = (await stateOf(page)) !== before
      while (!step.responded && Date.now() < until)
      step.to = pathOf(page)
      await page.waitForLoadState('networkidle').catch(() => {})
      step.to = pathOf(page)
    }
    await journey.done(page).first().waitFor().catch(() => { throw new Error('步驟都做完了，但看不到完成的結果') })
  } catch (e) {
    error = e.message.split('\n')[0]
  }
  if (thrown.length) error ??= `頁面出錯：${thrown[0]}`
  await shoot().catch(() => {})
  await context.close()
  return { id: journey.id, case: setting.name, steps, error, shots, ...judge({ when: journey.when, steps, error }) }
}

const esc = (s) => String(s).replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`)
const RANK = ['走不完', '難用', '可改善', '順手']
const WHEN = { live: '直播中', setup: '開播前設定' }
const badge = (verdict) => `<b class="v${RANK.indexOf(verdict)}">${verdict}</b>`
const findings = (r) => [r.error, ...r.major, ...r.minor].filter(Boolean)

/** The runs of one journey that ended the same way, the first case of each standing for it. */
function groupsOf(runs) {
  const groups = Map.groupBy(runs, (r) => JSON.stringify([r.verdict, ...findings(r)]))
  return [...groups.values()].sort((a, b) => RANK.indexOf(a[0].verdict) - RANK.indexOf(b[0].verdict) || b.length - a.length)
}

function html(results) {
  const of = (j, c) => results.find((r) => r.id === j.id && r.case === c.name)
  const worst = (j) => Math.min(...results.filter((r) => r.id === j.id).map((r) => RANK.indexOf(r.verdict)))
  const sorted = [...journeys].sort((a, b) => worst(a) - worst(b))
  const cell = (r) => (r ? `<td class="v${RANK.indexOf(r.verdict)}" title="${esc([r.case, r.verdict, ...findings(r)].join('\n'))}">${r.verdict}<br><small>${r.steps.length} 步</small>` : '<td><small>不適用</small>')
  // One row per case: there are more cases than journeys, and a wide table hides its columns.
  const matrix = `<div class="wide"><table><thead><tr><th>條件${sorted.map((j) => `<th><a href="#${j.id}">${esc(j.name)}</a>`).join('')}<tbody>${cases.map((c) => `<tr><th>${esc(c.name)}${sorted.map((j) => cell(of(j, c))).join('')}`).join('')}</table></div>`
  const figure = (group, c, s) => `<figure><div class="shot"><img loading="lazy" src="${group.files[s.n - 1]}" alt="" style="aspect-ratio:${c.width}/${c.height}"><i style="left:${(s.x / c.width) * 100}%;top:${(s.y / c.height) * 100}%;width:${(s.width / c.width) * 100}%;height:${(s.height / c.height) * 100}%"></i></div>
<figcaption>${s.n}. ${s.action === 'fill' ? '輸入' : '點'}「${esc(s.label)}」${s.text ? `：${esc(s.text)}` : ''}<br><small>${s.width}×${s.height}px · ${secondsFor(s).toFixed(1)} 秒${s.from === s.to ? '' : ` · 到 ${s.to}`}</small></figcaption></figure>`
  const block = (group) => {
    const [r] = group
    const c = cases.find((x) => x.name === r.case)
    return `<details${RANK.indexOf(r.verdict) < 2 ? ' open' : ''}><summary>${badge(r.verdict)} ${group.length} 種條件 · ${r.steps.length} 步 · 約 ${r.seconds.toFixed(0)} 秒 · 換頁 ${r.pages}</summary>
<p><small>${group.map((x) => esc(x.case)).join('、')}</small></p><ul>${findings(r).map((x) => `<li>${esc(x)}`).join('')}</ul>
<div class="strip" style="--w:${Math.round(Math.min(420, (c.width / c.height) * 420))}px">${r.steps.map((s) => figure(group, c, s)).join('')}<figure><img loading="lazy" src="${group.files.at(-1)}" alt="" style="aspect-ratio:${c.width}/${c.height}"><figcaption>結束</figcaption></figure></div></details>`
  }
  return `<!doctype html><html lang="zh-TW"><meta charset="utf-8"><title>操作路徑走查</title><style>
:root{color-scheme:light dark}body{font:15px/1.6 system-ui,sans-serif;margin:2rem auto;max-width:1400px;padding:0 1rem}
.wide{overflow:auto;max-height:85vh}table{border-collapse:collapse;font-size:13px}td,th{text-align:left;padding:.3rem .5rem;border-bottom:1px solid #8884;vertical-align:top;min-width:4.5rem}
thead th{position:sticky;top:0;background:Canvas;z-index:1}tbody th{position:sticky;left:0;background:Canvas;white-space:nowrap}
.strip{display:flex;gap:1rem;overflow-x:auto;padding-bottom:1rem}figure{margin:0;flex:0 0 var(--w)}.shot{position:relative}img{width:100%;display:block;box-sizing:border-box;outline:1px solid #8886}
.covers{display:grid;grid-template-columns:repeat(auto-fill,minmax(260px,1fr));gap:1rem}
.shot i{position:absolute;outline:3px solid #e11d48;outline-offset:2px}
.v0,.v1{color:light-dark(#b91c1c,#fca5a5);font-weight:600}.v2{color:light-dark(#92400e,#fcd34d)}.v3{color:light-dark(#166534,#86efac)}
</style><h1>操作路徑走查</h1><p>原型 app，從首頁開始，共 ${cases.length} 種條件、${results.length} 次走查。秒數是 KLM 估計值，用來比較路徑，不是實測。</p>
${matrix}<details><summary>各條件的首頁</summary><div class="covers">${cases.map((c, i) => (covers[i] ? `<figure><img loading="lazy" src="${covers[i]}" alt=""><figcaption>${esc(c.name)}</figcaption></figure>` : '')).join('')}</div></details>${sorted.map((j) => `<section id="${j.id}"><h2>${esc(j.name)} <small>${WHEN[j.when]}</small></h2>${grouped.get(j.id).map(block).join('')}</section>`).join('')}</html>`
}

// Built in a process of its own, as accept.mjs does; far quicker to load than the dev server, once per walk.
const configFile = resolve(here, 'vite.config.ts')
const built = spawnSync(process.execPath, [resolve(here, '../node_modules/vite/bin/vite.js'), 'build', '--config', configFile], { encoding: 'utf8' })
if (built.status !== 0) throw new Error(built.stderr)
const site = await preview({ configFile })
let browser
const results = []
try {
  const origin = site.resolvedUrls.local[0].replace(/\/$/, '')
  browser = await chromium.launch()
  await Promise.all(Array.from({ length: 6 }, async () => {
    for (let next; (next = queue.shift()); ) results.push(await walk(browser, origin, ...next))
  }))
} finally {
  await browser?.close()
  await new Promise((done) => site.httpServer.close(done))
}
const order = new Map(cases.map((c, i) => [c.name, i]))
results.sort((a, b) => order.get(a.case) - order.get(b.case))
clearShots(out, JOURNEYS.map((j) => j.id))
const grouped = new Map(journeys.map((j) => [j.id, groupsOf(results.filter((r) => r.id === j.id))]))
for (const [id, groups] of grouped) {
  groups.forEach((group, g) => {
    group.files = group[0].shots.map((image, i) => {
      const file = `shots/${id}-${g + 1}-${i + 1}.jpg`
      writeFileSync(resolve(out, file), image)
      return file
    })
  })
}
// The home page under each condition: runs that ended alike share their pictures, so a look would not be seen anywhere else.
const covers = cases.map((c, i) => {
  const file = `shots/case-${i + 1}.jpg`
  const image = results.find((r) => r.case === c.name)?.shots[0]
  if (image) writeFileSync(resolve(out, file), image)
  return image && file
})
for (const r of results) delete r.shots
writeFileSync(resolve(out, 'journeys.json'), `${JSON.stringify(results, null, 2)}\n`)
writeFileSync(resolve(out, 'index.html'), html(results))
for (const j of journeys) {
  console.log(j.name)
  for (const group of grouped.get(j.id)) {
    const [r] = group
    console.log(`  ${r.verdict}  ${group.length} 種條件（${group.slice(0, 4).map((x) => x.case).join('、')}${group.length > 4 ? '…' : ''}）${r.steps.length} 步`)
    for (const line of findings(r)) console.log(`      ${line}`)
  }
}
console.log(`\n${results.length} 次走查：${RANK.map((v) => `${v} ${results.filter((r) => r.verdict === v).length}`).join('、')}\n${resolve(out, 'index.html')}`)
process.exitCode = results.some((r) => r.error) ? 1 : 0
