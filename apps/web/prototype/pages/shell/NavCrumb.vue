<template>
  <!-- Where you are as a path in the bar: the group, its category (or its page), then the category's page; each part
       opens a short list of its neighbours, so a page tab is a click away however far the page has scrolled
       (prototype). -->
  <nav ref="root" class="crumb" :aria-label="t('nav.label')" @keydown.esc="onEscape" @focusout="onFocusOut">
    <ol>
      <li>
        <button type="button" class="seg" :aria-expanded="openKey === 'g'" @click="toggle('g', $event)">
          <i :class="here.icon" aria-hidden="true"></i><span class="label">{{ here.name }}</span>
          <!-- What waits in the other groups, so it shows from any page. -->
          <PendingCount :n="elsewhere" :say="t('nav.pendingElsewhere', { n: elsewhere })" />
          <i class="pi pi-angle-down caret" aria-hidden="true"></i>
        </button>
        <ul v-if="openKey === 'g'" class="drop" :aria-label="t('nav.label')">
          <li v-for="g in groups" :key="g.id">
            <a v-if="groupUsable(g, hidden)" :href="router.resolve(groupTo(g)).href" :aria-current="g === group ? 'true' : undefined" @click.prevent="go(groupTo(g))">
              <i :class="g.icon" aria-hidden="true"></i>{{ t(`nav.groups.${g.id}`) }}<PendingCount :n="countOf(g.pages.map((p) => p.path))" />
            </a>
            <span v-else class="off" aria-disabled="true" :title="t('home.unbuilt')">
              <i :class="g.icon" aria-hidden="true"></i>{{ t(`nav.groups.${g.id}`) }}<span class="sr-only">{{ t('home.unbuilt') }}</span>
            </span>
          </li>
        </ul>
      </li>
      <li v-for="(s, i) in segments" :key="s.key">
        <span class="slash" aria-hidden="true">/</span>
        <span class="stack">
          <button type="button" class="seg" :aria-expanded="openKey === s.key" @click="toggle(s.key, $event)">
            <span class="label">{{ s.here }}</span><i class="pi pi-angle-down caret" aria-hidden="true"></i>
          </button>
          <!-- The page part keeps the room of its widest neighbour, so the bar keeps its lines (and the page tabs their
               place) from one page of a category to the next. -->
          <span v-if="i === segments.length - 1" class="seg sizer" aria-hidden="true">
            <span class="names"><span v-for="it in s.items" :key="it.key">{{ it.label }}</span></span><i class="pi pi-angle-down caret"></i>
          </span>
        </span>
        <ul v-if="openKey === s.key" class="drop" :aria-label="s.here">
          <li v-for="it in s.items" :key="it.key">
            <a v-if="it.to" :href="router.resolve(it.to).href" :aria-current="it.current ? 'page' : undefined" @click.prevent="go(it.to)">
              <i v-if="it.icon" :class="it.icon" aria-hidden="true"></i>{{ it.label }}<PendingCount :n="it.pending" />
            </a>
            <span v-else class="off" aria-disabled="true" :title="t('home.unbuilt')">
              <i v-if="it.icon" :class="it.icon" aria-hidden="true"></i>{{ it.label }}<span class="sr-only">{{ t('home.unbuilt') }}</span>
            </span>
          </li>
        </ul>
      </li>
    </ol>
  </nav>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { navOpened } from '../../../src/admin/page'
import PendingCount from '../../../src/admin/PendingCount.vue'
import { type TabCategory, type TabGroup, categoryOf, groupOf, groupUsable, isGrey } from '../../../src/admin/tabs'
import { navPath } from '../template-editor/store'

const props = defineProps<{
  groups: TabGroup[]
  hidden: Set<string>
  groupTo: (g: TabGroup) => string
  categoryTo: (c: TabCategory) => string | undefined
  countOf: (paths: string[]) => number
}>()

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const at = computed(() => navPath(route))

