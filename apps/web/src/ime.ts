/** Keeps the Enter that picks a word in an input method (注音, 倉頡…) from also sending, saving or adding: no handler
 * under `target` sees it. Chromium marks that Enter `isComposing`; some engines only give it key code 229. */
export function holdComposingEnter(target: Window = window) {
  target.addEventListener(
    'keydown',
    (e) => {
      if (e.key === 'Enter' && (e.isComposing || e.keyCode === 229)) e.stopImmediatePropagation()
    },
    true,
  )
}
