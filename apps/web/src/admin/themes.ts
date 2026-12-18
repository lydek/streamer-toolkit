// The admin UI's themes (prototype ui-v2.html, :root[data-theme]): ten dark and light pairs. A light theme turns the
// surface scale around (surface-0 is the text, surface-950 the page), so every `var(--p-*)` keeps its role and pages
// need no theme rules. `lavender` is theme.ts's own palette: choosing it clears every override.

export const THEME_IDS = [
  'lavender',
  'contrast',
  'mocha',
  'graphite',
  'sakura-night',
  'daylight',
  'milktea',
  'sakura',
  'slate',
  'contrast-light',
] as const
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
  lavender: {
    scheme: 'dark',
    s0: '#ffffff', s300: '#cfd3e7', s400: '#9b9fb2', s500: '#6e7183', s600: '#505364',
    s700: '#3d3f50', s800: '#2b2d3c', s900: '#1c1e2c', s950: '#070815',
    primary: '#d8b7ff', primary600: '#9675cc', onPrimary: '#1a1030',
    green: '#4ade80', yellow: '#facc15', red: '#f87171', blue: '#60a5fa', pink: '#f472b6', teal: '#2dd4bf', onYellow: '#2a2205',
  },
  contrast: {
    scheme: 'dark',
    s0: '#ffffff', s300: '#f0f0f0', s400: '#d4d4d4', s500: '#a3a3a3', s600: '#7a7a7a',
    s700: '#5a5a5a', s800: '#303030', s900: '#1a1a1a', s950: '#000000',
    primary: '#ffd400', primary600: '#e6bf00', onPrimary: '#000000',
    green: '#00ff88', yellow: '#ffab00', red: '#ff6b6b', blue: '#00e5ff', pink: '#f472b6', teal: '#2dd4bf', onYellow: '#2a1800',
  },
  mocha: {
    scheme: 'dark',
    s0: '#f3ebe2', s300: '#c8bbaf', s400: '#9c8b7c', s500: '#887769', s600: '#736356',
    s700: '#4b4037', s800: '#352d26', s900: '#29221c', s950: '#14100d',
    primary: '#e3a778', primary600: '#b99672', onPrimary: '#24170b',
    green: '#86d496', yellow: '#f2ce5c', red: '#f28b7d', blue: '#8fb8e8', pink: '#f472b6', teal: '#2dd4bf', onYellow: '#2a2205',
  },
  graphite: {
    scheme: 'dark',
    s0: '#f0f0f0', s300: '#cccccc', s400: '#a3a3a3', s500: '#808080', s600: '#6b6b6b',
    s700: '#444444', s800: '#323232', s900: '#262626', s950: '#181818',
    primary: '#4daafc', primary600: '#448ed0', onPrimary: '#001a33',
    green: '#73c991', yellow: '#e2c08d', red: '#f48771', blue: '#56d4e8', pink: '#f472b6', teal: '#2dd4bf', onYellow: '#2a2205',
  },
  'sakura-night': {
    scheme: 'dark',
    s0: '#f8eef3', s300: '#dac4cf', s400: '#b59aa8', s500: '#8f7482', s600: '#6e5563',
    s700: '#45303b', s800: '#3b2732', s900: '#2e1d27', s950: '#170d13',
    primary: '#f49ac1', primary600: '#ca7fa0', onPrimary: '#33091d',
    green: '#8fd6a0', yellow: '#f0cf6b', red: '#ff8b6b', blue: '#8ab8f0', pink: '#d7a6ff', teal: '#2dd4bf', onYellow: '#2a2205',
  },
  daylight: {
    scheme: 'light',
    s0: '#1a1c2b', s300: '#3d4152', s400: '#5d6275', s500: '#7a7e92', s600: '#b6bacb',
    s700: '#cbcedd', s800: '#dee0eb', s900: '#ffffff', s950: '#e8eaf3',
    primary: '#7a59ad', primary600: '#6a4a9e', onPrimary: '#ffffff',
    green: '#0f7d3a', yellow: '#9e5f00', red: '#b91c1c', blue: '#1d4ed8', pink: '#be185d', teal: '#0f766e', onYellow: '#ffffff',
  },
  milktea: {
    scheme: 'light',
    s0: '#3b2a1a', s300: '#5a4532', s400: '#745e4b', s500: '#8f7a65', s600: '#c7b6a3',
    s700: '#d9caba', s800: '#e8ddd0', s900: '#fffaf3', s950: '#efe6d9',
    primary: '#8a5a2b', primary600: '#74491f', onPrimary: '#fffaf3',
    green: '#2f7a3a', yellow: '#906000', red: '#b23f2e', blue: '#2b6aa8', pink: '#be185d', teal: '#0f766e', onYellow: '#ffffff',
  },
  sakura: {
    scheme: 'light',
    s0: '#3a1f2b', s300: '#5c3a49', s400: '#795666', s500: '#957181', s600: '#d2b6c2',
    s700: '#e3ccd6', s800: '#ebd6df', s900: '#fffafc', s950: '#f2e2ea',
    primary: '#b02e76', primary600: '#b01c60', onPrimary: '#ffffff',
    green: '#2f7a4a', yellow: '#916100', red: '#bb3426', blue: '#3164c8', pink: '#be185d', teal: '#0f766e', onYellow: '#ffffff',
  },
  slate: {
    scheme: 'light',
    s0: '#1c2430', s300: '#384150', s400: '#545e70', s500: '#6e788a', s600: '#8892a4',
    s700: '#b0b8c5', s800: '#d7dce6', s900: '#fafbfd', s950: '#e3e6ec',
    primary: '#355a8a', primary600: '#304f78', onPrimary: '#ffffff',
    green: '#226844', yellow: '#855900', red: '#b02e32', blue: '#0369a1', pink: '#be185d', teal: '#0f766e', onYellow: '#ffffff',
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
    // words 3.8:1 on it, under 4.5:1 on 日光 and 奶茶 too): a light theme takes the step next to the cards.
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

const ALL_VARS = Object.keys(themeVars(THEMES.lavender))

/** Applies a theme to the document: `lavender` (or an unknown id) clears every override. */
export function applyTheme(id: string, root: HTMLElement = document.documentElement) {
  const known = (THEME_IDS as readonly string[]).includes(id) ? (id as ThemeId) : 'lavender'
  for (const name of ALL_VARS) root.style.removeProperty(name)
  root.style.removeProperty('color-scheme')
  root.style.removeProperty('--tk-shadow-scale')
  if (known === 'lavender') {
    delete root.dataset.theme
    return
  }
  root.dataset.theme = known
  const colors = THEMES[known]
  for (const [name, value] of Object.entries(themeVars(colors))) root.style.setProperty(name, value)
  root.style.setProperty('color-scheme', colors.scheme)
  // Shadows are tuned for dark surfaces; on light ones the same black is too heavy. Kept out of themeVars, which every
  // theme must fill alike.
  if (colors.scheme === 'light') root.style.setProperty('--tk-shadow-scale', '0.25')
}
