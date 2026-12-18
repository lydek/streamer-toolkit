// The admin UI's themes: four dark and light pairs (靜默, 石板, 暖調, 高對比). A light theme turns the surface scale
// around (surface-0 is the text, surface-950 the page), so every `var(--p-*)` keeps its role and pages need no theme
// rules. Every theme writes all of its colours; theme.ts's own palette shows only until the first one is painted.

export const THEME_IDS = [
  'quiet',
  'quiet-light',
  'calm-slate',
  'daylight',
  'studio-warm',
  'warm-paper',
  'contrast',
  'contrast-light',
] as const
/** The theme of a window never set, and of anything unknown. */
export const DEFAULT_THEME = 'quiet'
export type ThemeId = (typeof THEME_IDS)[number]

export type ThemeColors = {
  scheme: 'dark' | 'light'
  /** Surface scale: s0 is the text, s950 the page, s900 cards; s400 muted text, s500 field borders. */
  s0: string
  s300: string
  s400: string
  s500: string
  s600: string
  s700: string
  s800: string
  s900: string
  s950: string
  primary: string
  primary600: string
  onPrimary: string
  green: string
  yellow: string
  red: string
  blue: string
  /** Stripes only: the second prediction outcome and shared chat. */
  pink: string
  teal: string
  /** Text on a solid yellow (the BGM play button). */
  onYellow: string
}

export const THEMES: Record<ThemeId, ThemeColors> = {
  // Neutral grey with no hue, and nothing that is simply fine lit up: green, blue, teal and pink are grey, so only amber
  // (waiting) and red (failed) stand out. The accent is a light grey, for the current tab and the main button.
  quiet: {
    scheme: 'dark',
    s0: '#e6e6ea', s300: '#c7c7cf', s400: '#a3a3ad', s500: '#767680', s600: '#55555f',
    s700: '#383840', s800: '#2c2c33', s900: '#212126', s950: '#101013',
    primary: '#d4d4d8', primary600: '#a1a1aa', onPrimary: '#18181b',
    green: '#a1a1aa', yellow: '#d9b36c', red: '#e08a8a', blue: '#a1a1aa', pink: '#a1a1aa', teal: '#a1a1aa', onYellow: '#241d06',
  },
  // 靜默's light side: the near-black accent with white words; only amber and red keep a colour.
  'quiet-light': {
    scheme: 'light',
    s0: '#18181b', s300: '#3f3f46', s400: '#52525b', s500: '#71717a', s600: '#b4b4bc',
    s700: '#d4d4da', s800: '#e4e4e8', s900: '#ffffff', s950: '#ededf0',
    primary: '#27272a', primary600: '#18181b', onPrimary: '#ffffff',
    green: '#52525b', yellow: '#9a5b00', red: '#b91c1c', blue: '#52525b', pink: '#52525b', teal: '#52525b', onYellow: '#ffffff',
  },
  // 靜默's lightness steps with a faint slate cast and the soft lavender accent: low glare, layers shown by background
  // steps rather than bright lines.
  'calm-slate': {
    scheme: 'dark',
    s0: '#e6e9f0', s300: '#c5cbd8', s400: '#9ca4b5', s500: '#6e7688', s600: '#495062',
    s700: '#393e4a', s800: '#2b2f39', s900: '#20232b', s950: '#101116',
    primary: '#bfa8ec', primary600: '#967cc9', onPrimary: '#19112b',
    green: '#6ec792', yellow: '#dfc16e', red: '#e58e8e', blue: '#88abd8', pink: '#dc8fb6', teal: '#5cbeb2', onYellow: '#241d06',
  },
  daylight: {
    scheme: 'light',
    s0: '#1a1c2b', s300: '#3d4152', s400: '#5d6275', s500: '#7a7e92', s600: '#b6bacb',
    s700: '#cbcedd', s800: '#dee0eb', s900: '#ffffff', s950: '#e8eaf3',
    primary: '#7a59ad', primary600: '#6a4a9e', onPrimary: '#ffffff',
    green: '#0f7d3a', yellow: '#9e5f00', red: '#b91c1c', blue: '#1d4ed8', pink: '#be185d', teal: '#0f766e', onYellow: '#ffffff',
  },
  // A faintly warm charcoal and a soft amber, for a room under warm light.
  'studio-warm': {
    scheme: 'dark',
    s0: '#e7e4de', s300: '#c7c2b9', s400: '#9e988e', s500: '#746e65', s600: '#504b44',
    s700: '#3c3832', s800: '#2f2c27', s900: '#24221e', s950: '#181613',
    primary: '#d4ad7a', primary600: '#ae8858', onPrimary: '#241707',
    green: '#82c48f', yellow: '#e0c26c', red: '#e38d82', blue: '#86acd4', pink: '#d896b3', teal: '#62bdb0', onYellow: '#241d06',
  },
  // 暖調's light side: a low-glare off-white with the colour taken down.
  'warm-paper': {
    scheme: 'light',
    s0: '#3a3029', s300: '#564a40', s400: '#6e6257', s500: '#887c70', s600: '#c4bab0',
    s700: '#d8cfc5', s800: '#e7e0d7', s900: '#fcfaf6', s950: '#efebe4',
    primary: '#8a6440', primary600: '#74522f', onPrimary: '#fffaf3',
    green: '#2f7a3a', yellow: '#906000', red: '#b23f2e', blue: '#2b6aa8', pink: '#be185d', teal: '#0f766e', onYellow: '#ffffff',
  },
  contrast: {
    scheme: 'dark',
    s0: '#ffffff', s300: '#f0f0f0', s400: '#d4d4d4', s500: '#a3a3a3', s600: '#7a7a7a',
    s700: '#5a5a5a', s800: '#303030', s900: '#1a1a1a', s950: '#000000',
    primary: '#ffd400', primary600: '#e6bf00', onPrimary: '#000000',
    green: '#00ff88', yellow: '#ffab00', red: '#ff6b6b', blue: '#00e5ff', pink: '#f472b6', teal: '#2dd4bf', onYellow: '#2a1800',
  },
  'contrast-light': {
    scheme: 'light',
    s0: '#000000', s300: '#1a1a1a', s400: '#333333', s500: '#595959', s600: '#757575',
    s700: '#8c8c8c', s800: '#e0e0e0', s900: '#ffffff', s950: '#eaeaea',
    primary: '#3d0a91', primary600: '#310874', onPrimary: '#ffffff',
    green: '#00632a', yellow: '#7a4100', red: '#b00020', blue: '#00579e', pink: '#9c004f', teal: '#00635a', onYellow: '#ffffff',
  },
}

