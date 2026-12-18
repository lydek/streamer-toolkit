<template>
  <!-- Where you are as a path in the bar: the group, then its category (or its page); each part opens a short list of
       its neighbours (prototype). -->
  <nav ref="root" class="crumb" :aria-label="t('nav.label')" @keydown.esc="close(true)" @focusout="onFocusOut">
    <ol>
      <li>
        <button type="button" class="seg" :aria-expanded="openKey === 'g'" aria-haspopup="true" @click="toggle('g', $event)">
          <i :class="group?.icon ?? 'pi pi-home'" aria-hidden="true"></i>{{ group ? t(`nav.groups.${group.id}`) : t('nav.groups.home') }}
          <i class="pi pi-angle-down caret" aria-hidden="true"></i>
        </button>
        <ul v-if="openKey === 'g'" class="drop" role="group" :aria-label="t('nav.label')">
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
      <li v-if="items.length > 1">
        <span class="slash" aria-hidden="true">/</span>
        <button type="button" class="seg" :aria-expanded="openKey === 'c'" aria-haspopup="true" @click="toggle('c', $event)">
          {{ here }}<i class="pi pi-angle-down caret" aria-hidden="true"></i>
        </button>
        <ul v-if="openKey === 'c'" class="drop" role="group" :aria-label="here">
          <li v-for="it in items" :key="it.key">
            <a v-if="it.to" :href="router.resolve(it.to).href" :aria-current="it.current ? 'true' : undefined" @click.prevent="go(it.to)">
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
import PendingCount from '../../../src/admin/PendingCount.vue'
import { type TabCategory, type TabGroup, categoryOf, groupOf, groupUsable, isGrey } from '../../../src/admin/tabs'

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

const root = ref<HTMLElement>()
const openKey = ref<'g' | 'c'>()
const group = computed(() => groupOf(route.path))
const category = computed(() => categoryOf(route.path))

// The second part: the group's categories, or its pages when it has none.
const items = computed(() => {
  const g = group.value
  if (!g) return []
  if (!g.categories)
    return g.pages
      .filter((p) => !props.hidden.has(p.path))
      .map((p) => ({ key: p.path, label: t(p.label), icon: p.icon ?? p.soon?.icon ?? g.icon, pending: props.countOf([p.path]), to: isGrey(p) ? undefined : p.path, current: p.path === route.path }))
  return g.categories.flatMap((c) => {
    const pages = c.pages.filter((p) => !props.hidden.has(p.path))
    return pages.length
      ? [{ key: c.id, label: t(`nav.categories.${c.id}`), icon: c.icon, pending: props.countOf(pages.map((p) => p.path)), to: props.categoryTo(c), current: c === category.value }]
      : []
  })
})
const here = computed(() => items.value.find((i) => i.current)?.label ?? '')

let opener: HTMLElement | undefined
function toggle(key: 'g' | 'c', event: MouseEvent) {
  if (openKey.value === key) return close(true)
  opener = event.currentTarget as HTMLElement
  openKey.value = key
  void nextTick(() => opener?.parentElement?.querySelector<HTMLElement>('.drop a')?.focus({ preventScroll: true }))
}
function close(refocus = false) {
  if (!openKey.value) return
  openKey.value = undefined
  if (refocus) opener?.focus()
}
function go(to: string) {
  close()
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
}

.slash {
  color: var(--p-surface-600);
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

.drop {
  position: absolute;
  top: calc(100% + 0.5rem);
  left: 0;
  z-index: 7;
  box-sizing: border-box;
  display: grid;
  gap: 0.125rem;
  min-width: 13rem;
  margin: 0;
  padding: 0.375rem;
  list-style: none;
  border: 1px solid var(--p-surface-700);
  border-radius: 8px;
  background: var(--p-surface-900);
  box-shadow: 0 0.5rem 1.5rem rgb(0 0 0 / calc(0.4 * var(--tk-shadow-scale, 1)));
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