const root = ref<HTMLElement>()
type Key = 'g' | 'c' | 'p'
const openKey = ref<Key>()
const group = computed(() => groupOf(at.value))
const category = computed(() => categoryOf(at.value))
// Settings are in no group; an address with no page stands at home, where its link leads.
const here = computed(() =>
  at.value.startsWith('/settings')
    ? { icon: 'pi pi-cog', name: t('settings.title') }
    : { icon: group.value?.icon ?? 'pi pi-home', name: t(`nav.groups.${group.value?.id ?? 'home'}`) },
)

// The second part: the group's categories, or its pages when it has none.
const items = computed(() => {
  const g = group.value
  if (!g) return []
  if (!g.categories)
    return g.pages
      .filter((p) => !props.hidden.has(p.path))
      .map((p) => ({ key: p.path, label: t(p.label), icon: p.icon ?? p.soon?.icon ?? g.icon, pending: props.countOf([p.path]), to: isGrey(p) ? undefined : p.path, current: p.path === at.value }))
  return g.categories.flatMap((c) => {
    const pages = c.pages.filter((p) => !props.hidden.has(p.path))
    return pages.length
      ? [{ key: c.id, label: t(`nav.categories.${c.id}`), icon: c.icon, pending: props.countOf(pages.map((p) => p.path)), to: props.categoryTo(c), current: c === category.value }]
      : []
  })
})
// The third part: the pages of the category in view.
const pages = computed(() =>
  (category.value?.pages ?? [])
    .filter((p) => !props.hidden.has(p.path))
    .map((p) => ({ key: p.path, label: t(p.tabLabel ?? p.label), icon: p.icon ?? p.soon?.icon, pending: props.countOf([p.path]), to: isGrey(p) ? undefined : p.path, current: p.path === at.value })),
)
// Where you are, by name: a page of a feature turned off is in no list, but it can be open.
const page = computed(() => group.value?.pages.find((p) => p.path === at.value))
const pageName = computed(() => (page.value ? t((category.value && page.value.tabLabel) || page.value.label) : ''))
// A part with nowhere else to go says nothing the part before it does not.
const segments = computed(() =>
  (
    [
      { key: 'c', items: items.value, here: category.value ? t(`nav.categories.${category.value.id}`) : pageName.value },
      { key: 'p', items: pages.value, here: pageName.value },
    ] as const
  ).filter((s) => s.items.some((i) => !i.current)),
)
const elsewhere = computed(() => props.countOf(props.groups.filter((g) => g !== group.value).flatMap((g) => g.pages.map((p) => p.path))))

let opener: HTMLElement | undefined
function toggle(key: Key, event: MouseEvent) {
  if (openKey.value === key) return close(true)
  opener = event.currentTarget as HTMLElement
  openKey.value = key
  void nextTick(() => opener?.closest('li')?.querySelector<HTMLElement>('.drop a')?.focus({ preventScroll: true }))
}
function close(refocus = false) {
  if (!openKey.value) return
  openKey.value = undefined
  if (refocus) opener?.focus()
}
// Prevented, so an open drawer leaves this Esc alone (AppDrawer.vue).
function onEscape(event: KeyboardEvent) {
  if (!openKey.value) return
  event.preventDefault()
  close(true)
}
function go(to: string) {
  // The link goes with the menu: focus goes back to what opened it, not to the page's start.
  close(true)
  // The page opened from here keeps the focus where it is (FullPage reads this).
  navOpened.path = to
  void router.push(to)
}
function onFocusOut(event: FocusEvent) {
  const to = event.relatedTarget as Node | null
  if (to && !root.value?.contains(to)) close()
}
const onPointerDown = (e: PointerEvent) => {
  if (openKey.value && !root.value?.contains(e.target as Node)) close()
}
onMounted(() => document.addEventListener('pointerdown', onPointerDown))
onBeforeUnmount(() => document.removeEventListener('pointerdown', onPointerDown))
watch(() => route.path, () => close())
</script>

