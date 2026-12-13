// How every InputNumber takes a typed decimal sign, installed once as OpenVue pass-through (`main.ts`).
// The component drops the sign in integer fields (7.5 became 75) and before the first digit (.5 became 5).

/** Integer fields where a decimal sign was just typed: the digits after it are a fraction, so they are ignored. */
const inFraction = new WeakSet<EventTarget>()

const leave = ({ target }: Event) => target && inFraction.delete(target)

function keypress(event: KeyboardEvent, maxFractionDigits: number | undefined, locale: string | undefined) {
  const input = event.target
  if (!(input instanceof HTMLInputElement) || input.readOnly) return
  const sign = new Intl.NumberFormat(locale).format(1.5).charAt(1)
  if (!maxFractionDigits) {
    if (event.key === sign) inFraction.add(input)
    if (!inFraction.has(input) || !/^\d$/.test(event.key)) return
    event.preventDefault()
    event.stopPropagation()
  } else if (event.key === sign) {
    // Nothing but a minus would be left of the sign: put the zero there for it.
    const before = input.value.slice(0, input.selectionStart ?? 0)
    if ((before === '' || before === '-') && input.selectionEnd === input.value.length) {
      input.value = `${before}0`
    }
  }
}

export const numberTypingPt = {
  // Capture listeners on the wrapper run before the component's own on the input.
  root: ({ props }: { props: { maxFractionDigits?: number; locale?: string } }) => ({
    onKeypressCapture: (event: KeyboardEvent) => keypress(event, props.maxFractionDigits, props.locale),
    onKeydownCapture: (event: KeyboardEvent) => {
      if (!/^[\d.,]$/.test(event.key)) leave(event)
    },
    onPointerdownCapture: leave,
    onFocusout: leave,
  }),
}
