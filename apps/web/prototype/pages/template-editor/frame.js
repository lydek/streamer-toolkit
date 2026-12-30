// The only script in TemplateCanvas.vue's sandboxed frame. Put inline there, and allowed by its hash in the page's policy
// (../../vite.config.ts), which the frame inherits. It draws what the parent posts (see `scene` in render.ts) and posts
// back where things ended up: the parent cannot read this document, and this one cannot reach the parent's.
;(() => {
  const root = document.getElementById('f')
  let scene
  let nodes = []
  // The effects running now.
  let playing = []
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
    stop()
    root.innerHTML = scene.html
    // A pack's look: its markup and CSS go into a shadow root, so neither reaches the rest of the template.
    for (const look of root.querySelectorAll('template[data-look]')) {
      look.parentElement.attachShadow({ mode: 'open' }).append(look.content)
      look.remove()
    }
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
    // An inline part (the name in a title) cannot be transformed.
    for (const { query } of scene.effects) root.querySelectorAll(query).forEach((el) => getComputedStyle(el).display === 'inline' && (el.style.display = 'inline-block'))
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
    // Measured at rest: a part half way through an effect is not where the pointer should find it.
    const at = playing.map((a) => a.currentTime)
    playing.forEach((a) => a.cancel())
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
    playing.forEach((a, i) => {
      a.play()
      a.currentTime = at[i]
    })
  }

  let end
  function stop() {
    clearTimeout(end)
    playing.forEach((a) => a.cancel())
    playing = []
  }

  const HOLD_MS = 1200 // how long the parts rest between the entrance and the exit
  const GONE_MS = 500 // how long the canvas stays empty after the exit
  const FULL_MS = 200 // between the last stamp and the 集滿 one
  const EMPTY_MS = 400 // how long the slot shows empty when only the stamp plays

  /** Entrance, loops, the stamp, exit, then everything at rest again. In OBS the display time sets when it leaves. */
  function replay({ all, only }) {
    stop()
    if (!scene || matchMedia('(prefers-reduced-motion: reduce)').matches) return
    // What is hidden, or not in this sample, takes no time either.
    const shown = (el) => getComputedStyle(el).visibility !== 'hidden'
    const list = scene.effects.filter(
      (e) => (only ? e.key === only.key && e.moment === only.moment : all || e.moment !== 'leave') && [...root.querySelectorAll(e.query)].some(shown),
    )
    const of = (moment) => list.filter((e) => e.moment === moment)
    const length = (e) => e.timing.delay + e.timing.duration
    const latest = (effects) => Math.max(0, ...effects.map(length))
    const entered = latest(of('enter'))
    const start = (e, from, more) => {
      const found = [...root.querySelectorAll(e.query)]
      const timing = { ...e.timing, ...more, delay: from + e.timing.delay }
      for (const el of e.last ? found.slice(-1) : found) playing.push(el.animate(e.frames, timing))
      return timing.delay + timing.duration * (timing.iterations ?? 1)
    }
    let rested = entered
    for (const e of of('enter')) start(e, 0, { fill: 'backwards' })
    for (const e of of('loop')) {
      const enter = of('enter').find((x) => x.key === e.key)
      rested = Math.max(rested, start(e, enter ? length(enter) : 0, { iterations: Math.ceil(2400 / e.timing.duration) }))
    }
    for (const e of of('stamp')) {
      const from = only ? EMPTY_MS : entered
      // Not there until its moment, then down.
      const land = (query, at) => {
        for (const el of root.querySelectorAll(query)) {
          playing.push(el.animate(e.frames, { ...e.timing, delay: at }), el.animate({ opacity: [0, 0] }, { duration: at }))
          rested = Math.max(rested, at + e.timing.duration)
        }
      }
      const lands = from + e.timing.delay
      land(e.query, lands)
      // Until then the slot is still empty, with its number.
      for (const el of root.querySelectorAll('[data-empty]')) playing.push(el.animate({ opacity: [1, 0] }, { delay: lands, duration: 200, fill: 'backwards' }))
      // The count goes up as the stamp is down.
      const down = lands + e.timing.duration
      for (const el of root.querySelectorAll('[data-before]')) playing.push(el.animate({ opacity: [1, 1] }, { duration: down }))
      for (const el of root.querySelectorAll('[data-after]')) playing.push(el.animate({ opacity: [0, 0] }, { duration: down }))
      // A full card says so once its last stamp is down.
      const filled = down + FULL_MS
      land('[data-full]', filled)
      for (const el of root.querySelectorAll('[data-full-edge]')) playing.push(el.animate({ boxShadow: ['none', 'none'] }, { duration: filled }))
    }
    const leaving = of('leave')
    if (!leaving.length) return
    const from = only ? 0 : Math.max(rested, entered + HOLD_MS)
    for (const e of leaving) start(e, from, { fill: 'forwards' })
    end = setTimeout(stop, from + latest(leaving) + GONE_MS)
  }

  addEventListener('message', (e) => {
    if (e.source !== parent) return
    const m = e.data
    if (m?.type === 'te:paint') {
      scene = m.scene
      draw()
    } else if (m?.type === 'te:replay') replay(m)
    else if (m?.type === 'te:hover') {
      nodes.forEach((el, i) => el.classList.toggle('hover', i === m.index))
    }
  })
  addEventListener('resize', report)
  document.fonts.addEventListener('loadingdone', report)
  parent.postMessage({ type: 'te:ready' }, '*')
})()
