// Shared browser DOM checks for responsive layout invariants, Prototype-vs-App structure parity, and objective UX friction signals.
// Uses erasable TypeScript syntax only so Node 24 can import it directly from `.mjs` scripts without a build step.
import type { Page } from '@playwright/test'

export const E2E_VIEWPORTS = [
  [1920, 1080],
  [1280, 720],
  [768, 1024],
  [390, 844],
  [320, 640],
] as const

export const AUDIT_VIEWPORTS = [
  [1440, 900],
  [1280, 720],
  [1280, 560],
  [768, 1024],
  [390, 844],
  [320, 640],
] as const

export interface LayoutIssues {
  overflow: boolean
  overflowPx: number
  collapsed: string[]
  clipped: string[]
  wrappedButtons: string[]
  obscured: string[]
}

export interface ControlSummary {
  role: string
  name: string
  disabled: boolean
}

export interface UxFriction {
  duplicateHeadings: string[]
  unexplainedDisabled: string[]
  crowdedRows: string[]
  smallTouchTargets: string[]
  longDescriptions: string[]
  inputCount: number
  buttonCount: number
}

export interface ModernWebSignals {
  clickableNonButtons: string[]
  namelessControls: string[]
  unlabelledInputs: string[]
  missingImgAlt: number
  nonNativeSwitch: number
  headingSkips: string[]
}

export interface PageStructure {
  h1: string
  subtitle: string
  headings: string[]
  tableHeaders: string[]
  controls: ControlSummary[]
  friction: UxFriction
  modernWeb: ModernWebSignals
}

