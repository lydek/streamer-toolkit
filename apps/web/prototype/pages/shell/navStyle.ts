// Which way to move around, for trying them side by side (prototype only): the corner switch (nav-switch.ts) changes
// it at once and the choice is kept for the next visit. A phone always has the bottom tab bar.
import { computed, ref, watch } from 'vue'

export const NAV_STYLES = [
  { id: 'two', label: '雙列頂部', hint: '群組併進第一列，第二列只放該群組；頁內分頁隨頁面捲走' },
  { id: 'crumb', label: '單列麵包屑', hint: '首頁 ▾ / 分類 ▾，一條薄列；Ctrl+K 搜尋' },
] as const
export type NavStyle = (typeof NAV_STYLES)[number]['id']

const KEY = 'proto.nav'
const valid = (v: string | null): NavStyle | undefined => NAV_STYLES.find((s) => s.id === v)?.id

export const navStyle = ref<NavStyle>(valid(new URLSearchParams(location.search).get('nav')) ?? valid(localStorage.getItem(KEY)) ?? 'two')
watch(navStyle, (v) => localStorage.setItem(KEY, v))

/** The group tabs are inside the first row, the group's pages in the second. */
export const twoOn = computed(() => navStyle.value === 'two')
/** The bar holds the path to the page, each part a short list. */
export const crumbOn = computed(() => navStyle.value === 'crumb')
