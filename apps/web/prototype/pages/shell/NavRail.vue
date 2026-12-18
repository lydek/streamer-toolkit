<template>
  <!-- One button in the bar that drops every group's pages in columns (prototype). -->
  <div v-if="menu" ref="root" class="menu" @keydown.esc="close(true)" @focusout="onFocusOut">
    <button
      type="button"
      class="menu-button"
      :aria-expanded="openKey === ALL"
      :aria-label="t('nav.label')"
      :title="t('nav.label')"
      aria-haspopup="true"
      @click="toggle(ALL, $event)"
    >
      <i class="pi pi-bars" aria-hidden="true"></i>
    </button>
    <div v-if="openKey" ref="panel" class="menu-panel" role="group" :aria-label="t('nav.label')">
      <section v-for="c in columns" :key="c.key" class="menu-col">
        <h2 class="rail-heading menu-group"><i :class="c.icon" aria-hidden="true"></i>{{ c.heading }}</h2>
        <template v-for="s in c.sections" :key="s.key">
          <p v-if="s.heading" class="rail-heading">{{ s.heading }}</p>
          <template v-for="p in s.pages" :key="p.path">
            <span v-if="isGrey(p)" class="rail-link off" aria-disabled="true" :title="t('home.unbuilt')">
              <i :class="p.icon ?? p.soon?.icon ?? s.icon" aria-hidden="true"></i>{{ t(p.label) }}<span class="sr-only">{{ t('home.unbuilt') }}</span>
            </span>
            <RouterLink v-else v-slot="{ href, navigate }" :to="p.path" custom>
              <a class="rail-link" :href="href" :aria-current="p.path === route.path ? 'page' : undefined" @click="go($event, navigate)">
                <i :class="p.icon ?? p.soon?.icon ?? s.icon" aria-hidden="true"></i>{{ t(p.label) }}<PendingCount :n="countOf([p.path])" />
              </a>
            </RouterLink>
          </template>
        </template>
      </section>
      <button type="button" class="rail-link edit" @click="edit"><i class="pi pi-pencil" aria-hidden="true"></i>{{ t('nav.edit') }}</button>
    </div>
  </div>
  <!-- The group tabs of a desktop window, as a column of icons down the left edge (prototype). A group opens its pages
       in a panel beside it on click, never on hover: a pointer on its way to the page's left edge opens nothing. -->
  <nav v-else ref="root" class="rail" :class="{ wide: expanded }" :aria-label="t('nav.label')" @keydown.esc="close(true)" @focusout="onFocusOut">
    <ul class="rail-list">
      <li v-for="g in pinned" :key="g.id">
        <button
          v-if="groupUsable(g, hidden)"
          type="button"
          class="rail-item"
          :aria-current="current?.id === g.id ? 'true' : undefined"
          :aria-expanded="openKey === g.id"
          :aria-label="expanded ? undefined : t(`nav.groups.${g.id}`)"
          :title="expanded ? undefined : t(`nav.groups.${g.id}`)"
          aria-haspopup="true"
          @click="toggle(g.id, $event)"
        >
          <i :class="g.icon" aria-hidden="true"></i><span class="rail-name">{{ t(`nav.groups.${g.id}`) }}</span>
          <PendingCount :n="countOf(g.pages.map((p) => p.path))" />
        </button>
        <!-- Nothing built to open: grey and inert, like the grey tab it replaces. -->
        <span v-else class="rail-item off" aria-disabled="true" :title="t('home.unbuilt')">
          <i :class="g.icon" aria-hidden="true"></i><span class="rail-name">{{ t(`nav.groups.${g.id}`) }}</span>
          <span class="sr-only">{{ t('home.unbuilt') }}</span>
        </span>
      </li>
      <li>
        <button
          type="button"
          class="rail-item"
          :aria-current="inMore ? 'true' : undefined"
          :aria-expanded="openKey === MORE"
          :aria-label="expanded ? undefined : t('nav.more')"
          :title="expanded ? undefined : t('nav.more')"
          aria-haspopup="true"
          @click="toggle(MORE, $event)"
        >
          <i class="pi pi-ellipsis-h" aria-hidden="true"></i><span class="rail-name">{{ t('nav.more') }}</span>
        </button>
      </li>
    </ul>
    <ul class="rail-list rail-foot">
      <li>
        <RouterLink
          to="/settings"
          class="rail-item"
          :aria-current="route.path.startsWith('/settings') ? 'page' : undefined"
          :aria-label="expanded ? undefined : t('settings.title')"
          :title="expanded ? undefined : t('settings.title')"
          data-page-opener="settings"
        >
          <i class="pi pi-cog" aria-hidden="true"></i><span class="rail-name">{{ t('settings.title') }}</span>
        </RouterLink>
      </li>
      <li>
        <button
          type="button"
          class="rail-item"
          :aria-pressed="expanded"
          :aria-label="t('nav.railPin')"
          :title="t('nav.railPin')"
          @click="expanded = !expanded"
        >
          <i :class="expanded ? 'pi pi-angle-double-left' : 'pi pi-angle-double-right'" aria-hidden="true"></i
          ><span class="rail-name">{{ t('nav.railPin') }}</span>
        </button>
      </li>
    </ul>
    <div v-if="openKey" ref="panel" class="rail-panel" :style="{ top: `${panelTop}px`, maxHeight: `${panelMax}px` }" role="group" :aria-label="panelTitle">
      <template v-for="s in sections" :key="s.key">
        <p v-if="s.heading" class="rail-heading">{{ s.heading }}</p>
        <template v-for="p in s.pages" :key="p.path">
          <span v-if="isGrey(p)" class="rail-link off" aria-disabled="true" :title="t('home.unbuilt')">
            <i :class="p.icon ?? p.soon?.icon ?? s.icon" aria-hidden="true"></i>{{ t(p.label) }}<span class="sr-only">{{ t('home.unbuilt') }}</span>
          </span>
          <RouterLink v-else v-slot="{ href, navigate }" :to="p.path" custom>
            <a class="rail-link" :href="href" :aria-current="p.path === route.path ? 'page' : undefined" @click="go($event, navigate)">
              <i :class="p.icon ?? p.soon?.icon ?? s.icon" aria-hidden="true"></i>{{ t(p.label) }}<PendingCount :n="countOf([p.path])" />
            </a>
          </RouterLink>
        </template>
      </template>
      <button v-if="openKey === MORE" type="button" class="rail-link edit" @click="edit">
        <i class="pi pi-pencil" aria-hidden="true"></i>{{ t('nav.edit') }}
      </button>
    </div>
  </nav>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute } from 'vue-router'