const mix = (a: string, pct: number, b: string) => `color-mix(in srgb, ${a} ${pct}%, ${b})`

/** The CSS custom properties a theme sets on <html>; OpenVue's own tokens refer to these, so they follow. */
export function themeVars(c: ThemeColors): Record<string, string> {
  const vars: Record<string, string> = {
    '--p-surface-0': c.s0,
    '--p-surface-50': c.s0,
    '--p-surface-100': mix(c.s0, 66, c.s300),
    '--p-surface-200': mix(c.s0, 33, c.s300),
    '--p-surface-300': c.s300,
    '--p-surface-400': c.s400,
    '--p-surface-500': c.s500,
    '--p-surface-600': c.s600,
    '--p-surface-700': c.s700,
    '--p-surface-800': c.s800,
    '--p-surface-900': c.s900,
    '--p-surface-950': c.s950,
    // Lighter toward the text colour: brighter on dark themes, darker on light ones, as hover expects.
    '--p-primary-50': mix(c.primary, 20, c.s0),
    '--p-primary-100': mix(c.primary, 40, c.s0),
    '--p-primary-200': mix(c.primary, 60, c.s0),
    '--p-primary-300': mix(c.primary, 80, c.s0),
    '--p-primary-400': c.primary,
    '--p-primary-500': mix(c.primary, 50, c.primary600),
    '--p-primary-600': c.primary600,
    '--p-primary-700': mix(c.primary600, 80, c.s900),
    '--p-primary-800': mix(c.primary600, 60, c.s900),
    '--p-primary-900': mix(c.primary600, 40, c.s900),
    '--p-primary-950': mix(c.primary600, 20, c.s900),
    '--p-primary-contrast-color': c.onPrimary,
    // Aura's dark scheme writes selected and focused items in a fixed white; a light theme needs its own text colour.
    '--p-highlight-color': c.s0,
    '--p-highlight-focus-color': c.s0,
    // A disabled field is drawn in surface.700, a border tone that turns mid grey on a light theme (高對比淺 #8c8c8c, its
    // words 3.8:1 on it, under 4.5:1 on 日光 too): a light theme takes the step next to the cards.
    '--p-form-field-disabled-background': c.scheme === 'light' ? c.s800 : c.s700,
    '--tk-on-yellow': c.onYellow,
  }
  // Aura draws "warn" (Tag, Button, Badge) in orange: it follows the theme's yellow, as the toasts do (theme.ts).
  for (const [hue, v] of [
    ['green', c.green],
    ['yellow', c.yellow],
    ['orange', c.yellow],
    ['red', c.red],
    ['blue', c.blue],
    ['pink', c.pink],
    ['teal', c.teal],
  ] as const) {
    Object.assign(vars, {
      [`--p-${hue}-200`]: mix(v, 60, c.s0),
      [`--p-${hue}-300`]: mix(v, 80, c.s0),
      [`--p-${hue}-400`]: v,
      [`--p-${hue}-500`]: v,
      [`--p-${hue}-700`]: mix(v, 50, c.s900),
      // Text on a solid status button or badge (Aura: hue-950 on hue-400, 300 on hover, 200 when pressed): a dark tint
      // on a dark theme; on a light one the card colour, as a tint is not light enough on its darker hues.
      [`--p-${hue}-950`]: c.scheme === 'light' ? c.s900 : mix(v, 18, c.s900),
    })
  }
  return vars
}

/** Applies a theme to the document; an unknown id is the default one. */
export function applyTheme(id: string, root: HTMLElement = document.documentElement) {
  const known = (THEME_IDS as readonly string[]).includes(id) ? (id as ThemeId) : DEFAULT_THEME
  root.style.removeProperty('--tk-shadow-scale')
  root.dataset.theme = known
  const colors = THEMES[known]
  for (const [name, value] of Object.entries(themeVars(colors))) root.style.setProperty(name, value)
  root.style.setProperty('color-scheme', colors.scheme)
  // Shadows are tuned for dark surfaces; on light ones the same black is too heavy. Kept out of themeVars, which every
  // theme must fill alike.
  if (colors.scheme === 'light') root.style.setProperty('--tk-shadow-scale', '0.25')
}
