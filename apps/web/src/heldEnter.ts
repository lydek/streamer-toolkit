/** Keeps Enter held down on a button, or in a box it sends or saves, from doing so again and again: once a press has
 * handled one item, the focus or the same button may already be on the next one. No handler under `target` sees the
 * repeats. The first press still counts, and so does every new one. */
export function ignoreHeldEnter(target: Window = window) {
  target.addEventListener(
    'keydown',
    (e) => {
      if (e.repeat && e.key === 'Enter' && e.target instanceof Element && e.target.closest('button, input')) {
        e.preventDefault()
        e.stopPropagation()
      }
    },
    true,
  )
}
