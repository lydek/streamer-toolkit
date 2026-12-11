// The only script in TemplateCanvas.vue's sandboxed frame. A classic same-origin file, because the frame inherits the
// prototype's `script-src 'self'`. It draws what the parent posts (see `scene` in render.ts) and posts back where
// things ended up: the parent cannot read this document, and this one cannot reach the parent's.
;(() => {
  const root = document.getElementById('f')
  let scene
  let nodes = []
  // The offset each nudged part is drawn with, which its reported box includes.
  let applied = {}

  const px = (n) => `${((n / scene.width) * 100).toFixed(3)}cqw`

  // Prototype only: the inline values stand in for the template's style.css and layout.css, which custom.css overrides in
  // the app, so an extra CSS rule takes them away.
  function yieldInline(rules) {
    for (const r of rules) {
      if (r.media && !matchMedia(r.media.mediaText).matches) continue
      if (r.conditionText && r.constructor.name === 'CSSSupportsRule' && !CSS.supports(r.conditionText)) continue
      if (!r.selectorText && r.cssRules) {
        yieldInline([...r.cssRules])
        continue
      }
      if (!r.selectorText || !r.style) continue
      let found
      try {
        found = root.querySelectorAll(r.selectorText)
      } catch {
        continue
      }
      found.forEach((el) => {
        for (let i = 0; i < r.style.length; i++) el.style.removeProperty(r.style[i])
      })
    }
  }

  /** Offsets that left the canvas are shown pulled back in. */
  function keepInside() {
    const f = root.getBoundingClientRect()
    if (!f.width) return
    const k = scene.width / f.width
    for (const { id, off } of scene.parts) {
      const el = off && root.querySelector(`[data-part="${id}"]`)
      if (!el) continue
      const r = el.getBoundingClientRect()
      const left = (r.left - f.left) * k - off.x
      const top = (r.top - f.top) * k - off.y
      const x = Math.round(Math.max(-left, Math.min(scene.width - left - r.width * k, off.x)))
      const y = Math.round(Math.max(-top, Math.min(scene.height - top - r.height * k, off.y)))
      if (x === off.x && y === off.y) continue
      applied[id] = { x, y }
      root.querySelectorAll(`[data-part="${id}"]`).forEach((e) => (e.style.translate = `${px(x)} ${px(y)}`))
    }
  }

  function draw() {
    root.innerHTML = scene.html
    applied = Object.fromEntries(scene.parts.filter((p) => p.nudge).map((p) => [p.id, p.off ?? { x: 0, y: 0 }]))
    for (const text of scene.css) root.append(Object.assign(document.createElement('style'), { textContent: `@scope { ${text} }` }))
    for (const { id, nudge, translate, hidden } of scene.parts) {
      root.querySelectorAll(`[data-part="${id}"]`).forEach((el) => {
        if (nudge) {
          el.classList.add('nd')
          el.style.translate = translate
        }
        if (hidden) el.style.visibility = 'hidden'
      })
    }
    // Same order as the app: template style, then layout.css (positions, advanced style), then custom.css.
    for (const { query, decl } of scene.advanced) root.querySelectorAll(query).forEach((el) => (el.style.cssText += `;${decl}`))
    yieldInline([...root.querySelectorAll('style')].flatMap((s) => [...(s.sheet?.cssRules ?? [])]))
    if (scene.selected) {
      root.querySelectorAll(scene.selected).forEach((el) => el.classList.add('sel'))
      if (scene.handle) root.querySelector(scene.selected)?.append(Object.assign(document.createElement('span'), { className: 'te-handle' }))
    }
    keepInside()
    report()
  }

  const rect = (r, f) => ({ x: r.left - f.left, y: r.top - f.top, w: r.width, h: r.height })

  // Document order is paint order here (layers come last), so the last node under a point is the one on top.
  function report() {
    if (!scene) return
    const f = root.getBoundingClientRect()
    nodes = [...root.querySelectorAll('[data-layer], [data-part], .te-handle')]
    parent.postMessage(
      {
        type: 'te:painted',
        width: f.width,
        height: f.height,
        // Geometry only, so any parent origin may receive it (this frame's own origin is opaque).
        nodes: nodes.map((el) => {
          const owner = el.closest('[data-layer], [data-part]')
          return {
            sel: owner.dataset.layer ? { t: 'l', id: owner.dataset.layer } : { t: 'p', id: owner.dataset.part },
            kind: el.closest('[data-kind]')?.dataset.kind,
            handle: el.classList.contains('te-handle'),
            box: el.matches('.mv, .nd, .lyr'),
            hidden: getComputedStyle(el).visibility === 'hidden',
            off: applied[owner.dataset.part],
            rect: rect(el.getBoundingClientRect(), f),
            // A wrapped inline part is hit on its lines, not on the box around them.
            hits: [...el.getClientRects()].map((r) => rect(r, f)),
          }
        }),
      },
      '*',
    )
  }

  // Restarts the entrance animation; a redraw shows the end state.
  let off
  function replay() {
    root.classList.remove('pv-on')
    void root.offsetWidth
    root.classList.add('pv-on')
    clearTimeout(off)
    off = setTimeout(() => root.classList.remove('pv-on'), 900)
  }

  addEventListener('message', (e) => {
    if (e.source !== parent) return
    const m = e.data
    if (m?.type === 'te:paint') {
      scene = m.scene
      draw()
    } else if (m?.type === 'te:replay') replay()
    else if (m?.type === 'te:hover') {
      nodes.forEach((el, i) => el.classList.toggle('hover', i === m.index))
    }
  })
  addEventListener('resize', report)
  document.fonts.addEventListener('loadingdone', report)
  parent.postMessage({ type: 'te:ready' }, '*')
})()
