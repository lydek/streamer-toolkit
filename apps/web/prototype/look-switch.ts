// The prototype's corner switch for the look: palette and type, each choice applied at once (looks.ts).
import { watch } from 'vue'
import { PALETTES, ROOMY, palette, roomy, startLooks } from './looks'
import './many-switch.css'

if (window === window.top) {
  startLooks()
  const box = document.createElement('details')
  box.className = 'proto-nav proto-look'
  const summary = document.createElement('summary')
  summary.setAttribute('aria-label', '外觀')
  const panel = document.createElement('div')
  panel.setAttribute('role', 'group')
  panel.setAttribute('aria-label', '外觀')
  const make = (label: string, hint: string | undefined, onClick: () => void) => {
    const button = document.createElement('button')
    button.type = 'button'
    button.innerHTML = `${label}<small></small>`
    button.querySelector('small')!.textContent = hint ?? ''
    button.addEventListener('click', onClick)
    panel.append(button)
    return button
  }
  const colors = PALETTES.map((p) => [p, make(p.label, p.hint, () => (palette.value = p.id))] as const)
  const sep = document.createElement('hr')
  panel.append(sep)
  const types = ROOMY.map((r) => [r, make(r.label, 'hint' in r ? r.hint : undefined, () => (roomy.value = r.id))] as const)
  const show = () => {
    summary.textContent = `外觀：${PALETTES.find((p) => p.id === palette.value)?.label}${roomy.value === 'on' ? '・寬鬆' : ''}`
    for (const [p, b] of colors) b.setAttribute('aria-pressed', String(p.id === palette.value))
    for (const [r, b] of types) b.setAttribute('aria-pressed', String(r.id === roomy.value))
  }
  watch([palette, roomy], show, { immediate: true })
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
