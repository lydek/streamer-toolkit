import { nextTick } from 'vue'

/**
 * Puts a switch's checkbox back to what is stored. A click flips the checkbox itself; when the page then
 * keeps the old value (the save failed, or the click was ignored) the unchanged `checked` prop is never
 * patched, so the switch would keep showing the click.
 */
export async function switchBack(row: Element | null | undefined, checked: boolean | undefined) {
  await nextTick()
  const input = row?.querySelector<HTMLInputElement>('input[role="switch"]')
  if (input && checked !== undefined) input.checked = checked
}