/** Collects layout issues inside the active page at its current viewport size. */
export async function collectLayoutIssues(page: Page, rootSelector = 'main'): Promise<LayoutIssues> {
  return page.evaluate((rootSel) => {
    const vw = document.documentElement.clientWidth
    const vh = document.documentElement.clientHeight
    const root = document.querySelector<HTMLElement>(rootSel) ?? document.body
    // A drawer sits in the top layer or a sticky aside: its own content box overflows, never the document.
    const pane = rootSel === 'main' ? null : root.querySelector<HTMLElement>('.drawer-content')
    const overflowPx = Math.max(
      0,
      Math.round(document.documentElement.scrollWidth - vw),
      pane ? Math.round(pane.scrollWidth - pane.clientWidth) : 0,
    )
    const overflow = overflowPx > 1
    const BLOCKS = new Set(['TABLE', 'UL', 'OL', 'DETAILS', 'SECTION', 'DIV', 'FORM', 'FIELDSET'])
    const collapsed: string[] = []
    const clipped: string[] = []
    const wrappedButtons: string[] = []
    const obscured: string[] = []
    const atScrollBottom = document.documentElement.scrollHeight - (window.scrollY + vh) <= 4

    const labelOf = (el: HTMLElement) => {
      const text = (el.getAttribute('aria-label') || el.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 32)
      const cls = [...el.classList].slice(0, 2).map((c) => `.${c}`).join('')
      return text ? `${el.tagName.toLowerCase()}${cls}("${text}")` : `${el.tagName.toLowerCase()}${cls}`
    }

    const isVisible = (el: HTMLElement, style: CSSStyleDeclaration) => {
      if (el.closest('.sr-only, .p-hidden-accessible, [hidden], dialog:not([open]), [aria-hidden="true"]')) return false
      if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') return false
      if (!el.offsetParent && style.position !== 'fixed') return false
      const r = el.getBoundingClientRect()
      return r.width > 0 && r.height > 0
    }

    // shortcut: an `overflow-y: auto` box also computes `overflow-x: auto`, so a control overflowing one sideways counts
    // as scrolled, not clipped; the drawer pane is measured above, add others here when a page needs it.
    const inHorizontalScroller = (el: HTMLElement) => {
      let p = el.parentElement
      while (p && p !== document.body) {
        const ps = getComputedStyle(p)
        if ((ps.overflowX === 'auto' || ps.overflowX === 'scroll') && p.scrollWidth > p.clientWidth + 2) return true
        p = p.parentElement
      }
      return false
    }

    // Scrolled out of an ancestor scroll pane: hidden by that pane, not covered by a fixed bar.
    const outsideScrollPane = (el: HTMLElement, r: DOMRect) => {
      for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
        if (getComputedStyle(p).overflowY === 'visible') continue
        const pr = p.getBoundingClientRect()
        if (r.top < pr.top - 2 || r.bottom > pr.bottom + 2) return true
      }
      return false
    }

    // 1. Collapsed containers (same rule as layout.e2e.ts)
    for (const el of root.querySelectorAll<HTMLElement>('*')) {
      if (el.closest('.sr-only, [hidden], dialog:not([open]), .p-component')) continue
      const style = getComputedStyle(el)
      // Not isVisible: a container squeezed to 0px is exactly what this looks for.
      if (style.display === 'none' || style.visibility === 'hidden' || (!el.offsetParent && style.position !== 'fixed')) continue
      const sizeContainer = style.containerType !== 'normal'
      const stackBlock =
        !!el.parentElement?.classList.contains('stack') &&
        BLOCKS.has(el.tagName) &&
        el.children.length > 0 &&
        !style.display.startsWith('inline')
      if (!sizeContainer && !stackBlock) continue
      const width = el.getBoundingClientRect().width
      if (width < 40) collapsed.push(`${labelOf(el)} ${Math.round(width)}px`)
    }

    // 2. Interactive controls: clipped outside viewport/ancestor, wrapped single-line buttons, or obscured by fixed chrome.
    const INTERACTIVE = 'button, a[href], input:not([type="hidden"]), select, textarea, [role="tab"], [role="switch"]'
    for (const el of root.querySelectorAll<HTMLElement>(INTERACTIVE)) {
      const style = getComputedStyle(el)
      if (!isVisible(el, style)) continue
      const r = el.getBoundingClientRect()

      // Clipped past right viewport edge (ignore controls intentionally inside a horizontally scrollable strip/table)
      if (!inHorizontalScroller(el)) {
        if (r.right > vw + 2) {
          clipped.push(`${labelOf(el)} right=${Math.round(r.right)}>${vw}`)
        } else {
          // Clipped by an overflow:hidden / clip ancestor (table card or flex row)
          let p = el.parentElement
          while (p && p !== document.body) {
            const ps = getComputedStyle(p)
            if (ps.overflowX === 'hidden' || ps.overflowX === 'clip') {
              const pr = p.getBoundingClientRect()
              if (r.right > pr.right + 2 || r.left < pr.left - 2) {
                clipped.push(`${labelOf(el)} clipped by ${labelOf(p)}`)
                break
              }
            }
            p = p.parentElement
          }
        }
      }

      // Unexpected multi-line wrapping on standard single-line buttons (ignore tiles, cards, vertical rail, bottom nav, expression grid)
      if (
        (el.tagName === 'BUTTON' || el.tagName === 'A') &&
        !el.hasAttribute('data-drawer-tile') &&
        !el.classList.contains('tile') &&
        !el.classList.contains('card') &&
        !el.classList.contains('chat-rail') &&
        !el.closest('.tile, .home-grid, .scene-grid, .scene-list, nav.tabs, .expr-grid, .expressions')
      ) {
        const text = (el.textContent || '').replace(/\s+/g, ' ').trim()
        const lineHeight = parseFloat(style.lineHeight) || parseFloat(style.fontSize) * 1.4 || 20
        const padV = (parseFloat(style.paddingTop) || 0) + (parseFloat(style.paddingBottom) || 0)
        const contentH = r.height - padV
        if (text.length > 0 && text.length <= 24 && el.children.length <= 2 && contentH > lineHeight * 1.85 && r.height > 46 && r.height < 80) {
          wrappedButtons.push(`${labelOf(el)} h=${Math.round(r.height)}px`)
        }
      }

      // Obscured by a fixed/sticky bar: ignore content naturally passing behind a fixed bottom nav on a scrollable page
      // unless there is no scroll room left below it (i.e. unreachable even at the bottom of the page).
      // shortcut: only what shows at the current scroll is checked, so on a long page the last controls are not; scroll
      // to the bottom and check again when a bottom bar should be caught there too.
      if (r.top >= 4 && r.bottom <= vh - 4 && r.left >= 4 && r.right <= vw - 4 && !outsideScrollPane(el, r)) {
        const cx = Math.min(vw - 1, Math.max(1, r.left + r.width / 2))
        const cy = Math.min(vh - 1, Math.max(1, r.top + r.height / 2))
        const hit = document.elementFromPoint(cx, cy) as HTMLElement | null
        if (hit && hit !== el && !el.contains(hit) && !hit.contains(el)) {
          let cur: HTMLElement | null = hit
          while (cur && cur !== document.body) {
            const cs = getComputedStyle(cur)
            if (cs.position === 'fixed' || cs.position === 'sticky') {
              const hr = cur.getBoundingClientRect()
              const isBottomBar = hr.top > vh / 2
              if (!isBottomBar || atScrollBottom) {
                obscured.push(`${labelOf(el)} covered by ${labelOf(cur)}`)
              }
              break
            }
            cur = cur.parentElement
          }
        }
      }
    }

    return {
      overflow,
      overflowPx,
      collapsed: [...new Set(collapsed)],
      clipped: [...new Set(clipped)],
      wrappedButtons: [...new Set(wrappedButtons)],
      obscured: [...new Set(obscured)],
    }
  }, rootSelector)
}

