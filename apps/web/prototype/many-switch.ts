// The prototype's own corner switch for how much made-up data the fakes hold (many.ts). The fakes fill their lists once,
// when their modules are evaluated, so a new amount is a new URL and a reload. Its last rows let data flow in (world.ts) and end
// the faked stream.
import { router } from '../src/admin/router'
import { MAX_AMOUNT, amount, withAmount } from './many'
import { setLive } from './pages/_shell/fake'
import { startFlow } from './world'
import './many-switch.css'

const CHOICES: [string, number | null][] = [['預設', null], ['少 10', 10], ['中 30', 30], ['多 100', 100], ['很多 300', 300], ['極多 1000', 1000]]
const go = (n: number | null) => location.assign(withAmount(location.href, n))

// Not in a frame: a preview of the page is not a second place to switch from.
if (window === window.top) {
  const box = document.createElement('details')
  box.className = 'proto-amount'
  const summary = document.createElement('summary')
  summary.textContent = amount === null ? '⋯' : String(amount)
  summary.setAttribute('aria-label', `示範資料量：${amount ?? '預設'}`)
  const panel = document.createElement('div')
  panel.setAttribute('role', 'group')
  panel.setAttribute('aria-label', '示範資料量')
  for (const [label, n] of CHOICES) {
    const button = document.createElement('button')
    button.type = 'button'
    button.textContent = label
    button.setAttribute('aria-pressed', String(n === amount))
    button.addEventListener('click', () => go(n))
    panel.append(button)
  }
  const form = document.createElement('form')
  const input = document.createElement('input')
  Object.assign(input, { type: 'number', min: '1', max: String(MAX_AMOUNT), required: true, value: String(amount ?? 30) })
  input.setAttribute('aria-label', '筆數')
  const apply = document.createElement('button')
  apply.textContent = '套用'
  form.append(input, apply)
  form.addEventListener('submit', (e) => {
    e.preventDefault()
    go(Math.max(1, input.valueAsNumber))
  })
  panel.append(form)
  const flow = document.createElement('div')
  flow.setAttribute('role', 'group')
  flow.setAttribute('aria-label', '每秒流入幾筆')
  flow.append('每秒流入')
  for (const rate of [0, 1, 10, 50]) {
    const button = document.createElement('button')
    button.type = 'button'
    button.textContent = String(rate)
    button.setAttribute('aria-pressed', String(rate === 0))
    button.addEventListener('click', () => {
      startFlow(rate)
      for (const b of flow.querySelectorAll('button')) b.setAttribute('aria-pressed', String(b === button))
    })
    flow.append(button)
  }
  panel.append(flow)
  const stream = document.createElement('div')
  stream.setAttribute('role', 'group')
  stream.setAttribute('aria-label', '直播狀態')
  for (const [label, live] of [['直播中', true], ['已下播', false]] as const) {
    const button = document.createElement('button')
    button.type = 'button'
    button.textContent = label
    button.dataset.live = String(live)
    button.setAttribute('aria-pressed', String(live))
    button.addEventListener('click', () => {
      setLive(live)
      for (const b of stream.querySelectorAll('button')) b.setAttribute('aria-pressed', String(b === button))
    })
    stream.append(button)
  }
  panel.append(stream)
  box.append(summary, panel)
  // Escape is the switch's only while it is open and focused: dialogs and drawers keep theirs.
  box.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !box.open) return
    e.stopPropagation()
    box.open = false
    summary.focus()
  })
  document.addEventListener('pointerdown', (e) => {
    if (box.open && !box.contains(e.target as Node)) box.open = false
  })
  document.body.append(box)
}

// The app's links carry no query; put it back, so a reload of any page keeps the amount.
if (amount !== null)
  router.afterEach(() => {
    const url = withAmount(location.href, amount)
    if (url !== location.href) history.replaceState(history.state, '', url)
  })
