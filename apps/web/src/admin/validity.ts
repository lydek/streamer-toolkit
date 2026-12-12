import type { Directive } from 'vue'
import { i18n } from '../i18n'

/**
 * A field that must be filled before its form or action is sent. The send button stays enabled (a disabled one cannot
 * be focused and says nothing): the browser stops the submit, focuses the field and says why.
 * `v-filled` makes a blank value invalid; `v-filled="problem"` also rejects a value with that problem; `false` turns
 * the check off.
 */
export const vFilled: Directive<HTMLElement, string | false | undefined> = (el, { value }) => {
  // On a component (AutoComplete) the root wraps the input.
  const field = el.matches('input, textarea') ? (el as HTMLInputElement) : el.querySelector('input')!
  field.setCustomValidity(value === false ? '' : !field.value.trim() ? i18n.global.t('app.required') : (value ?? ''))
}

/**
 * For a button outside a `<form>`: checks the fields of its `data-fields` box, and on the first invalid one shows why
 * and focuses it.
 */
export function filled(event: Event): boolean {
  const box = (event.currentTarget as HTMLElement).closest('[data-fields]')!
  return [...box.querySelectorAll<HTMLInputElement>('input, textarea')].every((field) => field.reportValidity())
}
