<template>
  <!-- Ctrl+K: type part of a page's name, Enter opens it (prototype). A click beside it closes it: nothing is lost. -->
  <AppDialog ref="dialog" class="palette" :aria-label="t('nav.search')" closedby="any">
    <input
      v-model="query"
      type="search"
      role="combobox"
      class="palette-input"
      :placeholder="t('nav.search')"
      :aria-label="t('nav.search')"
      aria-controls="palette-list"
      aria-autocomplete="list"
      :aria-expanded="found.length > 0"
      :aria-activedescendant="found.length ? `palette-${active}` : undefined"
      autocomplete="off"
      @keydown="onKey"
    />
    <ul v-show="found.length" id="palette-list" ref="list" class="palette-list" role="listbox" :aria-label="t('nav.search')">
      <li
        v-for="(e, i) in found"
        :id="`palette-${i}`"
        :key="e.path"
        role="option"
        :aria-selected="i === active"
        :class="{ active: i === active }"
        @click="go(e)"
        @mousemove="active = i"
      >
        <i :class="e.icon" aria-hidden="true"></i><span>{{ e.label }}</span><span v-if="e.crumb" class="crumb">{{ e.crumb }}</span>
      </li>
    </ul>
    <!-- Always there, so a screen reader hears its text arrive. -->
    <p class="palette-none" role="status">{{ found.length ? '' : t('shownList.none') }}</p>
  </AppDialog>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import AppDialog from './AppDialog.vue'
import { navOpened } from './page'
import { GROUPS, isGrey } from './tabs'

const props = defineProps<{ hidden: Set<string> }>()
/** Home was opened and nothing on it has the focus (what opened the search went with the old page). */
const emit = defineEmits<{ home: [] }>()
const { t } = useI18n()
const router = useRouter()

const dialog = ref<InstanceType<typeof AppDialog>>()
const query = ref('')
const active = ref(0)

const entries = computed(() => [
  ...GROUPS.flatMap((g) =>
    g.pages
      .filter((p) => !isGrey(p) && !props.hidden.has(p.path))
      .map((p) => {
        const category = g.categories?.find((c) => c.pages.includes(p))
        const crumb = p.path === '/' ? '' : [t(`nav.groups.${g.id}`), ...(category ? [t(`nav.categories.${category.id}`)] : [])].join(' › ')
        return { path: p.path, label: t(p.label), icon: p.icon ?? p.soon?.icon ?? g.icon, crumb }
      }),
  ),
  { path: '/settings/general', label: t('settings.title'), icon: 'pi pi-cog', crumb: '' },
])
// Every word typed must appear in the page's name or where it sits; names first.
const found = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean)
  const has = (text: string, word: string) => text.toLowerCase().includes(word)
  const hits = entries.value.filter((e) => words.every((w) => has(`${e.label} ${e.crumb}`, w)))
  const named = (e: { label: string }) => has(e.label, words[0] ?? '')
  return [...hits.filter(named), ...hits.filter((e) => !named(e))]
})
// The first one is the pick again: the list goes back to it.
const list = ref<HTMLElement>()
async function pickFirst() {
  active.value = 0
  await nextTick()
  if (list.value) list.value.scrollTop = 0
}
watch(found, pickFirst)

function open() {
  query.value = ''
  dialog.value?.open()
  void pickFirst()
}
async function go(entry: { path: string }) {
  dialog.value?.close()
  // The page opened from here keeps the focus where it is (FullPage reads this).
  navOpened.path = entry.path
  await router.push(entry.path)
  await nextTick()
  if (entry.path === '/' && (!document.activeElement || document.activeElement === document.body)) emit('home')
}
function onKey(e: KeyboardEvent) {
  // Enter and Esc while typing with an IME pick or drop the candidate, not a page.
  if (e.isComposing) return
  const n = found.value.length
  if (e.key === 'Escape') {
    // One Esc closes; the search field would take the first one to clear its text.
    e.preventDefault()
    dialog.value?.close()
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    if (!n) return
    active.value = (active.value + (e.key === 'ArrowDown' ? 1 : -1) + n) % n
    void nextTick(() => document.getElementById(`palette-${active.value}`)?.scrollIntoView({ block: 'nearest' }))
  } else if (e.key === 'Enter' && n) {
    e.preventDefault()
    void go(found.value[active.value]!)
  }
}

// From anywhere, a text field too, but never over another dialog: it may hold unsaved input, or be recording keys.
function onShortcut(e: KeyboardEvent) {
  if (e.isComposing || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== 'k') return
  if (!dialog.value?.isOpen && document.querySelector('dialog[open]')) return
  e.preventDefault()
  if (dialog.value?.isOpen) dialog.value.close()
  else open()
}
window.addEventListener('keydown', onShortcut)
onBeforeUnmount(() => window.removeEventListener('keydown', onShortcut))

defineExpose({ open })
</script>

<style scoped>
.palette {
  box-sizing: border-box;
  width: min(32rem, calc(100vw - 2rem));
  margin: 12vh auto 0;
  padding: 0.5rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 10px;
  background: var(--p-surface-900);
  color: var(--p-text-color);
  box-shadow: 0 1rem 3rem rgb(0 0 0 / calc(0.5 * var(--tk-shadow-scale, 1)));
}

.palette::backdrop {
  background: rgb(0 0 0 / 0.45);
}

.palette-input {
  box-sizing: border-box;
  width: 100%;
  padding: 0.625rem 0.75rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 6px;
  background: var(--p-surface-950);
  color: inherit;
  font: inherit;
}

.palette-input:focus-visible {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 1px;
}

.palette-list {
  max-height: min(24rem, 60vh);
  margin: 0.5rem 0 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.palette-list li {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  padding: 0.5rem 0.625rem;
  border-radius: 6px;
  cursor: pointer;
}

@media (pointer: coarse) {
  .palette-list li {
    min-height: 2.75rem;
  }
}

.palette-list li.active {
  background: var(--p-surface-800);
}

.palette-list i {
  flex: none;
  width: 1.125rem;
  color: var(--p-text-muted-color);
  text-align: center;
}

.crumb {
  margin-left: auto;
  padding-left: 1rem;
  overflow: hidden;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.palette-none {
  margin: 0;
  color: var(--p-text-muted-color);
}

.palette-none:not(:empty) {
  margin: 0.75rem 0.5rem 0.25rem;
}
</style>
