import { definePreset } from '@openvue/themes'
import Aura from '@openvue/themes/aura'
import { computed, ref } from 'vue'
import { type Schemas, api, client } from './api'
import { DEFAULT_THEME, THEME_IDS, applyTheme } from './themes'

// docs/decisions.md 視覺風格. Surface: OKLCH hue 278°, chroma 0.028. Primary: hue 300°, chroma 0.13 clipped into
// sRGB, with 400 (Aura's dark primary color) set to the accent #d8b7ff.
export const theme = definePreset(Aura, {
  primitive: {
    // Flat, 6px corners (xs stays 2px for hairline details).
    borderRadius: { sm: '6px', lg: '6px', xl: '6px' },
  },
  semantic: {
    primary: {
      50: '#f6f3ff',
      100: '#eee7ff',
      200: '#e3d6fe',
      300: '#d9c6ff',
      400: '#d8b7ff',
      500: '#b191ea',
      600: '#9675cc',
      700: '#7e5db1',
      800: '#674698',
      900: '#512f7f',
      950: '#3a1463',
    },
    colorScheme: {
      dark: {
        surface: {
          0: '#ffffff',
          50: '#f9faff',
          100: '#f1f3ff',
          200: '#e0e3f8',
          300: '#cfd3e7',
          400: '#9b9fb2',
          500: '#6e7183',
          600: '#505364',
          700: '#3d3f50',
          800: '#2b2d3c',
          900: '#1c1e2c',
          950: '#070815',
        },
        formField: {
          // Aura's surface.600 is ~2.5:1 here; surface.500 is 3.4:1 on surface.900, 4.1:1 on surface.950 (WCAG 1.4.11).
          borderColor: '{surface.500}',
          hoverBorderColor: '{surface.400}',
          shadow: 'none',
        },
      },
    },
  },
  components: {
    // SelectButton: the checked option is a card-coloured chip with an edge, so it stands out on the track in light themes too.
    togglebutton: {
      content: { checkedShadow: '0 0 0 1px {surface.500}' },
      colorScheme: { dark: { content: { checkedBackground: '{surface.900}' } } },
    },
    toggleswitch: {
      colorScheme: {
        // Explicit border on the unchecked track: surface.500 is 3.4:1 on surface.900 and 4.1:1 on surface.950 (WCAG 1.4.11).
        dark: {
          root: {
            background: '{surface.800}',
            hoverBackground: '{surface.700}',
            checkedBackground: '{primary.400}',
            checkedHoverBackground: '{primary.300}',
            borderColor: '{surface.500}',
            hoverBorderColor: '{surface.400}',
            checkedBorderColor: '{primary.400}',
            checkedHoverBorderColor: '{primary.300}',
          },
          handle: {
            background: '{surface.200}',
            hoverBackground: '{surface.0}',
            checkedBackground: '{surface.950}',
            checkedHoverBackground: '{surface.950}',
          },
        },
      },
    },
    toast: {
      colorScheme: {
        // Flat (docs/decisions.md 視覺風格): Aura's dark toasts are translucent with blur and a colored shadow.
        // Text on surface.900: green.400 9.5:1, red.400 6.0:1, blue.400 6.5:1, yellow.400 10.8:1.
        dark: {
          root: { blur: '0' },
          ...Object.fromEntries(
            (['info', 'success', 'warn', 'error'] as const).map((s) => {
              const hue = { info: 'blue', success: 'green', warn: 'yellow', error: 'red' }[s]
              return [
                s,
                {
                  background: '{surface.900}',
                  borderColor: `{${hue}.400}`,
                  color: `{${hue}.400}`,
                  detailColor: '{surface.0}',
                  shadow: 'none',
                  closeButton: { hoverBackground: '{surface.800}', focusRing: { color: `{${hue}.400}`, shadow: 'none' } },
                },
              ]
            }),
          ),
        },
      },
    },
  },
  // The Aura preset of @primeuix/themes 2.0.3 carried this rule and OpenVue's does not: options and menu items change
  // colour at once on hover and keyboard focus, as before the swap.
  css: `
    li.p-autocomplete-option,
    div.p-cascadeselect-option-content,
    li.p-listbox-option,
    li.p-multiselect-option,
    li.p-select-option,
    div.p-tree-node-content,
    li.p-datatable-filter-constraint,
    .p-datatable .p-datatable-tbody > tr,
    .p-treetable .p-treetable-tbody > tr,
    div.p-menu-item-content,
    div.p-tieredmenu-item-content,
    div.p-contextmenu-item-content,
    div.p-menubar-item-content,
    div.p-megamenu-item-content,
    div.p-panelmenu-header-content,
    div.p-panelmenu-item-content,
    th.p-datatable-header-cell,
    th.p-treetable-header-cell,
    thead.p-datatable-thead > tr > th,
    .p-treetable thead.p-treetable-thead > tr > th {
      transition: none;
    }
  `,
})

// ---- The chosen theme (設定 › 一般) ----

export type ThemeChoice = Schemas['AdminTheme']

// settings.json is the record. Only the theme's name is cached here, so the window starts in it before the Host answers.
const CACHE_KEY = 'admin-theme'
const choice = ref<ThemeChoice>(DEFAULT_THEME)
export const themeChoice = computed(() => choice.value)
let prefersLight: MediaQueryList | undefined
let loading: Promise<void> | undefined
let saved: ThemeChoice = DEFAULT_THEME
let revision = 0
let write = Promise.resolve()

/** The theme shown for a choice: `system` is the 靜默 pair. */
const shownTheme = (c: ThemeChoice, light: boolean) => (c === 'system' ? (light ? 'quiet-light' : 'quiet') : c)

const painted = ref<string>(DEFAULT_THEME)
/** The theme on screen: changes after a switch has painted, for colors worked out in script. */
export const paintedTheme = computed(() => painted.value)

function paint() {
  const id = shownTheme(choice.value, prefersLight?.matches ?? false)
  applyTheme(id)
  painted.value = id
}

function show(next: ThemeChoice) {
  choice.value = next
  localStorage.setItem(CACHE_KEY, next)
  paint()
}

/** Reads the saved theme once; a failed read is tried again on the next call. A pick made meanwhile is newer. */
export function loadTheme(): Promise<void> {
  loading ??= api(client.GET('/api/admin/theme'))
    .then((answer) => {
      if (revision) return
      saved = answer ?? DEFAULT_THEME
      show(saved)
    })
    .catch(() => {
      loading = undefined
    })
  return loading
}

/** Called before the app mounts: shows the cached theme at once, then the saved one. */
export function startTheme() {
  prefersLight = window.matchMedia('(prefers-color-scheme: light)')
  prefersLight.addEventListener('change', paint)
  const cached = localStorage.getItem(CACHE_KEY) as ThemeChoice
  saved = [...THEME_IDS, 'system'].includes(cached) ? cached : DEFAULT_THEME
  show(saved)
  void loadTheme()
}

/** Shows the theme at once and saves it; a failed save puts the saved one back and throws, for the caller to report. */
export async function saveTheme(next: ThemeChoice) {
  const version = ++revision
  show(next)
  const request = write.then(async () => {
    await api(client.PUT('/api/admin/theme', { body: next }))
    saved = next
  })
  write = request.catch(() => {})
  try {
    await request
  } catch (e) {
    if (version === revision) show(saved)
    throw e
  }
}