<style scoped>
.crumb {
  flex: 1 1 auto;
  min-width: 0;
}

ol {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

ol > li {
  position: relative;
  display: flex;
  align-items: center;
  gap: 0.25rem;
  min-width: 0;
}

.stack {
  display: inline-grid;
  /* The part gives way when the bar is short of room, its name cut. */
  grid-template-columns: minmax(0, max-content);
  min-width: 0;
}

.stack > *,
.names > * {
  grid-area: 1 / 1;
}

.stack > .seg {
  justify-self: start;
}

.sizer {
  visibility: hidden;
}

.names {
  display: inline-grid;
  min-width: 0;
  overflow: hidden;
}

/* The page in view keeps its name; the parts before it give way first. */
ol > li:last-child {
  flex: none;
}

.seg {
  max-width: 100%;
}

/* Too narrow for three parts (AppBar.vue names the container where the path may be cut): the page's own tabs and title
   are right under the bar, the other categories are not. */
@container path (max-width: 24rem) {
  ol > li:nth-child(3) {
    display: none;
  }
}

.label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.slash {
  flex: none;
  color: var(--p-text-muted-color);
}

.seg {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.3125rem 0.625rem;
  border: 0;
  border-radius: 6px;
  background: none;
  color: var(--p-text-color);
  font: inherit;
  font-size: 0.9375rem;
  white-space: nowrap;
  cursor: pointer;
}

.seg:hover,
.seg[aria-expanded='true'] {
  background: var(--p-surface-800);
}

.caret {
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}

/* Too narrow for two names: the group is its icon and what waits there, its name for screen readers alone, and the part
   after it is cut to what is left. */
@container path (max-width: 15rem) {
  ol > li:last-child {
    flex: 0 1 auto;
  }

  ol > li:first-child:not(:last-child) {
    flex: none;
  }

  ol > li:first-child:not(:last-child) > .seg > .label {
    position: absolute;
    width: 1px;
    height: 1px;
    clip-path: inset(50%);
  }

  ol > li:first-child:not(:last-child) > .seg > .caret {
    display: none;
  }

  .seg {
    gap: 0.25rem;
    padding-inline: 0.375rem;
  }
}

.drop {
  position: absolute;
  top: calc(100% + 0.5rem);
  left: 0;
  z-index: 7;
  box-sizing: border-box;
  display: grid;
  gap: 0.125rem;
  min-width: 13rem;
  max-width: calc(100vw - 1rem);
  /* The bar stays put, so scrolling the page never reaches a menu past the window's bottom: it scrolls itself. */
  max-height: calc(100dvh - var(--appbar-h, 3.75rem) - 0.5rem);
  overflow-y: auto;
  overscroll-behavior: contain;
  margin: 0;
  padding: 0.375rem;
  list-style: none;
  border: 1px solid var(--p-surface-700);
  border-radius: 8px;
  background: var(--p-surface-900);
  box-shadow: 0 0.5rem 1.5rem rgb(0 0 0 / calc(0.4 * var(--tk-shadow-scale, 1)));
}

/* The last part sits furthest right: its menu grows leftwards, so it stays inside a narrow window. */
ol > li:last-child:not(:first-child) .drop {
  right: 0;
  left: auto;
}

.drop a,
.drop .off {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  padding: 0.4375rem 0.5rem;
  border-radius: 6px;
  color: var(--p-text-color);
  font-size: 0.9375rem;
  text-decoration: none;
  white-space: nowrap;
}

.drop i {
  width: 1.125rem;
  color: var(--p-text-muted-color);
  text-align: center;
}

.drop a:hover {
  background: var(--p-surface-800);
}

.drop a[aria-current] {
  background: var(--p-surface-800);
  color: light-dark(var(--p-primary-600), var(--p-primary-color));
}

.drop .off {
  color: var(--p-surface-500);
  cursor: not-allowed;
}
</style>
