// Which way to move around, for trying them side by side (prototype only): the corner switch (nav-switch.ts) changes
// it at once and the choice is kept for the next visit. A phone always has the bottom tab bar.
import { computed, ref, watch } from 'vue'

export const NAV_STYLES = [
  { id: 'top', label: '頂端頁籤', hint: '第一列捲走，頁籤釘住' },
  { id: 'hide', label: '頂端頁籤·自動收起', hint: '往下捲全收，往上捲頁籤回來' },
  { id: 'two', label: '雙列頂部', hint: '群組併進第一列，第二列只放該群組；頁內分頁隨頁面捲走' },
  { id: 'crumb', label: '單列麵包屑', hint: '首頁 ▾ / 分類 ▾，一條薄列；Ctrl+K 搜尋' },
  { id: 'rail', label: '左側圖示欄', hint: '點群組開面板' },
  { id: 'menu', label: '選單鈕', hint: '一顆按鈕開全部頁面' },
] as const
export type NavStyle = (typeof NAV_STYLES)[number]['id']

const KEY = 'proto.nav'
const valid = (v: string | null): NavStyle | undefined => NAV_STYLES.find((s) => s.id === v)?.id

export const navStyle = ref<NavStyle>(valid(new URLSearchParams(location.search).get('nav')) ?? valid(localStorage.getItem(KEY)) ?? 'top')
watch(navStyle, (v) => localStorage.setItem(KEY, v))

/** The group tabs are the left rail. */
export const railOn = computed(() => navStyle.value === 'rail')
/** The group tabs are behind one menu button. */
export const menuOn = computed(() => navStyle.value === 'menu')
/** The whole bar goes away on scrolling down. */
export const hideOn = computed(() => navStyle.value === 'hide')
/** The group tabs are inside the first row, the group's pages in the second. */
export const twoOn = computed(() => navStyle.value === 'two')
/** The bar holds the path to the page, each part a short list. */
export const crumbOn = computed(() => navStyle.value === 'crumb')
/** The tab rows are drawn in the app bar. */
export const tabsOn = computed(() => navStyle.value === 'top' || navStyle.value === 'hide' || navStyle.value === 'two')
/** The page's title and its page tabs stay in view under the bar while the page scrolls. */
export const pagePins = computed(() => navStyle.value !== 'two' && navStyle.value !== 'crumb')
