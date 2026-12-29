/** A variable in a message, `{name}`. */
export const BRACED = /\{([^{}]+)\}/g

/** The part of `text` a new variable replaces for a selection (or a caret): a variable the selection cuts into stays
    whole, since the Host reads none inside another, so with the caret inside one the new one goes right after it. */
export function insertSpot(text: string, start: number, end: number, vars: RegExp = BRACED): [number, number] {
  let from = start
  let to = end
  for (const m of text.matchAll(vars)) {
    const close = m.index + m[0].length
    if (m.index < start && start < close) from = close
    if (m.index < end && end < close) to = m.index
  }
  return [from, Math.max(from, to)]
}

/** Replaces `from`..`to` of the field with `text` ('' removes it) as typing would, so Ctrl+Z takes it back; the field
    gets `input` as for typing. */
export function typeInto(el: HTMLInputElement | HTMLTextAreaElement, from: number, to: number, text: string) {
  el.focus()
  el.setSelectionRange(from, to)
  // `execCommand` edits whatever has the focus, so only when that is this field. It is also what jsdom lacks.
  if (document.activeElement === el && document.execCommand?.(text ? 'insertText' : 'delete', false, text)) return
  el.setRangeText(text, from, to, 'end')
  el.dispatchEvent(new Event('input'))
}