import PendingCount from '../../../src/admin/PendingCount.vue'
import { type TabGroup, type TabPage, groupOf, groupUsable, isGrey } from '../../../src/admin/tabs'

const props = defineProps<{
  pinned: TabGroup[]
  /** The groups not pinned: their pages are behind "More". */
  unpinned: TabGroup[]
  hidden: Set<string>
  countOf: (paths: string[]) => number
  /** One menu button with every group in its panel, instead of the rail. */
  menu?: boolean
}>()
const emit = defineEmits<{ edit: [] }>()

const { t } = useI18n()
const route = useRoute()
const MORE = '#more'
const ALL = '#all'

const root = ref<HTMLElement>()
const panel = ref<HTMLElement>()
// Pinned open: the names show beside the icons and the pages move over (saved with the window's other prefs later).
const KEY = 'toolkit.rail.expanded'
const expanded = ref(localStorage.getItem(KEY) === '1')
watch(expanded, (v) => localStorage.setItem(KEY, v ? '1' : '0'))

const current = computed(() => groupOf(route.path))
const inMore = computed(() => !!current.value && props.unpinned.includes(current.value))


const openKey = ref<string>()
const panelTop = ref(0)
const panelMax = ref(0)
let opener: HTMLElement | undefined

interface Section {
  key: string
  heading?: string
  icon?: string
  pages: TabPage[]
}
const visible = (pages: TabPage[]) => pages.filter((p) => !props.hidden.has(p.path))
const sectionsOf = (g: TabGroup): Section[] =>
  g.categories
    ? g.categories.flatMap((c) => {
        const pages = visible(c.pages)
        return pages.length ? [{ key: c.id, heading: t(`nav.categories.${c.id}`), icon: c.icon, pages }] : []
      })
    : [{ key: g.id, icon: g.icon, pages: visible(g.pages) }]