/** Extracts semantic structure and objective UX friction signals from `main` (or a drawer/dialog root). */
export async function collectPageStructure(page: Page, rootSelector = 'main'): Promise<PageStructure> {
  return page.evaluate((rootSel) => {
    const root = document.querySelector<HTMLElement>(rootSel) ?? document.body
    const vw = document.documentElement.clientWidth
    const clean = (s: string | null | undefined) => (s ?? '').replace(/\s+/g, ' ').trim()
    // Where a control's name can come from. The labelling elements' text, not only the attribute: an ID that points
    // nowhere names nothing.
    const nameSources = (el: HTMLElement) => {
      const labelledBy = el.getAttribute('aria-labelledby')
      return {
        aria: clean(el.getAttribute('aria-label')),
        labelledText: labelledBy
          ? clean(labelledBy.split(/\s+/).map((id) => document.getElementById(id)?.textContent ?? '').join(' '))
          : '',
        forLabel: el.id ? clean(document.querySelector(`label[for="${CSS.escape(el.id)}"]`)?.textContent) : '',
        wrapLabel: clean(el.closest('label')?.textContent),
      }
    }

    const isVisible = (el: HTMLElement) => {
      if (el.closest('.sr-only, .p-hidden-accessible, [hidden], dialog:not([open]), [aria-hidden="true"]')) return false
      const s = getComputedStyle(el)
      if (s.display === 'none' || s.visibility === 'hidden' || s.opacity === '0') return false
      if (!el.offsetParent && s.position !== 'fixed') return false
      const r = el.getBoundingClientRect()
      return r.width > 0 && r.height > 0
    }

    const h1El = root.querySelector<HTMLElement>('h1')
    const h1 = h1El && isVisible(h1El) ? clean(h1El.textContent) : ''
    const subtitleEl = h1El?.parentElement?.querySelector<HTMLElement>('p, .sub, .subtitle, .muted')
    const subtitle = subtitleEl && subtitleEl !== h1El && isVisible(subtitleEl) ? clean(subtitleEl.textContent) : ''

    const headings: string[] = []
    const duplicateHeadings: string[] = []
    const seenHeadings = new Set<string>()
    for (const h of root.querySelectorAll<HTMLElement>('h2, h3, h4')) {
      if (!isVisible(h)) continue
      const text = clean(h.textContent)
      if (!text) continue
      if (seenHeadings.has(text)) duplicateHeadings.push(text)
      seenHeadings.add(text)
      headings.push(`${h.tagName.toLowerCase()}:${text}`)
    }

    const tableHeaders: string[] = []
    for (const th of root.querySelectorAll<HTMLElement>('th')) {
      if (!isVisible(th)) continue
      const text = clean(th.textContent)
      if (text) tableHeaders.push(text)
    }

    const controls: ControlSummary[] = []
    const unexplainedDisabled: string[] = []
    const smallTouchTargets: string[] = []
    let inputCount = 0
    let buttonCount = 0

    const INTERACTIVE = 'button, a[href], input:not([type="hidden"]), select, textarea, [role="tab"], [role="switch"], [role="combobox"]'
    for (const el of root.querySelectorAll<HTMLElement>(INTERACTIVE)) {
      if (!isVisible(el)) continue
      const tag = el.tagName.toLowerCase()
      const role = el.getAttribute('role') || (tag === 'a' ? 'link' : tag === 'input' ? (el.getAttribute('type') || 'text') : tag)
      const { aria, labelledText, forLabel, wrapLabel } = nameSources(el)
      const placeholder = clean(el.getAttribute('placeholder'))
      const name = aria || labelledText || forLabel || clean(el.textContent) || placeholder || wrapLabel || `[${role}]`
      const disabled =
        (el as HTMLButtonElement).disabled === true ||
        el.getAttribute('aria-disabled') === 'true'

      controls.push({ role, name: name.slice(0, 60), disabled })
      if (role === 'button') buttonCount++
      if (['text', 'number', 'search', 'url', 'password', 'select', 'textarea', 'combobox', 'checkbox', 'switch'].includes(role)) {
        inputCount++
      }

      if (role === 'button' && disabled) {
        const hasHint = !!(el.getAttribute('title') || el.getAttribute('aria-describedby'))
        if (!hasHint && name !== '[button]') unexplainedDisabled.push(name.slice(0, 40))
      }

      if (vw <= 480 && role !== 'link') {
        const target = (role === 'radio' || role === 'checkbox') ? (el.closest<HTMLElement>('label') ?? el) : el
        const r = target.getBoundingClientRect()
        if (Math.min(r.width, r.height) < 32) {
          smallTouchTargets.push(`${role}("${name.slice(0, 24)}") ${Math.round(r.width)}x${Math.round(r.height)}`)
        }
      }
    }

    // Crowded action rows: a flex/row container or table cell with >= 4 visible buttons
    const crowdedRows: string[] = []
    for (const container of root.querySelectorAll<HTMLElement>('td, .actions, .row-actions, .bar, .toolbar, header, footer')) {
      if (!isVisible(container)) continue
      const btns = [...container.children].filter(
        (c): c is HTMLElement => c instanceof HTMLElement && (c.tagName === 'BUTTON' || c.tagName === 'A') && isVisible(c),
      )
      if (btns.length >= 4) {
        crowdedRows.push(`${container.tagName.toLowerCase()}(${btns.length} btns: ${btns.slice(0, 3).map((b) => clean(b.textContent)).join(', ')}…)`)
      }
    }

    // Long helper descriptions (> 90 chars)
    const longDescriptions: string[] = []
    for (const p of root.querySelectorAll<HTMLElement>('p, .hint, .desc, .muted, small')) {
      if (!isVisible(p) || p.closest('table, pre, code')) continue
      const text = clean(p.textContent)
      if (text.length > 90) longDescriptions.push(`${text.slice(0, 45)}… (${text.length}字)`)
    }

    // Modern Web Guidance runtime checks
    const clickableNonButtons: string[] = []
    for (const el of root.querySelectorAll<HTMLElement>('div[role="button"], span[role="button"]')) {
      if (!isVisible(el) || el.closest('.p-component')) continue
      clickableNonButtons.push(`${el.tagName.toLowerCase()}("${clean(el.textContent).slice(0, 24)}")`)
    }

    const namelessControls: string[] = []
    const unlabelledInputs: string[] = []
    for (const el of root.querySelectorAll<HTMLElement>('button, a[href], input:not([type="hidden"]), select, textarea')) {
      if (!isVisible(el)) continue
      const tag = el.tagName.toLowerCase()
      const { aria, labelledText, forLabel, wrapLabel } = nameSources(el)
      const text = clean(el.textContent)
      if (tag === 'button' || tag === 'a') {
        const imgAlt = [...el.querySelectorAll('img[alt]')].some((img) => clean(img.getAttribute('alt')))
        if (!aria && !labelledText && !text && !imgAlt && !clean(el.getAttribute('title'))) {
          namelessControls.push(`${tag}.${[...el.classList].slice(0, 2).join('.')}`)
        }
      } else if (!aria && !labelledText && !forLabel && !wrapLabel && !clean(el.getAttribute('title'))) {
        unlabelledInputs.push(`${tag}[type=${el.getAttribute('type') ?? tag}]`)
      }
    }

    let missingImgAlt = 0
    for (const img of root.querySelectorAll<HTMLImageElement>('img')) {
      if (isVisible(img) && !img.hasAttribute('alt')) missingImgAlt++
    }

    let nonNativeSwitch = 0
    for (const sw of root.querySelectorAll<HTMLInputElement>('input[type="checkbox"][role="switch"]')) {
      if (isVisible(sw) && !sw.hasAttribute('switch')) nonNativeSwitch++
    }

    const headingSkips: string[] = []
    let prevLevel = h1 ? 1 : 0
    for (const h of root.querySelectorAll<HTMLElement>('h1, h2, h3, h4, h5, h6')) {
      if (!isVisible(h)) continue
      const lvl = Number(h.tagName[1])
      if (prevLevel > 0 && lvl - prevLevel > 1) {
        headingSkips.push(`h${prevLevel}→h${lvl}("${clean(h.textContent).slice(0, 20)}")`)
      }
      prevLevel = lvl
    }

    return {
      h1,
      subtitle,
      headings,
      tableHeaders,
      controls,
      friction: {
        duplicateHeadings: [...new Set(duplicateHeadings)],
        unexplainedDisabled: [...new Set(unexplainedDisabled)],
        crowdedRows: [...new Set(crowdedRows)].slice(0, 6),
        smallTouchTargets: [...new Set(smallTouchTargets)].slice(0, 8),
        longDescriptions: [...new Set(longDescriptions)].slice(0, 5),
        inputCount,
        buttonCount,
      },
      modernWeb: {
        clickableNonButtons: [...new Set(clickableNonButtons)].slice(0, 6),
        namelessControls: [...new Set(namelessControls)].slice(0, 6),
        unlabelledInputs: [...new Set(unlabelledInputs)].slice(0, 6),
        missingImgAlt,
        nonNativeSwitch,
        headingSkips: [...new Set(headingSkips)].slice(0, 5),
      },
    }
  }, rootSelector)
}
