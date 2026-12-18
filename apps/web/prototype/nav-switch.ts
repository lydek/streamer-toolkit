// The prototype's own corner switch for how to move around (pages/shell/navStyle.ts): each choice applies at once.
import { watch } from 'vue'
import { NAV_STYLES, navStyle } from './pages/shell/navStyle'
import './many-switch.css'

if (window === window.top) {
  const box = document.createElement('details')
  box.className = 'proto-nav'
  const summary = document.createElement('summary')
  summary.setAttribute('aria-label', '導覽方式')
  const panel = document.createElement('div')
  panel.setAttribute('role', 'group')
  panel.setAttribute('aria-label', '導覽方式')
  const buttons = NAV_STYLES.map((s) => {
    const button = document.createElement('button')
    button.type = 'button'
    button.innerHTML = `${s.label}<small></small>`
    button.querySelector('small')!.textContent = s.hint
    button.addEventListener('click', () => (navStyle.value = s.id))
    panel.append(button)
    return [s, button] as const
  })
  const show = () => {
    summary.textContent = `導覽：${NAV_STYLES.find((s) => s.id === navStyle.value)?.label}`
    for (const [s, b] of buttons) b.setAttribute('aria-pressed', String(s.id === navStyle.value))
  }
  watch(navStyle, show, { immediate: true })
  box.append(summary, panel)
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