const sections = computed<Section[]>(() => {
  if (openKey.value === MORE) {
    return props.unpinned.flatMap((g) => {
      const pages = visible(g.pages)
      return pages.length ? [{ key: g.id, heading: t(`nav.groups.${g.id}`), icon: g.icon, pages }] : []
    })
  }
  const g = props.pinned.find((x) => x.id === openKey.value)
  return g ? sectionsOf(g) : []
})
const columns = computed(() =>
  [...props.pinned, ...props.unpinned].flatMap((g) => {
    const secs = sectionsOf(g)
    return secs.length ? [{ key: g.id, heading: t(`nav.groups.${g.id}`), icon: g.icon, sections: secs }] : []
  }),
)
const panelTitle = computed(() => (openKey.value === MORE ? t('nav.more') : t(`nav.groups.${openKey.value ?? ''}`)))

async function toggle(key: string, event: MouseEvent) {
  if (openKey.value === key) return close(true)
  opener = event.currentTarget as HTMLElement
  openKey.value = key
  if (!props.menu) await place()
  else await nextTick()
  panel.value?.querySelector<HTMLElement>('a, button')?.focus({ preventScroll: true })
}
// Beside its button, and never taller than the room under it: a long list scrolls inside the panel.
async function place() {
  await nextTick()
  if (!opener || !root.value) return
  const top = opener.getBoundingClientRect().top - root.value.getBoundingClientRect().top
  const room = innerHeight - 16
  const height = panel.value?.scrollHeight ?? 0
  panelTop.value = Math.max(0, Math.min(top, room - height))
  panelMax.value = room - panelTop.value
}
function close(refocus = false) {
  if (!openKey.value) return
  openKey.value = undefined
  if (refocus) opener?.focus()
}
function go(event: MouseEvent, navigate: (e: MouseEvent) => void) {
  navigate(event)
  close()
}
function edit() {
  close()
  emit('edit')
}
// Focus leaving the rail (Tab past the panel) closes it; a click elsewhere does too.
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
.rail {
  position: relative;
  display: flex;
  flex-direction: column;
  box-sizing: border-box;
  width: 3rem;
  height: 100%;
  padding: 0.5rem 0;
  border-right: 1px solid var(--p-surface-800);
  background: var(--p-surface-950);
}

.rail.wide {
  width: 11rem;
}

.rail-list {
  display: flex;
  flex-direction: column;
  gap: 0.125rem;
  margin: 0;
  padding: 0 0.25rem;
  list-style: none;
}

.rail-foot {
  margin-top: auto;
}

.rail-item {
  position: relative;
  display: flex;
  align-items: center;
  gap: 0.75rem;
  box-sizing: border-box;
  width: 100%;
  height: 2.5rem;
  padding: 0 0.75rem;
  border: 0;
  border-radius: 6px;
  background: none;
  color: var(--p-text-muted-color);
  font: inherit;
  font-size: 0.9375rem;
  white-space: nowrap;
  text-decoration: none;
  cursor: pointer;
}

.rail-item i {
  flex: none;
  width: 1.125rem;
  font-size: 1.0625rem;
  text-align: center;
}

.rail-name {
  display: none;
  overflow: hidden;
  text-overflow: ellipsis;
}

.rail.wide .rail-name {
  display: inline;
}

.rail-item:hover,
.rail-item[aria-expanded='true'] {
  background: var(--p-surface-800);
  color: var(--p-text-color);
}

