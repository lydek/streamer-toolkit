// The keys a global shortcut can use, named by `KeyboardEvent.code` as the Host stores them (crates/host/src/hotkeys.rs).

const NAMED: Record<string, string> = {
  Equal: '=',
  Comma: ',',
  Minus: '-',
  Period: '.',
  Semicolon: ';',
  Slash: '/',
  Backquote: '`',
  BracketLeft: '[',
  Backslash: '\\',
  BracketRight: ']',
  Quote: "'",
  Backspace: 'Backspace',
  Space: 'Space',
  Enter: 'Enter',
  CapsLock: 'Caps Lock',
  PageUp: 'Page Up',
  PageDown: 'Page Down',
  End: 'End',
  Home: 'Home',
  ArrowLeft: '←',
  ArrowUp: '↑',
  ArrowRight: '→',
  ArrowDown: '↓',
  PrintScreen: 'Print Screen',
  Insert: 'Insert',
  Delete: 'Delete',
  NumLock: 'Num Lock',
  NumpadAdd: 'Num +',
  NumpadDecimal: 'Num .',
  NumpadDivide: 'Num /',
  NumpadEnter: 'Num Enter',
  NumpadEqual: 'Num =',
  NumpadMultiply: 'Num *',
  NumpadSubtract: 'Num -',
  ScrollLock: 'Scroll Lock',
  Pause: 'Pause',
}

const macroKey = (code: string) => /^F(1[3-9]|2[0-4])$/.test(code)

export const bindableKey = (code: string) => code in NAMED || /^(Key[A-Z]|Digit\d|Numpad\d|F([1-9]|1\d|2[0-4]))$/.test(code)

/** A pressed key in the stored spelling, e.g. `Ctrl+Alt+Digit1`; `undefined` for a key that cannot be bound. */
export function comboOf(event: Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'code'>): string | undefined {
  if (!bindableKey(event.code)) return undefined
  return [event.ctrlKey && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift', event.metaKey && 'Super', event.code]
    .filter(Boolean)
    .join('+')
}

/** Ctrl or Alt, or one of F13–F24, which no ordinary keyboard has. */
export function hasModifier(combo: string): boolean {
  const parts = combo.split('+')
  return macroKey(parts[parts.length - 1]) || parts.includes('Ctrl') || parts.includes('Alt')
}

/** Each key of a stored combination as the broadcaster reads it. */
export const keyNames = (combo: string): string[] =>
  combo.split('+').map((key) => {
    if (key === 'Super') return 'Win'
    return NAMED[key] ?? key.replace(/^(Key|Digit)/, '').replace(/^Numpad/, 'Num ')
  })