.rail-item[aria-current],
.rail-item[aria-pressed='true'] {
  color: var(--p-text-color);
}

.rail-item[aria-current]::before {
  position: absolute;
  top: 0.5rem;
  bottom: 0.5rem;
  left: -0.25rem;
  width: 3px;
  border-radius: 0 3px 3px 0;
  background: var(--p-primary-color);
  content: '';
}

.rail-item.off {
  color: var(--p-surface-500);
  cursor: not-allowed;
}

/* A waiting count sits on the icon's corner when the names are hidden. */
.rail-item :deep(.pending-count) {
  margin-left: auto;
}

.rail:not(.wide) .rail-item :deep(.pending-count) {
  position: absolute;
  top: 0.125rem;
  right: 0.125rem;
  min-width: 1rem;
  margin: 0;
  padding: 0 0.25rem;
  font-size: 0.625rem;
  line-height: 1rem;
}

.rail-panel {
  position: absolute;
  left: 100%;
  z-index: 7;
  box-sizing: border-box;
  width: 15rem;
  padding: 0.375rem;
  overflow-y: auto;
  border: 1px solid var(--p-surface-700);
  border-radius: 8px;
  background: var(--p-surface-900);
  box-shadow: 0 0.5rem 1.5rem rgb(0 0 0 / calc(0.4 * var(--tk-shadow-scale, 1)));
}

.rail-heading {
  margin: 0.5rem 0.5rem 0.125rem;
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}

.rail-heading:first-child {
  margin-top: 0.25rem;
}

.rail-link {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  box-sizing: border-box;
  width: 100%;
  padding: 0.4375rem 0.5rem;
  border: 0;
  border-radius: 6px;
  background: none;
  color: var(--p-text-color);
  font: inherit;
  font-size: 0.9375rem;
  text-align: left;
  text-decoration: none;
  cursor: pointer;
}

.rail-link i {
  flex: none;
  width: 1.125rem;
  color: var(--p-text-muted-color);
  text-align: center;
}

.rail-link:hover {
  background: var(--p-surface-800);
}

.rail-link[aria-current] {
  background: var(--p-surface-800);
  color: light-dark(var(--p-primary-600), var(--p-primary-color));
}

.rail-link.off {
  color: var(--p-surface-500);
  cursor: not-allowed;
}

.rail-link.off:hover {
  background: none;
}

.rail-link.edit {
  margin-top: 0.25rem;
  border-top: 1px solid var(--p-surface-800);
  border-radius: 0 0 6px 6px;
}

.menu {
  position: relative;
  flex: none;
}

.menu-button {
  display: grid;
  width: 2.25rem;
  height: 2.25rem;
  place-items: center;
  border: 1px solid var(--p-surface-700);
  border-radius: 6px;
  background: none;
  color: var(--p-text-color);
  cursor: pointer;
}

.menu-button:hover,
.menu-button[aria-expanded='true'] {
  background: var(--p-surface-800);
}

.menu-panel {
  position: absolute;
  top: calc(100% + 0.5rem);
  left: 0;
  z-index: 7;
  box-sizing: border-box;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr));
  gap: 0.75rem 0.5rem;
  width: min(54rem, calc(100vw - 2rem));
  max-height: calc(100vh - var(--appbar-h, 4rem) - 1rem);
  padding: 0.75rem;
  overflow-y: auto;
  border: 1px solid var(--p-surface-700);
  border-radius: 8px;
  background: var(--p-surface-900);
  box-shadow: 0 0.5rem 1.5rem rgb(0 0 0 / calc(0.4 * var(--tk-shadow-scale, 1)));
}

.menu-panel > .edit {
  grid-column: 1 / -1;
  width: auto;
  justify-self: start;
}

.menu-col {
  min-width: 0;
}

.menu-group {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  margin: 0 0.5rem 0.25rem;
  color: var(--p-text-color);
  font-size: 0.875rem;
  font-weight: 600;
}
</style>
